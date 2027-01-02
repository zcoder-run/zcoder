use super::{BenchState, available_prompt_for_run_popup};
use crate::gui::fmc::{BenchFmc, BenchRpcResult};
use gpui::{Context, Entity, SharedString, Task};
use std::collections::HashSet;
use std::rc::Rc;
use zc_core::model::Id;
use zc_router::{RunAiPrompt, RunAiPromptMessage, RunRawResponse, RunTabAvailability};

#[derive(Default)]
pub(in crate::gui::view::space) struct RunPopupState {
	run_id: Option<Id>,
	open: bool,
	revision: u64,
	availability: Option<RunTabAvailability>,
	availability_current: bool,
	availability_error: Option<String>,
	availability_request: Option<Request>,
	entries: [TabEntry; 4],
	active: Option<RunPopupTab>,
	pending: Option<RunPopupTab>,
	manual: bool,
	feedback: Option<(RunPopupTab, RunPopupFeedback)>,
	toggled_messages: Rc<HashSet<[usize; 2]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gui::view::space) enum RunPopupTab {
	UserPrompt,
	AiPrompt,
	AiRawResponse,
	AiUserResponse,
}

#[derive(Clone)]
pub(in crate::gui::view::space) enum RunPopupContent {
	Text(SharedString),
	AiPrompts(Rc<[RunAiPrompt]>),
}

#[derive(Clone)]
pub(in crate::gui::view::space) enum RunPopupFeedback {
	Loading,
	Missing,
	Error(String),
}

/// Tab order and metadata.
impl RunPopupTab {
	pub(in crate::gui::view::space) const ORDER: [Self; 4] =
		[Self::UserPrompt, Self::AiPrompt, Self::AiRawResponse, Self::AiUserResponse];

	const PREFERENCE: [Self; 4] = [Self::AiRawResponse, Self::UserPrompt, Self::AiUserResponse, Self::AiPrompt];

	pub(in crate::gui::view::space) fn label(self) -> &'static str {
		match self {
			Self::UserPrompt => "User Prompt",
			Self::AiPrompt => "AI Prompt",
			Self::AiRawResponse => "AI Raw Response",
			Self::AiUserResponse => "AI User Response",
		}
	}

	fn candidate(self, availability: RunTabAvailability) -> bool {
		match self {
			Self::UserPrompt => availability.user_prompt,
			Self::AiPrompt => availability.ai_prompt,
			Self::AiRawResponse => availability.ai_raw_response,
			Self::AiUserResponse => availability.ai_user_response,
		}
	}
}

/// Popup lifecycle.
impl RunPopupState {
	pub(super) fn open(&mut self, run_id: Id, fmc: &Entity<BenchFmc>, cx: &mut Context<BenchState>) {
		if self.run_id != Some(run_id) {
			*self = Self::default();
			self.run_id = Some(run_id);
		}
		self.open = true;
		self.availability_current = false;
		self.availability_error = None;
		self.refresh_availability(fmc, cx);
	}

	pub(super) fn close(&mut self) {
		self.open = false;
		self.active = None;
		self.pending = None;
		self.manual = false;
		self.feedback = None;
	}

	pub(super) fn invalidate(&mut self, fmc: &Entity<BenchFmc>, cx: &mut Context<BenchState>) {
		if self.run_id.is_none() {
			return;
		}
		self.revision = self.revision.wrapping_add(1);
		self.availability_current = false;
		self.availability_error = None;
		for entry in &mut self.entries {
			entry.stale = true;
			entry.error = None;
		}
		self.refresh_availability(fmc, cx);
		self.drive(fmc, cx);
	}

	pub(super) fn activate(&mut self, tab: RunPopupTab, fmc: &Entity<BenchFmc>, cx: &mut Context<BenchState>) {
		if !self.open {
			return;
		}
		self.manual = true;
		self.pending = Some(tab);
		self.feedback = None;
		self.entry_mut(tab).error = None;
		if self.availability_error.take().is_some() {
			self.refresh_availability(fmc, cx);
		}
		self.drive(fmc, cx);
	}
}

/// AI prompt message expansion.
impl RunPopupState {
	pub(super) fn toggle_message(&mut self, key: [usize; 2]) {
		let [call, message] = key;
		let Some(RunPopupContent::AiPrompts(calls)) = self.content() else {
			return;
		};
		if calls.get(call).and_then(|call| call.messages.get(message)).is_none() {
			return;
		}
		let toggled = Rc::make_mut(&mut self.toggled_messages);
		if !toggled.remove(&key) {
			toggled.insert(key);
		}
	}

	pub(in crate::gui::view::space) fn toggled_messages(&self) -> Rc<HashSet<[usize; 2]>> {
		self.toggled_messages.clone()
	}

	pub(in crate::gui::view::space) fn run_id(&self) -> Option<Id> {
		self.run_id
	}
}

/// Render state.
impl RunPopupState {
	pub(in crate::gui::view::space) fn active(&self) -> Option<RunPopupTab> {
		self.active
	}

	pub(in crate::gui::view::space) fn content(&self) -> Option<&RunPopupContent> {
		self.entry(self.active?).content.as_ref()
	}

	pub(in crate::gui::view::space) fn is_unavailable(&self, tab: RunPopupTab) -> bool {
		let entry = self.entry(tab);
		(!entry.stale && entry.empty)
			|| (entry.content.is_none() && self.availability_current && !self.is_candidate(tab))
	}

	pub(in crate::gui::view::space) fn feedback(&self) -> Option<(RunPopupTab, RunPopupFeedback)> {
		if let Some(tab) = self.pending {
			return Some((tab, RunPopupFeedback::Loading));
		}
		if let Some(feedback) = &self.feedback {
			return Some(feedback.clone());
		}
		let tab = self.active.or_else(|| self.opening_candidate())?;
		let entry = self.entry(tab);
		if let Some(error) = &entry.error {
			Some((tab, RunPopupFeedback::Error(error.clone())))
		} else if entry.request.is_some() {
			Some((tab, RunPopupFeedback::Loading))
		} else if self.is_unavailable(tab) {
			Some((tab, RunPopupFeedback::Missing))
		} else {
			None
		}
	}

	pub(in crate::gui::view::space) fn availability_error(&self) -> Option<&str> {
		self.availability_error.as_deref()
	}

	pub(in crate::gui::view::space) fn checking_availability(&self) -> bool {
		self.availability_request.is_some()
	}

	pub(in crate::gui::view::space) fn finished(&self, fallback: bool) -> bool {
		self.availability
			.filter(|_| self.availability_current)
			.map_or(fallback, |meta| meta.finished)
	}
}

// region:    --- Support

#[derive(Default)]
struct TabEntry {
	content: Option<RunPopupContent>,
	empty: bool,
	stale: bool,
	error: Option<String>,
	request: Option<Request>,
}

struct Request {
	token: Rc<()>,
	_task: Task<()>,
}

/// Request identity and scheduling.
impl RunPopupState {
	fn entry(&self, tab: RunPopupTab) -> &TabEntry {
		let [user_prompt, ai_prompt, ai_raw_response, ai_user_response] = &self.entries;
		match tab {
			RunPopupTab::UserPrompt => user_prompt,
			RunPopupTab::AiPrompt => ai_prompt,
			RunPopupTab::AiRawResponse => ai_raw_response,
			RunPopupTab::AiUserResponse => ai_user_response,
		}
	}

	fn entry_mut(&mut self, tab: RunPopupTab) -> &mut TabEntry {
		let [user_prompt, ai_prompt, ai_raw_response, ai_user_response] = &mut self.entries;
		match tab {
			RunPopupTab::UserPrompt => user_prompt,
			RunPopupTab::AiPrompt => ai_prompt,
			RunPopupTab::AiRawResponse => ai_raw_response,
			RunPopupTab::AiUserResponse => ai_user_response,
		}
	}

	fn is_candidate(&self, tab: RunPopupTab) -> bool {
		self.availability.is_some_and(|meta| tab.candidate(meta))
	}

	fn opening_candidate(&self) -> Option<RunPopupTab> {
		if self.manual || !self.availability_current {
			return None;
		}
		RunPopupTab::PREFERENCE.into_iter().find(|&tab| {
			let entry = self.entry(tab);
			self.is_candidate(tab) && (entry.stale || !entry.empty)
		})
	}

	fn wanted_tab(&self) -> Option<RunPopupTab> {
		self.open
			.then(|| self.pending.or(self.active).or_else(|| self.opening_candidate()))
			.flatten()
	}

	fn drive(&mut self, fmc: &Entity<BenchFmc>, cx: &mut Context<BenchState>) {
		let Some(tab) = self.wanted_tab() else {
			return;
		};
		let entry = self.entry(tab);
		let explicit = self.pending == Some(tab);
		if entry.request.is_some() || entry.error.is_some() {
			return;
		}
		if !entry.stale && !entry.empty && entry.content.is_some() {
			if self.active != Some(tab) || explicit {
				self.show(tab);
			}
		} else if !self.is_unavailable(tab) {
			self.request_body(tab, fmc, cx);
		} else if explicit {
			self.show(tab);
		}
	}

	fn show(&mut self, tab: RunPopupTab) {
		self.active = Some(tab);
		self.pending = None;
		self.feedback = None;
	}

	fn refresh_availability(&mut self, fmc: &Entity<BenchFmc>, cx: &mut Context<BenchState>) {
		if !self.open || self.availability_request.is_some() {
			return;
		}
		let Some(run_id) = self.run_id else {
			return;
		};
		let Some(reply) = fmc.read(cx).tab_availability(run_id, cx) else {
			return;
		};
		let revision = self.revision;
		let token = Rc::new(());
		let task = cx.spawn({
			let token = token.clone();
			async move |state, cx| {
				let reply = reply.await;
				let _ = state.update(cx, |state, cx| {
					let popup = &mut state.run_popup;
					if !popup
						.availability_request
						.as_ref()
						.is_some_and(|req| Rc::ptr_eq(&req.token, &token))
					{
						return;
					}
					popup.availability_request = None;
					if !popup.open {
						return;
					}
					if revision != popup.revision {
						popup.refresh_availability(&state.fmc, cx);
					} else {
						popup.apply_availability(reply);
						popup.drive(&state.fmc, cx);
					}
					cx.notify();
				});
			}
		});
		self.availability_request = Some(Request { token, _task: task });
	}

	fn apply_availability(&mut self, reply: BenchRpcResult<Option<RunTabAvailability>>) {
		match reply {
			Ok(availability) => {
				self.availability = availability;
				self.availability_current = true;
				self.availability_error = None;
			}
			Err(error) => self.availability_error = Some(error),
		}
	}

	fn request_body(&mut self, tab: RunPopupTab, fmc: &Entity<BenchFmc>, cx: &mut Context<BenchState>) {
		let Some(run_id) = self.run_id else {
			return;
		};
		let fmc = fmc.read(cx);
		let reply = match tab {
			RunPopupTab::UserPrompt => TabReply::Text(fmc.user_prompt(run_id, cx)),
			RunPopupTab::AiPrompt => TabReply::AiPrompts(fmc.ai_prompts(run_id, cx)),
			RunPopupTab::AiRawResponse => TabReply::AiRawResponses(fmc.raw_responses(run_id, cx)),
			RunPopupTab::AiUserResponse => TabReply::Text(fmc.user_response(run_id, cx)),
		};
		let revision = self.revision;
		let token = Rc::new(());
		let task = cx.spawn({
			let token = token.clone();
			async move |state, cx| {
				let reply = reply.read().await;
				let _ = state.update(cx, |state, cx| {
					let popup = &mut state.run_popup;
					if !popup.take_body_request(tab, &token) {
						return;
					}
					if popup.accepts_body(tab, revision) {
						popup.apply_body(tab, reply);
					}
					popup.drive(&state.fmc, cx);
					cx.notify();
				});
			}
		});
		self.entry_mut(tab).request = Some(Request { token, _task: task });
	}

	fn take_body_request(&mut self, tab: RunPopupTab, token: &Rc<()>) -> bool {
		let entry = self.entry_mut(tab);
		if !entry.request.as_ref().is_some_and(|req| Rc::ptr_eq(&req.token, token)) {
			return false;
		}
		entry.request = None;
		true
	}

	fn accepts_body(&self, tab: RunPopupTab, revision: u64) -> bool {
		self.revision == revision && self.wanted_tab() == Some(tab)
	}

	fn apply_body(&mut self, tab: RunPopupTab, reply: BenchRpcResult<Option<RunPopupContent>>) {
		let explicit = self.pending == Some(tab);
		let entry = self.entry_mut(tab);
		match reply {
			Ok(Some(content)) => {
				entry.content = Some(content);
				entry.empty = false;
				entry.stale = false;
				entry.error = None;
				self.show(tab);
			}
			Ok(None) => {
				entry.content = None;
				entry.empty = true;
				entry.stale = false;
				entry.error = None;
				if explicit {
					self.show(tab);
				}
			}
			Err(error) => {
				entry.error = Some(error.clone());
				if explicit {
					self.pending = None;
					self.feedback = Some((tab, RunPopupFeedback::Error(error)));
				}
			}
		}
	}
}

enum TabReply {
	Text(Option<Task<BenchRpcResult<Option<String>>>>),
	AiPrompts(Option<Task<BenchRpcResult<Vec<RunAiPrompt>>>>),
	AiRawResponses(Option<Task<BenchRpcResult<Vec<RunRawResponse>>>>),
}

/// Convert transport replies to tab content without modifying the displayed text.
impl TabReply {
	async fn read(self) -> BenchRpcResult<Option<RunPopupContent>> {
		match self {
			Self::Text(Some(task)) => Ok(available_prompt_for_run_popup(task.await?.as_deref())
				.map(|text| RunPopupContent::Text(SharedString::from(text)))),
			Self::AiPrompts(Some(task)) => {
				let mut calls = task.await?;
				for call in &mut calls {
					promote_system_message(call);
				}
				Ok((!calls.is_empty()).then(|| RunPopupContent::AiPrompts(calls.into())))
			}
			Self::AiRawResponses(Some(task)) => {
				let responses = task.await?;
				Ok(responses
					.iter()
					.any(|response| !response.raw_text.trim().is_empty())
					.then(|| format_raw_responses(&responses))
					.flatten()
					.map(|text| RunPopupContent::Text(text.into())))
			}
			_ => Err("The workspace connection is unavailable.".into()),
		}
	}
}

fn promote_system_message(call: &mut RunAiPrompt) {
	let messages = &mut call.messages;
	call.request_fields.retain_mut(|field| {
		if field.name != "system" {
			return true;
		}
		let Some(text) = system_message_text(&field.value_json) else {
			return true;
		};
		messages.push(RunAiPromptMessage {
			role: "system".into(),
			text: Some(text),
			content_json: std::mem::take(&mut field.value_json),
			message_fields: Vec::new(),
		});
		false
	});
}

fn system_message_text(json: &str) -> Option<String> {
	use serde_json::Value;

	let text = match serde_json::from_str::<Value>(json).ok()? {
		Value::String(text) => text,
		Value::Array(blocks) => blocks
			.iter()
			.map(|block| block.get("text").and_then(Value::as_str))
			.collect::<Option<Vec<_>>>()?
			.join("\n\n"),
		_ => return None,
	};
	(!text.trim().is_empty()).then_some(text)
}

pub(in crate::gui::view::space) fn format_raw_responses(responses: &[RunRawResponse]) -> Option<String> {
	match responses {
		[] => None,
		[response] => Some(response.raw_text.clone()),
		_ => Some(
			responses
				.iter()
				.map(|response| format!("Call {}\n\n{}", response.call_number, response.raw_text))
				.collect::<Vec<_>>()
				.join("\n\n"),
		),
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "run_popup_state_tests.rs"]
mod tests;

// endregion: --- Tests

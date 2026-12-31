use crate::gui::fmc::AgentFmc;
use gpui::{App, AppContext, Context, Entity, Task, Window};
use gpui_component::input::TextareaState;
use zc_core::model::{AgentSummary, Id};

pub(super) struct AgentsState {
	fmc: Entity<AgentFmc>,
	input: Entity<TextareaState>,
	agents: Vec<AgentSummary>,
	selected: Option<Id>,
	pending_selection: Option<Id>,
	saved: Option<String>,
	request: Option<(Operation, Task<()>)>,
	error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
	List,
	Load,
	Save,
}

/// Constructor.
impl AgentsState {
	pub(super) fn new(fmc: Entity<AgentFmc>, win: &mut Window, cx: &mut Context<Self>) -> Self {
		let input = cx.new(|cx| TextareaState::new(win, cx));
		let mut state = Self {
			fmc,
			input,
			agents: Vec::new(),
			selected: None,
			pending_selection: None,
			saved: None,
			request: None,
			error: None,
		};
		state.load_list(win, cx);
		state
	}
}

/// Render state.
impl AgentsState {
	pub(super) fn agents(&self) -> &[AgentSummary] {
		&self.agents
	}

	pub(super) fn selected(&self) -> Option<Id> {
		self.selected
	}

	pub(super) fn pending_selection(&self) -> Option<Id> {
		self.pending_selection
	}

	pub(super) fn input(&self) -> &Entity<TextareaState> {
		&self.input
	}

	pub(super) fn has_template(&self) -> bool {
		self.saved.is_some()
	}

	pub(super) fn operation(&self) -> Option<Operation> {
		self.request.as_ref().map(|(operation, _)| *operation)
	}

	pub(super) fn error(&self) -> Option<&str> {
		self.error.as_deref()
	}

	pub(super) fn can_save(&self, app: &App) -> bool {
		self.request.is_none() && self.is_dirty(app)
	}

	pub(super) fn can_cancel(&self, app: &App) -> bool {
		self.request.is_none() && (self.pending_selection.is_some() || self.is_dirty(app))
	}
}

/// Editor actions.
impl AgentsState {
	pub(super) fn select(&mut self, id: Id, win: &mut Window, cx: &mut Context<Self>) {
		if self.request.is_some() || self.selected == Some(id) {
			return;
		}
		if self.is_dirty(cx) {
			self.pending_selection = Some(id);
			cx.notify();
		} else {
			self.load_template(id, win, cx);
		}
	}

	pub(super) fn keep_editing(&mut self, cx: &mut Context<Self>) {
		if self.request.is_none() && self.pending_selection.take().is_some() {
			cx.notify();
		}
	}

	pub(super) fn discard_and_select(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		if self.request.is_none()
			&& let Some(id) = self.pending_selection.take()
		{
			self.load_template(id, win, cx);
		}
	}

	pub(super) fn retry(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		if self.request.is_some() || self.has_template() {
			return;
		}
		if let Some(id) = self.selected {
			self.load_template(id, win, cx);
		} else {
			self.load_list(win, cx);
		}
	}

	pub(super) fn cancel(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		if self.can_cancel(cx)
			&& let Some(saved) = self.saved.as_deref()
		{
			self.input.update(cx, |input, cx| input.set_value(saved, win, cx));
			self.pending_selection = None;
			self.error = None;
			cx.notify();
		}
	}

	pub(super) fn save(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		let Some(id) = self.selected.filter(|_| self.can_save(cx)) else {
			return;
		};
		let draft = self.input.read(cx).value().to_string();
		let reply = self.fmc.read(cx).save(id, draft.clone(), cx);
		self.error = None;
		let task = cx.spawn_in(win, async move |state, cx| {
			let reply = reply.await;
			let _ = state.update_in(cx, |this, win, cx| {
				this.request = None;
				match reply {
					Ok(Some(agent)) => {
						let saved = agent.main_tmpl.unwrap_or_default();
						let draft_unchanged = this.input.read(cx).value().as_str() == draft.as_str();
						if draft_unchanged {
							this.input.update(cx, |input, cx| input.set_value(saved.as_str(), win, cx));
						}
						this.saved = Some(saved);
						if draft_unchanged
							&& let Some(next) = this.pending_selection.take()
						{
							this.load_template(next, win, cx);
						}
					}
					Ok(None) => this.error = Some("This agent is no longer available.".into()),
					Err(err) => this.error = Some(err),
				}
				cx.notify();
			});
		});
		self.request = Some((Operation::Save, task));
		cx.notify();
	}
}

// region:    --- Support

/// Draft comparison and single-flight loads.
impl AgentsState {
	fn is_dirty(&self, app: &App) -> bool {
		self.saved
			.as_deref()
			.is_some_and(|saved| self.input.read(app).value().as_str() != saved)
	}

	fn load_list(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		let reply = self.fmc.read(cx).list(cx);
		self.error = None;
		let task = cx.spawn_in(win, async move |state, cx| {
			let reply = reply.await;
			let _ = state.update_in(cx, |this, win, cx| {
				this.request = None;
				match reply {
					Ok(agents) => {
						this.agents = agents;
						if let Some(id) = this.agents.first().map(|agent| agent.id) {
							this.load_template(id, win, cx);
						}
					}
					Err(err) => this.error = Some(err),
				}
				cx.notify();
			});
		});
		self.request = Some((Operation::List, task));
		cx.notify();
	}

	fn load_template(&mut self, id: Id, win: &mut Window, cx: &mut Context<Self>) {
		self.selected = Some(id);
		self.pending_selection = None;
		self.saved = None;
		self.error = None;
		self.input.update(cx, |input, cx| input.set_value("", win, cx));
		let reply = self.fmc.read(cx).get(id, cx);
		let task = cx.spawn_in(win, async move |state, cx| {
			let reply = reply.await;
			let _ = state.update_in(cx, |this, win, cx| {
				this.request = None;
				match reply {
					Ok(Some(agent)) => {
						let saved = agent.main_tmpl.unwrap_or_default();
						this.input.update(cx, |input, cx| input.set_value(saved.as_str(), win, cx));
						this.saved = Some(saved);
					}
					Ok(None) => this.error = Some("This agent is no longer available.".into()),
					Err(err) => this.error = Some(err),
				}
				cx.notify();
			});
		});
		self.request = Some((Operation::Load, task));
		cx.notify();
	}
}

// endregion: --- Support

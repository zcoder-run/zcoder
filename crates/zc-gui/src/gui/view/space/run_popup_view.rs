use super::bench_state::{BenchState, RunPopupContent, RunPopupFeedback, RunPopupTab};
use crate::gui::assets::AppIcon;
use crate::gui::comp::{
	ActivateControl, Bico, NextControl, PreviousControl, TabBarView, TabContainerView, TabContentView, TabItemView,
	VerticalScrollbar, ZcContentRenderMode, ZcContentView,
};
use crate::gui::theme::ThemeColors;
use gpui::{
	Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
	Styled, Svg, Window, div, rems,
};
use zc_core::model::Id;

pub(super) struct RunPopupView {
	focus: FocusHandle,
	tab_focus: [FocusHandle; RunPopupTab::ORDER.len()],
	keyboard_message: Option<(Id, [usize; 2])>,
	body_scrollbars: [VerticalScrollbar; RunPopupTab::ORDER.len() + 1],

	// -- States
	benches: Entity<BenchState>,
}

/// Constructor.
impl RunPopupView {
	pub(super) fn new(benches: Entity<BenchState>, cx: &mut Context<Self>) -> Self {
		Self {
			focus: cx.focus_handle(),
			tab_focus: RunPopupTab::ORDER.map(|_| cx.focus_handle()),
			keyboard_message: None,
			body_scrollbars: Default::default(),
			benches,
		}
	}

	pub(super) fn focus(&self) -> &FocusHandle {
		&self.focus
	}
}

/// Shared controls for the run status row and popup toolbar.
impl RunPopupTab {
	fn body_id(self) -> &'static str {
		match self {
			Self::UserPrompt => "run-popup-user-prompt",
			Self::AiPrompt => "run-popup-ai-prompt",
			Self::AiRawResponse => "run-popup-ai-raw-response",
			Self::AiUserResponse => "run-popup-ai-user-response",
		}
	}
}

/// Rendering.
impl Render for RunPopupView {
	fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let state = self.benches.read(cx);
		let popup = state.run_popup();
		let active = popup.active();
		let body_id = active.map_or("run-popup-empty", RunPopupTab::body_id);
		let scroll_index = RunPopupTab::ORDER
			.iter()
			.position(|&tab| Some(tab) == active)
			.unwrap_or(RunPopupTab::ORDER.len());
		let scrollbar = &self.body_scrollbars[scroll_index];
		let scrollbar_color = cx.try_global::<ThemeColors>().map(|theme| theme.base.txt_content);
		let content = popup.content().map(|content| match content {
			RunPopupContent::Text(text) => ZcContentView::new(body_id, text.clone())
				.with_render_mode(ZcContentRenderMode::Mono)
				.into_any_element(),
			RunPopupContent::AiPrompts(calls) => {
				let focused_message = self
					.keyboard_message
					.filter(|(run_id, _)| Some(*run_id) == popup.run_id() && self.focus.is_focused(win))
					.map(|(_, key)| key);
				let view = cx.entity().downgrade();
				ZcContentView::from_ai_prompts(
					body_id,
					calls.clone(),
					popup.toggled_messages(),
					focused_message,
					move |key, win, app| {
						let _ = view.update(app, |this, cx| {
							win.focus(&this.focus, cx);
							this.keyboard_message = None;
							this.toggle_message(key, cx);
						});
					},
				)
				.into_any_element()
			}
		});
		let body = div()
			// -- Identity
			.id("run-popup-content")
			// -- Layout
			.flex_1()
			.min_h_0()
			.min_w_0()
			.flex()
			.flex_col()
			.gap_2()
			// -- Content
			.children(self.div_feedback(state))
			.child(
				div()
					// -- Identity
					.id(body_id)
					// -- Layout
					.relative()
					.flex_1()
					.min_h_0()
					.min_w_0()
					.overflow_hidden()
					// -- Content
					.child(
						div()
							// -- Identity
							.id("run-popup-text-scroll")
							// -- Layout
							.size_full()
							.flex()
							.flex_col()
							.pr(VerticalScrollbar::WIDTH)
							// -- Content
							.children(content.map(|content| div().flex_none().min_w_0().child(content)))
							.overflow_y_scroll()
							.track_scroll(scrollbar.scroll_handle()),
					)
					.children(scrollbar_color.map(|color| scrollbar.overlay(color))),
			);

		div()
			// -- Layout
			.size_full()
			.min_h_0()
			.min_w_0()
			// -- Content
			.child(TabContainerView::new(self.tab_bar(cx), TabContentView::new(body), None))
			// -- Behavior
			.track_focus(&self.focus)
			.on_action(cx.listener(|this, _: &NextControl, win, cx| {
				cx.stop_propagation();
				this.move_control_focus(1, win, cx);
			}))
			.on_action(cx.listener(|this, _: &PreviousControl, win, cx| {
				cx.stop_propagation();
				this.move_control_focus(-1, win, cx);
			}))
			.on_action(cx.listener(|this, _: &ActivateControl, win, cx| {
				cx.stop_propagation();
				this.activate_control(win, cx);
			}))
	}
}

/// Sub Divs
impl RunPopupView {
	fn tab_bar(&self, cx: &Context<Self>) -> TabBarView {
		let popup = self.benches.read(cx).run_popup();
		let view = cx.entity().downgrade();
		let items = RunPopupTab::ORDER.into_iter().zip(&self.tab_focus).map(|(tab, focus)| {
			let (id, tooltip, icon) = tab.control();
			let view = view.clone();
			TabItemView::new(id, focus.clone(), popup.active() == Some(tab), move |_, app| {
				let _ = view.update(app, |this, cx| this.select_tab(tab, cx));
			})
			.with_icon(icon)
			.with_label(tab.label())
			.with_tooltip(tooltip)
			.with_unavailable(popup.is_unavailable(tab))
		});
		TabBarView::new(items).with_right_inset(rems(Bico::SIZE_REM + 0.3))
	}

	fn div_feedback(&self, state: &BenchState) -> Option<impl IntoElement + use<>> {
		let popup = state.run_popup();
		let finished = popup.finished(
			state
				.run()
				.is_some_and(|run| run.end.is_some() || run.end_state.is_some() || run.error.is_some()),
		);
		let tab_message = popup.feedback().map(|(tab, feedback)| match feedback {
			RunPopupFeedback::Loading => format!("Loading {}...", tab.label()),
			RunPopupFeedback::Missing => tab.missing_message(finished).to_owned(),
			RunPopupFeedback::Error(error) => format!("{}: {error} Select this tab to retry.", tab.label()),
		});
		let availability_error = popup
			.availability_error()
			.map(|error| format!("{error} Select a tab to retry."));
		let empty = if popup.content().is_none() && tab_message.is_none() && availability_error.is_none() {
			Some(if popup.checking_availability() {
				"Checking run details..."
			} else if finished {
				"No run details available."
			} else {
				"Not completed yet"
			})
		} else {
			None
		};
		(tab_message.is_some() || availability_error.is_some() || empty.is_some()).then(|| {
			div()
				// -- Layout
				.flex()
				.flex_col()
				.flex_none()
				// -- Style
				.text_sm()
				// -- Content
				.children(tab_message)
				.children(availability_error)
				.children(empty)
		})
	}
}

// region:    --- Support

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyboardControl {
	Tab(RunPopupTab),
	Message(Id, [usize; 2]),
}

/// Tab selection.
impl RunPopupView {
	fn select_tab(&mut self, tab: RunPopupTab, cx: &mut Context<Self>) {
		self.keyboard_message = None;
		self.benches.update(cx, |state, cx| state.activate_run_popup_tab(tab, cx));
		cx.notify();
	}

	fn focused_tab(&self, win: &Window) -> Option<RunPopupTab> {
		RunPopupTab::ORDER
			.into_iter()
			.zip(&self.tab_focus)
			.find_map(|(tab, focus)| focus.is_focused(win).then_some(tab))
	}

	fn move_control_focus(&mut self, direction: isize, win: &mut Window, cx: &mut Context<Self>) {
		let popup = self.benches.read(cx).run_popup();
		let mut order = Vec::from(RunPopupTab::ORDER.map(KeyboardControl::Tab));
		if let Some(run_id) = popup.run_id()
			&& let Some(RunPopupContent::AiPrompts(calls)) = popup.content()
		{
			for (index, call) in calls.iter().enumerate() {
				order
					.extend((0..call.messages.len()).map(|message| KeyboardControl::Message(run_id, [index, message])));
			}
		}
		let focused = self.focused_tab(win).map(KeyboardControl::Tab).or_else(|| {
			self.keyboard_message
				.filter(|_| self.focus.is_focused(win))
				.map(|(run_id, key)| KeyboardControl::Message(run_id, key))
		});
		let current = focused
			.and_then(|control| order.iter().position(|&item| item == control))
			.or_else(|| {
				popup
					.active()
					.and_then(|tab| RunPopupTab::ORDER.iter().position(|&item| item == tab))
			});
		let next = if direction < 0 {
			current
				.and_then(|index| index.checked_sub(1))
				.and_then(|index| order.get(index))
				.or_else(|| order.last())
		} else {
			current
				.and_then(|index| index.checked_add(1))
				.and_then(|index| order.get(index))
				.or_else(|| order.first())
		}
		.copied();
		match next {
			Some(KeyboardControl::Tab(tab)) => {
				self.keyboard_message = None;
				for (item, focus) in RunPopupTab::ORDER.into_iter().zip(&self.tab_focus) {
					if item == tab {
						win.focus(focus, cx);
						break;
					}
				}
			}
			Some(KeyboardControl::Message(run_id, key)) => {
				self.keyboard_message = Some((run_id, key));
				win.focus(&self.focus, cx);
			}
			None => {}
		}
		cx.notify();
	}

	fn activate_control(&mut self, win: &Window, cx: &mut Context<Self>) {
		let popup = self.benches.read(cx).run_popup();
		if let Some(tab) = self.focused_tab(win) {
			self.select_tab(tab, cx);
		} else if let Some((run_id, key)) = self.keyboard_message
			&& popup.run_id() == Some(run_id)
			&& self.focus.is_focused(win)
			&& matches!(popup.content(), Some(RunPopupContent::AiPrompts(_)))
		{
			self.toggle_message(key, cx);
		} else {
			let tab = popup.active().unwrap_or(RunPopupTab::UserPrompt);
			self.select_tab(tab, cx);
		}
	}

	fn toggle_message(&mut self, key: [usize; 2], cx: &mut Context<Self>) {
		self.benches.update(cx, |state, cx| state.toggle_run_popup_message(key, cx));
		cx.notify();
	}
}

/// Control presentation.
impl RunPopupTab {
	fn control(self) -> (&'static str, &'static str, Svg) {
		match self {
			Self::UserPrompt => ("show-user-prompt", "Show submitted prompt", AppIcon::run_prompt()),
			Self::AiPrompt => ("show-ai-prompt", "Show stored AI requests", AppIcon::run_prompt()),
			Self::AiRawResponse => ("show-ai-raw-response", "Show raw AI responses", AppIcon::run_response()),
			Self::AiUserResponse => (
				"show-ai-user-response",
				"Show the processed AI response for the user",
				AppIcon::run_response(),
			),
		}
	}
}

/// Run-scoped text.
impl RunPopupTab {
	fn missing_message(self, finished: bool) -> &'static str {
		if !finished {
			return "Not completed yet";
		}
		match self {
			Self::UserPrompt => "No submitted prompt available.",
			Self::AiPrompt => "No stored AI prompt available.",
			Self::AiRawResponse => "No AI raw response available.",
			Self::AiUserResponse => "No AI user response available.",
		}
	}
}

// endregion: --- Support

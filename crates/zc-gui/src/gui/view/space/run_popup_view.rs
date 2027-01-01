use super::bench_state::{BenchState, RunPopupContent, RunPopupFeedback, RunPopupTab};
use crate::gui::assets::AppIcon;
use crate::gui::comp::{
	ActivateControl, Bico, NextControl, Pill, PreviousControl, VerticalScrollbar, ZcContentRenderMode, ZcContentView,
};
use crate::gui::theme::ThemeColors;
use gpui::{
	Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
	Styled, Svg, Window, div, rems,
};
use zc_core::model::Id;

pub(super) struct RunPopupView {
	focus: FocusHandle,
	keyboard_control: Option<KeyboardControl>,
	body_scrollbars: [VerticalScrollbar; RunPopupTab::ORDER.len() + 1],

	// -- States
	benches: Entity<BenchState>,
}

/// Constructor.
impl RunPopupView {
	pub(super) fn new(benches: Entity<BenchState>, cx: &mut Context<Self>) -> Self {
		Self {
			focus: cx.focus_handle(),
			keyboard_control: None,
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
			Self::AiResponse => "run-popup-ai-response",
			Self::UserResponse => "run-popup-user-response",
		}
	}
}

/// Rendering.
impl Render for RunPopupView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
				let focused_message = match self.keyboard_control {
					Some(KeyboardControl::Message(run_id, key)) if Some(run_id) == popup.run_id() => Some(key),
					_ => None,
				};
				let view = cx.entity().downgrade();
				ZcContentView::from_ai_prompts(
					body_id,
					calls.clone(),
					popup.toggled_messages(),
					focused_message,
					move |key, win, app| {
						let _ = view.update(app, |this, cx| {
							win.focus(&this.focus, cx);
							this.keyboard_control = None;
							this.toggle_message(key, cx);
						});
					},
				)
				.into_any_element()
			}
		});
		div()
			// -- Identity
			.id("run-popup-content")
			// -- Layout
			.size_full()
			.min_h_0()
			.min_w_0()
			.flex()
			.flex_col()
			.gap_2()
			// -- Content
			.child(self.div_toolbar(cx))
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
			)
			// -- Behavior
			.track_focus(&self.focus)
			.on_action(cx.listener(|this, _: &NextControl, _, cx| {
				cx.stop_propagation();
				this.move_control_focus(1, cx);
			}))
			.on_action(cx.listener(|this, _: &PreviousControl, _, cx| {
				cx.stop_propagation();
				this.move_control_focus(-1, cx);
			}))
			.on_action(cx.listener(|this, _: &ActivateControl, _, cx| {
				cx.stop_propagation();
				this.activate_control(cx);
			}))
	}
}

/// Sub Divs
impl RunPopupView {
	fn div_toolbar(&self, cx: &Context<Self>) -> impl IntoElement {
		let popup = self.benches.read(cx).run_popup();
		div()
			// -- Layout
			.flex()
			.flex_none()
			.flex_wrap()
			.items_center()
			.gap_1()
			.pr(rems(Bico::SIZE_REM + 0.3))
			// -- Content
			.children(RunPopupTab::ORDER.map(|tab| {
				tab.pill(popup.active() == Some(tab))
					.unavailable(popup.is_unavailable(tab))
					.keyboard_focused(self.keyboard_control == Some(KeyboardControl::Tab(tab)))
					.on_click(cx.listener(move |this, _, win, cx| {
						win.focus(&this.focus, cx);
						this.keyboard_control = None;
						this.select_tab(tab, cx);
					}))
			}))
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
		self.benches.update(cx, |state, cx| state.activate_run_popup_tab(tab, cx));
		cx.notify();
	}

	fn move_control_focus(&mut self, direction: isize, cx: &mut Context<Self>) {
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
		let current = self
			.keyboard_control
			.and_then(|control| order.iter().position(|&item| item == control))
			.or_else(|| {
				popup
					.active()
					.and_then(|tab| RunPopupTab::ORDER.iter().position(|&item| item == tab))
			});
		self.keyboard_control = if direction < 0 {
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
		cx.notify();
	}

	fn activate_control(&mut self, cx: &mut Context<Self>) {
		let popup = self.benches.read(cx).run_popup();
		match self.keyboard_control {
			Some(KeyboardControl::Message(run_id, key)) if popup.run_id() == Some(run_id) => {
				self.toggle_message(key, cx);
			}
			Some(KeyboardControl::Tab(tab)) => self.select_tab(tab, cx),
			_ => {
				let tab = popup.active().unwrap_or(RunPopupTab::UserPrompt);
				self.select_tab(tab, cx);
			}
		}
	}

	fn toggle_message(&mut self, key: [usize; 2], cx: &mut Context<Self>) {
		self.benches.update(cx, |state, cx| state.toggle_run_popup_message(key, cx));
		cx.notify();
	}
}

/// Control presentation.
impl RunPopupTab {
	fn pill(self, selected: bool) -> Pill {
		let (id, tooltip, icon) = self.control();
		Pill::new(id, selected)
			.with_icon(icon)
			.with_label(self.label())
			.tooltip(tooltip)
	}

	fn control(self) -> (&'static str, &'static str, Svg) {
		match self {
			Self::UserPrompt => ("show-user-prompt", "Show submitted prompt", AppIcon::run_prompt()),
			Self::AiPrompt => ("show-ai-prompt", "Show stored AI requests", AppIcon::run_prompt()),
			Self::AiResponse => ("show-ai-response", "Show raw responses", AppIcon::run_response()),
			Self::UserResponse => ("show-user-response", "Show processed answer", AppIcon::run_response()),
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
			Self::AiResponse => "No raw AI response available.",
			Self::UserResponse => "No final response available",
		}
	}
}

// endregion: --- Support

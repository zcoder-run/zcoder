use super::bench_state::BenchState;
use crate::gui::assets::AppIcon;
use crate::gui::comp::{Bico, Pill};
use gpui::{
	App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled, Svg, Window, div,
	rems,
};
use gpui_component::scroll::ScrollableElement as _;
use zc_core::model::Id;
use zc_router::RunRawResponse;

pub(super) struct RunPopupView {
	run_id: Id,
	tab: RunPopupTab,
	text: SharedString,

	// -- States
	benches: Entity<BenchState>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RunPopupTab {
	Prompt,
	Response,
}

/// Constructor.
impl RunPopupView {
	pub(super) fn new(benches: Entity<BenchState>, run_id: Id, tab: RunPopupTab, app: &App) -> Option<Self> {
		let text = tab.text(benches.read(app), run_id)?;
		Some(Self {
			run_id,
			tab,
			text,
			benches,
		})
	}
}

/// Shared controls for the run status row and popup toolbar.
impl RunPopupTab {
	pub(super) fn button(self, selected: bool, available: bool, app: &App) -> Bico {
		let (id, _, tooltip, icon) = self.control();
		Bico::svg(id, icon, selected, app)
			.tooltip(tooltip)
			.disabled(!available)
	}

	pub(super) fn is_available(self, state: &BenchState) -> bool {
		match self {
			Self::Prompt => available_prompt(state.run().and_then(|run| run.prompt.as_deref())).is_some(),
			Self::Response => !state.raw_responses().is_empty(),
		}
	}
}

/// Rendering.
impl Render for RunPopupView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let body_id = match self.tab {
			RunPopupTab::Prompt => "run-popup-prompt-body",
			RunPopupTab::Response => "run-popup-response-body",
		};
		div()
			// -- Layout
			.size_full()
			.min_h_0()
			.min_w_0()
			.flex()
			.flex_col()
			.gap_2()
			// -- Content
			.child(self.div_toolbar(cx))
			.child(
				div()
					// -- Identity
					.id(body_id)
					// -- Layout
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
							// -- Content
							.child(self.text.clone())
							.overflow_y_scrollbar(),
					),
			)
	}
}

/// Sub Divs
impl RunPopupView {
	fn div_toolbar(&self, cx: &Context<Self>) -> impl IntoElement {
		let state = self.benches.read(cx);
		let current_run = state.run().is_some_and(|run| run.id == self.run_id);
		div()
			// -- Layout
			.flex()
			.flex_none()
			.h(rems(Pill::HEIGHT_REM))
			.items_center()
			.gap_1()
			.pr(rems(Bico::SIZE_REM + 0.3))
			// -- Content
			.children([RunPopupTab::Prompt, RunPopupTab::Response].map(|tab| {
				let selected = self.tab == tab;
				tab.pill(selected, selected || (current_run && tab.is_available(state)))
					.on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx)))
			}))
	}
}

// region:    --- Support

/// Tab selection.
impl RunPopupView {
	fn select_tab(&mut self, tab: RunPopupTab, cx: &mut Context<Self>) {
		if self.tab != tab
			&& let Some(text) = tab.text(self.benches.read(cx), self.run_id)
		{
			self.tab = tab;
			self.text = text;
			cx.notify();
		}
	}
}

/// Control presentation.
impl RunPopupTab {
	fn pill(self, selected: bool, available: bool) -> Pill {
		let (id, label, tooltip, icon) = self.control();
		Pill::new(id, selected)
			.with_icon(icon)
			.with_label(label)
			.tooltip(tooltip)
			.disabled(!available)
	}

	fn control(self) -> (&'static str, &'static str, &'static str, Svg) {
		match self {
			Self::Prompt => (
				"show-run-prompt",
				"prompt",
				"Show submitted prompt",
				AppIcon::run_prompt(),
			),
			Self::Response => (
				"show-run-responses",
				"response",
				"Show raw responses",
				AppIcon::run_response(),
			),
		}
	}
}

/// Run-scoped text.
impl RunPopupTab {
	fn text(self, state: &BenchState, run_id: Id) -> Option<SharedString> {
		let run = state.run().filter(|run| run.id == run_id)?;
		match self {
			Self::Prompt => available_prompt(run.prompt.as_deref()).map(SharedString::from),
			Self::Response => format_raw_responses(state.raw_responses()).map(SharedString::from),
		}
	}
}

pub(super) fn available_prompt(prompt: Option<&str>) -> Option<&str> {
	prompt.filter(|text| !text.trim().is_empty())
}

pub(super) fn format_raw_responses(responses: &[RunRawResponse]) -> Option<String> {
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

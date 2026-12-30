use super::bench_state::{BenchState, BenchStateEvent};
use super::run_popup_view::{RunPopupTab, RunPopupView};
use super::space_nav_view::SpaceNavView;
use super::title_view::TitleView;
use crate::gui::comp::TextPopup;
use crate::gui::theme::{MONO_FONT_FAMILY, ThemeColors};
use gpui::{
	AppContext, Context, Entity, Focusable, Hsla, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
	StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::Disableable;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use tokio::runtime::Handle;
use zc_core::model::Id;
use zc_router::RouterClient;

pub(super) struct SpaceView {
	attachment_error: Option<SharedString>,
	prompt_focus_pending: bool,

	// -- States
	benches: Entity<BenchState>,
	prompt: Entity<TextareaState>,
	_bench_observation: Subscription,
	_bench_subscription: Subscription,
	_prompt_subscription: Subscription,

	// -- Subviews
	title: Entity<TitleView>,
	nav: Entity<SpaceNavView>,
	text_popup: Entity<TextPopup>,
}

/// Constructor
impl SpaceView {
	pub(super) fn new(
		title: Entity<TitleView>,
		runtime: Handle,
		win: &mut Window,
		cx: &mut Context<Self>,
	) -> Self {
		// -- States
		let benches = cx.new(|cx| BenchState::new(runtime, cx));
		let prompt = cx.new(|cx| TextareaState::new(win, cx).auto_grow(1, 3).placeholder("Enter a prompt"));
		let bench_observation = cx.observe_in(&benches, win, |this, _, win, cx| {
			this.focus_prompt_if_ready(win, cx);
		});
		let prompt_subscription = cx.subscribe(&prompt, |this, _, event, cx| {
			if matches!(event, InputEvent::PressEnter { secondary: true, .. }) {
				this.submit_prompt(cx);
			}
		});
		let bench_subscription = cx.subscribe_in(&benches, win, |this, _, event, win, cx| {
			if matches!(event, BenchStateEvent::SelectionChanged | BenchStateEvent::DisplayedRunChanged) {
				this.text_popup.update(cx, |popup, cx| popup.close(win, cx));
			}
			let clear = match event {
				BenchStateEvent::SelectionChanged => true,
				BenchStateEvent::DisplayedRunChanged => false,
				BenchStateEvent::PromptAccepted(submitted) => {
					this.prompt.read(cx).value().as_str() == submitted.as_str()
				}
			};
			if clear {
				this.prompt.update(cx, |input, cx| input.set_value("", win, cx));
			}
		});

		// -- Subviews
		let nav = cx.new(|_| SpaceNavView::new(benches.clone()));
		let text_popup = cx.new(TextPopup::new);
		Self {
			attachment_error: None,
			prompt_focus_pending: false,
			benches,
			prompt,
			_bench_observation: bench_observation,
			_bench_subscription: bench_subscription,
			_prompt_subscription: prompt_subscription,
			title,
			nav,
			text_popup,
		}
	}
}

/// Connection status.
impl SpaceView {
	pub(super) fn connect(&mut self, client: RouterClient, focus_prompt: bool, cx: &mut Context<Self>) {
		self.attachment_error = None;
		self.prompt_focus_pending |= focus_prompt;
		self.benches.update(cx, |state, cx| state.connect(client, cx));
		cx.notify();
	}

	pub(super) fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
		if !connected {
			self.benches.update(cx, BenchState::disconnect);
		}
	}

	pub(super) fn set_attachment_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
		self.attachment_error = error;
		cx.notify();
	}
}

/// Prompt focus.
impl SpaceView {
	pub(super) fn request_prompt_focus(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		self.prompt_focus_pending = true;
		self.focus_prompt_if_ready(win, cx);
	}
}

/// Rendering
impl Render for SpaceView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let state = self.benches.read(cx);
		let text_popup = self.text_popup.read(cx).is_open().then(|| self.text_popup.clone());
		div()
			// -- Layout
			.relative()
			.min_h_0()
			.min_w_0()
			.flex_1()
			.flex()
			// -- Content
			.child(self.nav.clone())
			.child(self.div_main_pane(state, cx))
			.children(text_popup)
	}
}

/// Sub Divs
impl SpaceView {
	fn div_main_pane(&self, state: &BenchState, cx: &Context<Self>) -> impl IntoElement {
		div()
			// -- Layout
			.flex_1()
			.min_w_0()
			.min_h_0()
			.flex()
			.flex_col()
			// -- Content
			.child(self.title.clone())
			.child(self.div_bench_content(state, cx))
			.children(self.attachment_error.clone())
	}

	fn div_bench_content(&self, state: &BenchState, cx: &Context<Self>) -> impl IntoElement {
		let draft = self.prompt.read(cx).value();
		let send_label = if state.sending() { "Sending..." } else { "Send" };
		let retry = state.refresh_error().filter(|_| state.connected()).map(|err| {
			div()
				// -- Layout
				.flex()
				.items_center()
				.gap_2()
				// -- Content
				.child(err.to_owned())
				.child(Button::new("retry-bench").label("Retry").on_click(cx.listener(|this, _, _, cx| {
					this.benches.update(cx, BenchState::retry);
				})))
		});
		div()
			// -- Layout
			.flex_1()
			.min_w_0()
			.min_h_0()
			.flex()
			.flex_col()
			.gap_2()
			.p_3()
			// -- Content
			.children(retry)
			.child(self.div_result(state, cx))
			.children(state.submit_error().map(str::to_owned))
			.children(state.selected().map(|_| {
				div()
					// -- Layout
					.flex()
					.flex_none()
					.items_end()
					.gap_2()
					// -- Content
					.child(
						div()
							// -- Layout
							.flex_1()
							.min_w_0()
							// -- Content
							.child(Textarea::new(&self.prompt)),
					)
					.child(
						Button::new("send-bench-prompt")
							.primary()
							.label(send_label)
							.disabled(!state.can_submit() || draft.trim().is_empty())
							.on_click(cx.listener(|this, _, _, cx| this.submit_prompt(cx))),
					)
			}))
	}

	fn div_result(&self, state: &BenchState, cx: &Context<Self>) -> impl IntoElement {
		let colors = &cx.global::<ThemeColors>().chat;
		let run = state.run();
		let empty_message = if run.is_some() {
			None
		} else if state.loading_result() {
			Some("Loading latest result...")
		} else if state.refresh_error().is_some() || !state.connected() {
			Some("Latest result unavailable.")
		} else if state.selected().is_some() {
			Some("No runs in this bench yet.")
		} else if state.loading_benches() {
			Some("Loading benches...")
		} else {
			Some("Select a bench.")
		};
		let prompt = run
			.and_then(|run| run.prompt.as_ref())
			.map(|prompt| self.div_run_block(colors.bar_prompt, prompt.clone()));
		let work = run.map(|run| {
			let run_id = run.id;
			let status = if run.error.is_some() {
				"Run failed."
			} else if run.end.is_none() && run.end_state.is_none() {
				"Run in progress..."
			} else if run.answer.is_none() {
				"This run finished without an answer."
			} else {
				"Run finished."
			};
			let metrics = format_run_metrics(run.total_cost, state.run_elapsed_seconds()).map(|metrics| {
				div()
					// -- Layout
					.flex_none()
					// -- Style
					.font_family(MONO_FONT_FAMILY)
					.text_sm()
					.text_color(colors.txt.opacity(0.75))
					// -- Content
					.child(metrics)
			});
			self.div_run_block(
				colors.bar_work,
				div()
					// -- Layout
					.flex()
					.items_center()
					.gap_2()
					// -- Content
					.child(
						div()
							// -- Layout
							.flex_1()
							.min_w_0()
							// -- Content
							.child(status),
					)
					.children(metrics)
					.child(
						div()
							// -- Layout
							.flex()
							.flex_none()
							.items_center()
							.gap_1()
							// -- Content
							.children([RunPopupTab::Prompt, RunPopupTab::Response].map(|tab| {
								tab.button(false, tab.is_available(state), cx)
									.on_click(cx.listener(move |this, _, win, cx| {
										this.show_run_popup(run_id, tab, win, cx);
									}))
							})),
					),
			)
		});
		let result = run.and_then(|run| {
			if let Some(error) = &run.error {
				Some(self.div_run_block(colors.bar_error, error.clone()))
			} else {
				run.answer
					.as_ref()
					.map(|answer| self.div_run_block(colors.bar_answer, answer.clone()))
			}
		});

		div()
			// -- Identity
			.id("bench-latest-result")
			// -- Layout
			.flex_1()
			.min_h_0()
			.min_w_0()
			.flex()
			.flex_col()
			.gap_2()
			.p_3()
			.overflow_y_scroll()
			// -- Style
			.text_color(colors.txt)
			// -- Content
			.children(empty_message)
			.children(work)
			.children(prompt)
			.children(result)
	}

	fn div_run_block(&self, marker: Hsla, content: impl IntoElement) -> impl IntoElement {
		div()
			// -- Layout
			.flex()
			.flex_none()
			.gap_2()
			// -- Content
			.child(
				div()
					// -- Layout
					.w(px(2.))
					.flex_none()
					// -- Style
					.bg(marker),
			)
			.child(
				div()
					// -- Layout
					.flex_1()
					.min_w_0()
					// -- Content
					.child(content),
			)
	}
}


// region:    --- Support

/// Deferred prompt focus.
impl SpaceView {
	fn focus_prompt_if_ready(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		if !self.prompt_focus_pending || self.benches.read(cx).selected().is_none() {
			return;
		}
		self.prompt_focus_pending = false;
		if self.text_popup.read(cx).is_open() {
			self.text_popup.update(cx, |popup, cx| popup.close(win, cx));
		}
		self.prompt.read(cx).focus_handle(cx).focus(win, cx);
	}
}

/// Prompt submission.
impl SpaceView {
	fn submit_prompt(&mut self, cx: &mut Context<Self>) {
		let draft = self.prompt.read(cx).value().to_string();
		self.benches.update(cx, |state, cx| state.submit(draft, cx));
	}
}

fn format_run_metrics(cost: Option<f64>, elapsed_seconds: Option<f64>) -> Option<String> {
	let price = cost.map(|cost| format!("${cost:.4}").replace('.', ","));
	let duration = elapsed_seconds.map(|seconds| format!("{seconds:.1}s"));
	match (price, duration) {
		(Some(price), Some(duration)) => Some(format!("{price} | {duration}")),
		(Some(metric), None) | (None, Some(metric)) => Some(metric),
		(None, None) => None,
	}
}

/// Run text actions.
impl SpaceView {
	fn show_run_popup(&self, run_id: Id, tab: RunPopupTab, win: &mut Window, cx: &mut Context<Self>) {
		if let Some(view) = RunPopupView::new(self.benches.clone(), run_id, tab, cx) {
			let content = cx.new(|_| view);
			self.text_popup.update(cx, |popup, cx| popup.open(content.into(), win, cx));
		}
	}
}

// endregion: --- Support

 // region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::super::run_popup_view::{available_prompt, format_raw_responses};
	use zc_router::RunRawResponse;

	#[test]
	fn test_gui_view_space_view_available_prompt() -> Result<()> {
		// -- Setup & Fixtures
		let prompt = "  first line\nsecond line\n";
		let cases = [(None, None), (Some(" \n\t"), None), (Some(prompt), Some(prompt))];

		// -- Exec & Check
		for (input, expected) in cases {
			assert_eq!(available_prompt(input), expected);
		}
		Ok(())
	}

	#[test]
	fn test_gui_view_space_view_format_raw_responses() -> Result<()> {
		// -- Setup & Fixtures
		let responses = [
			RunRawResponse { call_number: 2, raw_text: "\nfirst\n<AIProg>content</AIProg>\n".into() },
			RunRawResponse { call_number: 5, raw_text: "  second\n".into() },
		];

		// -- Exec
		let empty = format_raw_responses(&[]);
		let single = format_raw_responses(&responses[..1]);
		let multiple = format_raw_responses(&responses);

		// -- Check
		assert_eq!(empty, None);
		assert_eq!(single.as_deref(), Some(responses[0].raw_text.as_str()));
		assert_eq!(multiple.as_deref(), Some("Call 2\n\n\nfirst\n<AIProg>content</AIProg>\n\n\nCall 5\n\n  second\n"));
		Ok(())
	}
}

// endregion: --- Tests

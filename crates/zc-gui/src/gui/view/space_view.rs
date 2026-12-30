use super::bench_state::{BenchState, BenchStateEvent};
use super::title_view::TitleView;
use crate::gui::app::TITLEBAR_H;
use crate::gui::theme::{MONO_FONT_FAMILY, ThemeColors};
use gpui::{
	AppContext, Context, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
	StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::Disableable;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use tokio::runtime::Handle;
use zc_core::model::Bench;
use zc_router::RouterClient;

pub(super) struct SpaceView {
	attachment_error: Option<SharedString>,

	// -- States
	benches: Entity<BenchState>,
	prompt: Entity<TextareaState>,
	_bench_subscription: Subscription,
	_prompt_subscription: Subscription,

	// -- Subviews
	title: Entity<TitleView>,
}

/// Constructor
impl SpaceView {
	pub(super) fn new(
		title: Entity<TitleView>,
		runtime: Handle,
		win: &mut Window,
		cx: &mut Context<Self>,
	) -> Self {
		let benches = cx.new(|cx| BenchState::new(runtime, cx));
		let prompt = cx.new(|cx| TextareaState::new(win, cx).auto_grow(1, 3).placeholder("Enter a prompt"));
		let prompt_subscription = cx.subscribe(&prompt, |this, _, event, cx| {
			if matches!(event, InputEvent::PressEnter { secondary: true, .. }) {
				this.submit_prompt(cx);
			}
		});
		let bench_subscription = cx.subscribe_in(&benches, win, |this, _, event, win, cx| {
			let clear = match event {
				BenchStateEvent::SelectionChanged => true,
				BenchStateEvent::PromptAccepted(submitted) => {
					this.prompt.read(cx).value().as_str() == submitted.as_str()
				}
			};
			if clear {
				this.prompt.update(cx, |input, cx| input.set_value("", win, cx));
			}
		});
		Self {
			attachment_error: None,
			benches,
			prompt,
			_bench_subscription: bench_subscription,
			_prompt_subscription: prompt_subscription,
			title,
		}
	}
}

/// Connection status.
impl SpaceView {
	pub(super) fn connect(&mut self, client: RouterClient, cx: &mut Context<Self>) {
		self.attachment_error = None;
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

/// Rendering
impl Render for SpaceView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let state = self.benches.read(cx);
		div()
			// -- Layout
			.min_h_0()
			.min_w_0()
			.flex_1()
			.flex()
			// -- Content
			.child(self.div_bench_list(state, cx))
			.child(self.div_main_pane(state, cx))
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

	fn div_bench_list(&self, state: &BenchState, cx: &Context<Self>) -> impl IntoElement {
		let colors = &cx.global::<ThemeColors>().side_bar;
		let status = if !state.connected() {
			Some("Workspace disconnected.")
		} else if state.benches().is_empty() && state.loading_benches() {
			Some("Loading benches...")
		} else if state.benches().is_empty() && state.refresh_error().is_none() {
			Some("No active benches.")
		} else {
			None
		};
		div()
			// -- Layout
			.w(px(184.))
			.h_full()
			.flex_none()
			.flex()
			.flex_col()
			.pt(px(TITLEBAR_H))
			// -- Style
			.bg(colors.bkg)
			.text_color(colors.txt_row)
			// -- Content
			.child(
				div()
					// -- Identity
					.id("bench-sidebar")
					// -- Layout
					.flex_1()
					.min_h_0()
					.flex()
					.flex_col()
					.gap_1()
					.p_2()
					.overflow_y_scroll()
					// -- Content
					.children(status)
					.children(state.benches().iter().map(|bench| self.div_bench_row(bench, state, cx))),
			)
	}

	fn div_bench_row(&self, bench: &Bench, state: &BenchState, cx: &Context<Self>) -> impl IntoElement {
		let id = bench.id;
		let selected = state.selected() == Some(id);
		let colors = &cx.global::<ThemeColors>().side_bar;
		let hover = if selected { colors.bkg_selected_hover } else { colors.bkg_hover };
		div()
			// -- Identity
			.id(SharedString::from(id.to_string()))
			// -- Layout
			.flex_none()
			.px_2()
			.py_1()
			// -- Style
			.truncate()
			.rounded_md()
			.cursor_pointer()
			.bg(if selected { colors.bkg_selected_row } else { colors.bkg })
			.text_color(if selected { colors.txt_selected_row } else { colors.txt_row })
			// -- Content
			.child(bench.name.clone())
			// -- Behavior
			.hover(move |style| style.bg(hover))
			.on_click(cx.listener(move |this, _, _, cx| {
				this.benches.update(cx, |state, cx| state.select(id, cx));
			}))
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
					.items_start()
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
					.children(metrics),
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

// endregion: --- Support

 // region:    --- Tests

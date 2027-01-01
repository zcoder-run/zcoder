use super::super::agent::AgentsDialogView;
use super::super::title_view::TitleView;
use super::bench_state::{BenchState, BenchStateEvent};
use super::run_popup_view::RunPopupView;
use super::space_nav_view::SpaceNavView;
use crate::gui::assets::AppIcon;
use crate::gui::comp::{Bico, TextPopup};
use crate::gui::theme::{MONO_FONT_FAMILY, ThemeColors};
use gpui::{
	AppContext, Bounds, Context, DispatchPhase, Entity, Focusable, HitboxBehavior, Hsla, InteractiveElement,
	IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render,
	ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, canvas, div, fill, point, px,
	size,
};
use gpui_component::Disableable;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use std::cell::Cell;
use std::rc::Rc;
use tokio::runtime::Handle;
use zc_core::model::Id;
use zc_router::{RouterClient, RunModelInfo};

const SCROLLBAR_WIDTH: Pixels = px(12.);
const SCROLLBAR_THUMB_WIDTH: Pixels = px(6.);
const SCROLLBAR_THUMB_MIN_LENGTH: Pixels = px(24.);

pub struct SpaceView {
	attachment_error: Option<SharedString>,
	prompt_focus_pending: bool,
	result_scroll: ScrollHandle,

	/// Pointer distance from the top of the thumb while it is being dragged.
	result_scroll_grab: Rc<Cell<Option<Pixels>>>,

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
	pub fn new(title: Entity<TitleView>, runtime: Handle, win: &mut Window, cx: &mut Context<Self>) -> Self {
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
			let editor_open = this.text_popup.read(cx).is_editor();
			let close_popup = match event {
				BenchStateEvent::WorkspaceDisconnected => true,
				BenchStateEvent::SelectionChanged | BenchStateEvent::DisplayedRunChanged => !editor_open,
				BenchStateEvent::PromptAccepted(_) => false,
			};
			if close_popup {
				this.text_popup.update(cx, |popup, cx| popup.close(win, cx));
			}
			let clear = match event {
				BenchStateEvent::SelectionChanged => true,
				BenchStateEvent::DisplayedRunChanged | BenchStateEvent::WorkspaceDisconnected => false,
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
			result_scroll: ScrollHandle::new(),
			result_scroll_grab: Rc::default(),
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
	pub fn connect(&mut self, client: RouterClient, focus_prompt: bool, cx: &mut Context<Self>) {
		self.attachment_error = None;
		self.prompt_focus_pending |= focus_prompt;
		self.benches.update(cx, |state, cx| state.connect(client, cx));
		cx.notify();
	}

	pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
		if !connected {
			self.benches.update(cx, BenchState::disconnect);
		}
	}

	pub fn set_attachment_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
		self.attachment_error = error;
		cx.notify();
	}
}

/// Prompt focus.
impl SpaceView {
	pub fn request_prompt_focus(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		self.prompt_focus_pending = true;
		self.focus_prompt_if_ready(win, cx);
	}
}

/// Agents dialog.
impl SpaceView {
	pub(in crate::gui) fn show_agents(
		&mut self,
		client: RouterClient,
		runtime: Handle,
		win: &mut Window,
		cx: &mut Context<Self>,
	) {
		if !self.benches.read(cx).connected() || self.text_popup.read(cx).is_editor() {
			return;
		}
		let content = cx.new(|cx| AgentsDialogView::new(client, runtime, win, cx));
		self.text_popup
			.update(cx, |popup, cx| popup.open_editor(content.into(), win, cx));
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
				.child(
					Button::new("retry-bench")
						.label("Retry")
						.on_click(cx.listener(|this, _, _, cx| {
							this.benches.update(cx, BenchState::retry);
						})),
				)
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
			let can_show_details = state.connected();
			let running = run.end.is_none() && run.end_state.is_none() && run.error.is_none();
			let status = if run.error.is_some() {
				"Run failed."
			} else if running {
				"Run in progress..."
			} else if run.answer.is_none() {
				"This run finished without an answer."
			} else {
				"Run finished."
			};
			let metrics = format_run_metrics(
				state.run_model_info(),
				running,
				run.total_cost,
				state.run_elapsed_seconds(),
			)
			.map(|metrics| {
				div()
					// -- Layout
					.min_w_0()
					.truncate()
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
							.child(
								Bico::svg("show-run-details", AppIcon::run_response(), false, cx)
									.tooltip("Show run details")
									.disabled(!can_show_details)
									.on_click(cx.listener(move |this, _, win, cx| {
										this.show_run_popup(run_id, win, cx);
									})),
							),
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
			// -- Layout
			.relative()
			.flex_1()
			.min_h_0()
			.min_w_0()
			.overflow_hidden()
			.child(
				div()
					// -- Identity
					.id("bench-latest-result")
					// -- Layout
					.absolute()
					.inset_0()
					.flex()
					.flex_col()
					.gap_2()
					.p_3()
					// -- Style
					.text_color(colors.txt)
					// -- Content
					.children(empty_message)
					.children(work)
					.children(prompt)
					.children(result)
					.overflow_y_scroll()
					.track_scroll(&self.result_scroll),
			)
			.child(
				// Pin the overlay to the viewport, otherwise the scrollbar is placed after the full-height content and clipped.
				div()
					// -- Layout
					.absolute()
					.inset_0()
					// -- Content
					.child(self.div_result_scrollbar(colors.txt)),
			)
	}

	/// Painted from the app colors and the metrics of the scroll area, which is laid out earlier in the same frame.
	fn div_result_scrollbar(&self, color: Hsla) -> impl IntoElement {
		let scroll = self.result_scroll.clone();
		let grab = self.result_scroll_grab.clone();
		canvas(
			|bounds, win, _| win.insert_hitbox(bounds, HitboxBehavior::Normal),
			move |track, hitbox, win, _| {
				let Some(thumb) = ScrollThumb::from_scroll(track, &scroll) else {
					grab.set(None);
					return;
				};

				// -- Paint
				let thumb_bounds = Bounds {
					origin: point(
						track.origin.x + (track.size.width - SCROLLBAR_THUMB_WIDTH) / 2.,
						track.origin.y + thumb.top,
					),
					size: size(SCROLLBAR_THUMB_WIDTH, thumb.length),
				};
				win.paint_quad(fill(track, color.opacity(0.08)));
				win.paint_quad(fill(thumb_bounds, color.opacity(0.5)).corner_radii(px(3.)));

				// -- Start drag, or jump to the clicked track position
				win.on_mouse_event({
					let scroll = scroll.clone();
					let grab = grab.clone();
					move |event: &MouseDownEvent, phase: DispatchPhase, win, app| {
						if !phase.bubble() || event.button != MouseButton::Left || !hitbox.is_hovered(win) {
							return;
						}
						let pointer = event.position.y - track.origin.y;
						let on_thumb = pointer >= thumb.top && pointer <= thumb.top + thumb.length;
						let distance = if on_thumb {
							pointer - thumb.top
						} else {
							thumb.length / 2.
						};
						grab.set(Some(distance));
						scroll.set_offset(point(scroll.offset().x, thumb.offset_at(pointer - distance)));
						app.stop_propagation();
						win.refresh();
					}
				});

				// -- Drag
				win.on_mouse_event({
					let grab = grab.clone();
					move |event: &MouseMoveEvent, phase: DispatchPhase, win, app| {
						if !phase.capture() {
							return;
						}
						let Some(distance) = grab.get() else {
							return;
						};
						if event.pressed_button != Some(MouseButton::Left) {
							grab.set(None);
							return;
						}
						let top = event.position.y - track.origin.y - distance;
						scroll.set_offset(point(scroll.offset().x, thumb.offset_at(top)));
						app.stop_propagation();
						win.refresh();
					}
				});

				// -- End drag
				win.on_mouse_event(move |_: &MouseUpEvent, phase: DispatchPhase, _, _| {
					if phase.capture() {
						grab.set(None);
					}
				});
			},
		)
		// -- Layout
		.absolute()
		.top_0()
		.right_0()
		.bottom_0()
		.w(SCROLLBAR_WIDTH)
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

/// Vertical thumb geometry, relative to the top of the track.
#[derive(Clone, Copy)]
struct ScrollThumb {
	top: Pixels,
	length: Pixels,
	travel: Pixels,
	max_scroll: Pixels,
}

/// Constructors
impl ScrollThumb {
	/// Returns `None` when the content fits in the viewport.
	fn new(track: Pixels, viewport: Pixels, content: Pixels, offset: Pixels) -> Option<Self> {
		let max_scroll = content - viewport;
		if viewport <= px(0.) || max_scroll < px(1.) {
			return None;
		}
		let length = (track * (viewport / content)).max(SCROLLBAR_THUMB_MIN_LENGTH);
		let travel = track - length;
		if travel <= px(0.) {
			return None;
		}
		let top = travel * (-offset / max_scroll).clamp(0., 1.);
		Some(Self {
			top,
			length,
			travel,
			max_scroll,
		})
	}

	fn from_scroll(track: Bounds<Pixels>, scroll: &ScrollHandle) -> Option<Self> {
		let viewport = scroll.bounds();
		let first = scroll.bounds_for_item(0)?;
		let last = scroll.bounds_for_item(scroll.children_count().checked_sub(1)?)?;
		// Child bounds exclude the scroll offset, so the gap above the first child is the container padding.
		let padding = first.top() - viewport.top();
		let content = last.bottom() - first.top() + padding * 2.;
		Self::new(track.size.height, viewport.size.height, content, scroll.offset().y)
	}
}

/// Scroll position.
impl ScrollThumb {
	/// Scroll offset that places the top of the thumb at `top`, zero or negative as GPUI expects.
	fn offset_at(&self, top: Pixels) -> Pixels {
		self.max_scroll * -(top / self.travel).clamp(0., 1.)
	}
}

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

fn format_run_metrics(
	model: Option<&RunModelInfo>,
	running: bool,
	cost: Option<f64>,
	elapsed_seconds: Option<f64>,
) -> Option<String> {
	let name = model.and_then(|model| {
		if running {
			model.resolved_model.as_deref()
		} else {
			model.response_model.as_deref().or(model.resolved_model.as_deref())
		}
	});
	let price = if running {
		model
			.and_then(|model| model.rates)
			.map(|rates| format!("${}/${} MTokens", rates.input_per_million, rates.output_per_million))
	} else {
		cost.map(|cost| format!("${cost:.4}").replace('.', ","))
	};
	let duration = elapsed_seconds.map(|seconds| format!("{seconds:.1}s"));
	let parts: Vec<_> = [name, price.as_deref(), duration.as_deref()].into_iter().flatten().collect();
	(!parts.is_empty()).then(|| parts.join(" | "))
}

/// Run text actions.
impl SpaceView {
	fn show_run_popup(&self, run_id: Id, win: &mut Window, cx: &mut Context<Self>) {
		if self.text_popup.read(cx).is_open() || !self.benches.update(cx, |state, cx| state.open_run_popup(run_id, cx))
		{
			return;
		}
		let content = cx.new(|cx| RunPopupView::new(self.benches.clone(), cx));
		let focus = content.read(cx).focus().clone();
		let benches = self.benches.downgrade();
		self.text_popup.update(cx, |popup, cx| {
			popup.open_interactive(
				content.into(),
				&focus,
				move |app| {
					let _ = benches.update(app, BenchState::close_run_popup);
				},
				win,
				cx,
			);
		});
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::super::bench_state::{available_prompt_for_run_popup as available_prompt, format_raw_responses};
	use super::{ScrollThumb, format_run_metrics};
	use gpui::px;
	use zc_router::{RunModelInfo, RunModelRates, RunRawResponse};

	#[test]
	fn test_gui_view_space_view_format_run_metrics_running_and_finished() -> Result<()> {
		// -- Setup & Fixtures
		let model = RunModelInfo {
			resolved_model: Some("model_name".into()),
			response_model: Some("response_model_name".into()),
			rates: Some(RunModelRates {
				input_per_million: 2.5,
				output_per_million: 10.,
			}),
		};

		// -- Exec & Check
		let active = format_run_metrics(Some(&model), true, Some(0.0012), Some(2.));
		assert_eq!(active.as_deref(), Some("model_name | $2.5/$10 MTokens | 2.0s"));
		let finished = format_run_metrics(Some(&model), false, Some(0.0012), Some(2.));
		assert_eq!(finished.as_deref(), Some("response_model_name | $0,0012 | 2.0s"));

		let unpriced = RunModelInfo {
			response_model: None,
			rates: None,
			..model
		};
		for running in [true, false] {
			let metrics = format_run_metrics(Some(&unpriced), running, None, Some(2.));
			assert_eq!(metrics.as_deref(), Some("model_name | 2.0s"));
		}
		assert_eq!(format_run_metrics(None, true, None, None), None);
		Ok(())
	}

	#[test]
	fn test_gui_view_space_view_scroll_thumb() -> Result<()> {
		// -- Setup & Fixtures
		let height = px(100.);

		// -- Exec
		let fits = ScrollThumb::new(height, height, height, px(0.));
		let thumb = ScrollThumb::new(height, height, px(400.), px(-150.)).ok_or("should have a thumb")?;

		// -- Check
		assert!(fits.is_none());
		assert_eq!(thumb.length, px(25.));
		assert_eq!(thumb.top, px(37.5));
		assert_eq!(thumb.offset_at(thumb.top), px(-150.));
		assert_eq!(thumb.offset_at(px(500.)), px(-300.));
		Ok(())
	}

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
			RunRawResponse {
				call_number: 2,
				raw_text: "\nfirst\n<AIProg>content</AIProg>\n".into(),
			},
			RunRawResponse {
				call_number: 5,
				raw_text: "  second\n".into(),
			},
		];

		// -- Exec
		let empty = format_raw_responses(&[]);
		let single = format_raw_responses(&responses[..1]);
		let multiple = format_raw_responses(&responses);

		// -- Check
		assert_eq!(empty, None);
		assert_eq!(single.as_deref(), Some(responses[0].raw_text.as_str()));
		assert_eq!(
			multiple.as_deref(),
			Some("Call 2\n\n\nfirst\n<AIProg>content</AIProg>\n\n\nCall 5\n\n  second\n")
		);
		Ok(())
	}
}

// endregion: --- Tests

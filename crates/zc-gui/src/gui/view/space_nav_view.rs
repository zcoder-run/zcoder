use super::bench_state::BenchState;
use crate::gui::app::TITLEBAR_H;
use crate::gui::theme::ThemeColors;
use gpui::{
	Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement,
	Styled, Window, div, px,
};
use zc_core::model::Bench;

pub(super) struct SpaceNavView {
	// -- States
	benches: Entity<BenchState>,
}

/// Constructor
impl SpaceNavView {
	pub(super) fn new(benches: Entity<BenchState>) -> Self {
		Self { benches }
	}
}

/// Rendering
impl Render for SpaceNavView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let state = self.benches.read(cx);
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
			// -- Style
			.bg(colors.bkg)
			.text_color(colors.txt_row)
			// -- Content
			.child(self.div_nav_header(state, cx))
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
					.children(state.create_error().map(str::to_owned))
					.children(state.benches().iter().map(|bench| self.div_bench_row(bench, state, cx))),
			)
	}
}

/// Sub Divs
impl SpaceNavView {
	fn div_nav_header(&self, state: &BenchState, cx: &Context<Self>) -> impl IntoElement {
		let colors = cx.global::<ThemeColors>();
		let enabled = state.can_create_bench();
		let hover = colors.side_bar.bkg_hover;
		let button = div()
			// -- Identity
			.id("create-bench")
			// -- Layout
			.size(px(22.))
			.flex()
			.items_center()
			.justify_center()
			// -- Style
			.rounded_full()
			.bg(colors.side_bar.bkg_selected_row)
			.text_color(if enabled { colors.base.ico_default } else { colors.base.ico_disabled })
			// -- Content
			.child("+");
		let button = if enabled {
			button
				.cursor_pointer()
				// -- Behavior
				.hover(move |style| style.bg(hover))
				.on_click(cx.listener(|this, _, _, cx| {
					this.benches.update(cx, BenchState::create_bench);
				}))
		} else {
			button
		};
		div()
			// -- Layout
			.h(px(TITLEBAR_H))
			.flex_none()
			.flex()
			.items_center()
			.justify_end()
			.pr_3()
			// -- Content
			.child(button)
	}

	fn div_bench_row(&self, bench: &Bench, state: &BenchState, cx: &Context<Self>) -> impl IntoElement {
		let id = bench.id;
		let selected = state.selected() == Some(id);
		let colors = &cx.global::<ThemeColors>().side_bar;
		let hover = if selected {
			colors.bkg_selected_hover
		} else {
			colors.bkg_hover
		};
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
			.text_color(if selected {
				colors.txt_selected_row
			} else {
				colors.txt_row
			})
			// -- Content
			.child(bench.name.clone())
			// -- Behavior
			.hover(move |style| style.bg(hover))
			.on_click(cx.listener(move |this, _, _, cx| {
				this.benches.update(cx, |state, cx| state.select(id, cx));
			}))
	}
}

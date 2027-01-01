use super::agents_state::AgentsState;
use crate::gui::assets::AppIcon;
use crate::gui::comp::Ico;
use crate::gui::theme::ThemeColors;
use gpui::{
	Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement,
	Styled, Window, div, px,
};
use zc_core::model::AgentSummary;

pub(super) struct AgentsNavSide {
	// -- States
	state: Entity<AgentsState>,
}

/// Constructor.
impl AgentsNavSide {
	pub(super) fn new(state: Entity<AgentsState>) -> Self {
		Self { state }
	}
}

/// Rendering.
impl Render for AgentsNavSide {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let state = self.state.read(cx);
		let colors = &cx.global::<ThemeColors>().side_bar;
		div()
			// -- Identity
			.id("agents-sidebar")
			// -- Layout
			.w(px(224.))
			.max_w(gpui::relative(0.4))
			.min_h_0()
			.flex_none()
			.flex()
			.flex_col()
			.gap_1()
			.p_2()
			.overflow_y_scroll()
			// -- Style
			.bg(colors.bkg)
			.text_color(colors.txt_row)
			// -- Content
			.children(state.agents().iter().map(|agent| self.div_agent_row(agent, state, cx)))
	}
}

/// Sub Divs
impl AgentsNavSide {
	fn div_agent_row(&self, agent: &AgentSummary, state: &AgentsState, cx: &Context<Self>) -> impl IntoElement {
		let id = agent.id;
		let selected = state.selected() == Some(id);
		let busy = state.operation().is_some();
		let icon = if agent.space_id.is_none() {
			AppIcon::global()
		} else {
			AppIcon::space()
		};
		let colors = &cx.global::<ThemeColors>().side_bar;
		let background = if selected { colors.bkg_selected_row } else { colors.bkg };
		let foreground = if selected {
			colors.txt_selected_row
		} else {
			colors.txt_row
		};
		let hover = if busy {
			background
		} else if selected {
			colors.bkg_selected_hover
		} else {
			colors.bkg_hover
		};
		div()
			// -- Identity
			.id(SharedString::from(id.to_string()))
			// -- Layout
			.flex_none()
			.min_w_0()
			.flex()
			.items_center()
			.gap_2()
			.px_2()
			.py_1()
			// -- Style
			.rounded_md()
			.bg(background)
			.text_color(foreground)
			// -- Content
			.child(Ico::new(icon, foreground))
			.child(
				div()
					.min_w_0()
					.flex_1()
					// -- Style
					.truncate()
					// -- Content
					.child(agent.name.clone()),
			)
			// -- Behavior
			.hover(move |style| style.bg(hover))
			.on_click(cx.listener(move |this, _, win, cx| {
				this.state.update(cx, |state, cx| state.select(id, win, cx));
			}))
	}
}

use super::agents_state::AgentsState;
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
			.w(px(184.))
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
		let scope = if agent.space_id.is_none() { "Global" } else { "Workspace" };
		let colors = &cx.global::<ThemeColors>().side_bar;
		let background = if selected { colors.bkg_selected_row } else { colors.bkg };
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
			.px_2()
			.py_1()
			// -- Style
			.rounded_md()
			.bg(background)
			.text_color(if selected { colors.txt_selected_row } else { colors.txt_row })
			// -- Content
			.child(
				div()
					// -- Style
					.truncate()
					// -- Content
					.child(agent.name.clone()),
			)
			.child(
				div()
					// -- Style
					.text_sm()
					// -- Content
					.child(scope),
			)
			// -- Behavior
			.hover(move |style| style.bg(hover))
			.on_click(cx.listener(move |this, _, win, cx| {
				this.state.update(cx, |state, cx| state.select(id, win, cx));
			}))
	}
}

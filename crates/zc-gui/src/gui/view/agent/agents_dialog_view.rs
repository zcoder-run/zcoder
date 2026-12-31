use super::agents_nav_side::AgentsNavSide;
use super::agents_state::{AgentsState, Operation};
use crate::gui::comp::Bico;
use crate::gui::fmc::AgentFmc;
use gpui::{
	AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
	Styled, Window, div, rems,
};
use gpui_component::Disableable;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Textarea;
use tokio::runtime::Handle;
use zc_router::RouterClient;

pub(in crate::gui) struct AgentsDialogView {
	// -- States
	state: Entity<AgentsState>,

	// -- Subviews
	nav: Entity<AgentsNavSide>,
}

/// Constructor.
impl AgentsDialogView {
	pub(in crate::gui) fn new(client: RouterClient, runtime: Handle, win: &mut Window, cx: &mut Context<Self>) -> Self {
		// -- States
		let fmc = cx.new(|_| AgentFmc::new(client, runtime));
		let state = cx.new(|cx| AgentsState::new(fmc, win, cx));

		// -- Subviews
		let nav = cx.new(|_| AgentsNavSide::new(state.clone()));
		Self { state, nav }
	}
}

/// Rendering.
impl Render for AgentsDialogView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let state = self.state.read(cx);
		div()
			// -- Layout
			.size_full()
			.min_h_0()
			.min_w_0()
			.flex()
			.flex_col()
			.gap_2()
			// -- Content
			.child(
				div()
					// -- Layout
					.h(rems(Bico::SIZE_REM))
					.flex_none()
					.flex()
					.items_center()
					.pr(rems(Bico::SIZE_REM + 0.3))
					// -- Content
					.child("Agents"),
			)
			.child(
				div()
					// -- Layout
					.flex_1()
					.min_h_0()
					.min_w_0()
					.flex()
					.gap_2()
					// -- Content
					.child(self.nav.clone())
					.child(self.div_editor(state, cx)),
			)
	}
}

/// Sub Divs
impl AgentsDialogView {
	fn div_editor(&self, state: &AgentsState, cx: &Context<Self>) -> impl IntoElement {
		let operation = state.operation();
		let status = match operation {
			Some(Operation::List) => Some("Loading agents..."),
			Some(Operation::Load) => Some("Loading template..."),
			_ if state.error().is_none() && state.agents().is_empty() => Some("No agents are visible in this workspace."),
			_ => None,
		};
		let retry = state.error().is_some() && !state.has_template();
		div()
			// -- Layout
			.flex_1()
			.min_h_0()
			.min_w_0()
			.flex()
			.flex_col()
			.gap_2()
			// -- Content
			.children(status)
			.children(state.error().map(str::to_owned))
			.children(retry.then(|| {
				Button::new("retry-agent-template")
					.label("Retry")
					.on_click(cx.listener(|this, _, win, cx| {
						this.state.update(cx, |state, cx| state.retry(win, cx));
					}))
			}))
			.children(state.has_template().then(|| {
				div()
					// -- Identity
					.id("agent-template-editor")
					// -- Layout
					.flex_1()
					.min_h_0()
					.min_w_0()
					.overflow_hidden()
					// -- Content
					.child(Textarea::new(state.input()).size_full())
			}))
			.children(state.pending_selection().map(|_| self.div_discard_confirmation(state, cx)))
			.children(state.has_template().then(|| self.div_editor_actions(state, cx)))
	}

	fn div_editor_actions(&self, state: &AgentsState, cx: &Context<Self>) -> impl IntoElement {
		let saving = state.operation() == Some(Operation::Save);
		div()
			.flex()
			.flex_none()
			.justify_end()
			.gap_2()
			.child(
				Button::new("cancel-agent-template")
					.label("Cancel")
					.disabled(!state.can_cancel(cx))
					.on_click(cx.listener(|this, _, win, cx| {
						this.state.update(cx, |state, cx| state.cancel(win, cx));
					})),
			)
			.child(
				Button::new("save-agent-template")
					.primary()
					.label(if saving { "Saving..." } else { "Save" })
					.disabled(!state.can_save(cx))
					.on_click(cx.listener(|this, _, win, cx| {
						this.state.update(cx, |state, cx| state.save(win, cx));
					})),
			)
	}

	fn div_discard_confirmation(&self, state: &AgentsState, cx: &Context<Self>) -> impl IntoElement {
		let busy = state.operation().is_some();
		div()
			// -- Layout
			.flex()
			.flex_col()
			.gap_1()
			// -- Content
			.child("Save or discard your edits before switching agents.")
			.child(
				div()
					// -- Layout
					.flex()
					.flex_wrap()
					.gap_2()
					// -- Content
					.child(
						Button::new("keep-agent-draft")
							.label("Keep editing")
							.disabled(busy)
							.on_click(cx.listener(|this, _, _, cx| this.state.update(cx, AgentsState::keep_editing))),
					)
					.child(
						Button::new("discard-agent-draft")
							.label("Discard and switch")
							.disabled(busy)
							.on_click(cx.listener(|this, _, win, cx| {
								this.state.update(cx, |state, cx| state.discard_and_select(win, cx));
							})),
					),
			)
	}
}

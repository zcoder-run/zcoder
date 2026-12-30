use gpui::{Context, IntoElement, ParentElement, Render, SharedString, Styled, Window, div};

pub(super) struct SpaceView {
	workspace_name: SharedString,
	connected: bool,
}

/// Constructor
impl SpaceView {
	pub(super) fn new(workspace_name: SharedString) -> Self {
		Self { workspace_name, connected: true }
	}
}

/// Connection status.
impl SpaceView {
	pub(super) fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
		self.connected = connected;
		cx.notify();
	}
}

/// Rendering
impl Render for SpaceView {
	fn render(&mut self, _win: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
		div()
			// -- Layout
			.flex_1()
			.flex()
			.flex_col()
			.items_center()
			.justify_center()
			.gap_2()
			.p_4()
			// -- Content
			.child(self.workspace_name.clone())
			.child(if self.connected { "Workspace connected." } else { "Workspace disconnected." })
	}
}

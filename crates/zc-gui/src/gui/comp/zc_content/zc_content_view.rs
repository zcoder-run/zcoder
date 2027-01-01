use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

/// Prepared text displayed literally, with scrolling owned by the caller.
#[derive(IntoElement)]
pub(in crate::gui) struct ZcContentView {
	text: SharedString,
}

/// Constructor.
impl ZcContentView {
	pub(in crate::gui) fn new(text: impl Into<SharedString>) -> Self {
		Self { text: text.into() }
	}
}

/// Rendering.
impl RenderOnce for ZcContentView {
	fn render(self, _win: &mut Window, _app: &mut App) -> impl IntoElement {
		div()
			// -- Layout
			.min_w_0()
			// -- Content
			.child(self.text)
	}
}

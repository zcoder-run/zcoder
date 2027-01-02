use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, Styled, Window, div};

#[derive(IntoElement)]
pub(in crate::gui) struct TabContentView {
	content: AnyElement,
}

/// Constructor.
impl TabContentView {
	pub(in crate::gui) fn new(content: impl IntoElement) -> Self {
		Self {
			content: content.into_any_element(),
		}
	}
}

/// Rendering.
impl RenderOnce for TabContentView {
	fn render(self, _win: &mut Window, _app: &mut App) -> impl IntoElement {
		div()
			// -- Layout
			.flex()
			.flex_col()
			.flex_1()
			.min_w_0()
			.min_h_0()
			// -- Content
			.child(self.content)
	}
}

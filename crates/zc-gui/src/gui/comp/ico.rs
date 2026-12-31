use gpui::{App, Hsla, IntoElement, RenderOnce, Styled, Svg, Window, rems};

#[derive(IntoElement)]
pub(in crate::gui) struct Ico {
	icon: Svg,
	color: Hsla,
}

/// Constructor.
impl Ico {
	pub(in crate::gui) const SIZE_REM: f32 = 0.9;

	pub(in crate::gui) fn new(icon: Svg, color: Hsla) -> Self {
		Self { icon, color }
	}
}

/// Rendering.
impl RenderOnce for Ico {
	fn render(self, _win: &mut Window, _app: &mut App) -> impl IntoElement {
		self.icon.size(rems(Self::SIZE_REM)).flex_none().text_color(self.color)
	}
}

use gpui::{
	App, ClickEvent, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled, Svg, Window, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme as _, Disableable, Sizable};

const GLYPH_SIZE_REM: f32 = 0.7;

#[derive(IntoElement)]
pub(in crate::gui) struct Bico {
	button: Button,
}

/// Constructors.
impl Bico {
	pub(in crate::gui) const SIZE_REM: f32 = 1.1;

	pub(in crate::gui) fn new(id: impl Into<ElementId>, glyph: impl Into<SharedString>) -> Self {
		Self {
			button: icon_button(id, false).child(glyph.into()),
		}
	}

	pub(in crate::gui) fn svg(id: impl Into<ElementId>, icon: Svg, selected: bool, app: &App) -> Self {
		let theme = app.theme();
		let foreground = if selected {
			theme.primary_foreground
		} else {
			theme.foreground
		};
		Self {
			button: icon_button(id, selected).child(icon.size(rems(GLYPH_SIZE_REM)).flex_none().text_color(foreground)),
		}
	}
}

/// Button behavior.
impl Bico {
	pub(in crate::gui) fn tooltip(mut self, tooltip: &'static str) -> Self {
		self.button = self.button.tooltip(tooltip);
		self
	}

	pub(in crate::gui) fn disabled(mut self, disabled: bool) -> Self {
		self.button = self.button.disabled(disabled);
		self
	}

	pub(in crate::gui) fn on_click(mut self, listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
		self.button = self.button.on_click(listener);
		self
	}
}

/// Rendering.
impl RenderOnce for Bico {
	fn render(self, _win: &mut Window, _app: &mut App) -> impl IntoElement {
		self.button
	}
}

// region:    --- Support

fn icon_button(id: impl Into<ElementId>, selected: bool) -> Button {
	let button = Button::new(id).xsmall();
	let button = if selected { button.primary() } else { button.ghost() };
	button
		.size(rems(Bico::SIZE_REM))
		.flex_none()
		.p_0()
		.text_size(rems(GLYPH_SIZE_REM))
}

// endregion: --- Support

use super::ico::Ico;
use gpui::{
	App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
	Styled, Svg, Window, div, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme as _, Disableable, Sizable};

#[derive(IntoElement)]
pub(in crate::gui) struct Bico {
	button: Button,
	disabled: bool,
}

/// Constructors.
impl Bico {
	pub(in crate::gui) const SIZE_REM: f32 = 1.1;

	pub(in crate::gui) fn new(id: impl Into<ElementId>, glyph: impl Into<SharedString>) -> Self {
		Self {
			button: icon_button(id, false).child(glyph.into()),
			disabled: false,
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
			button: icon_button(id, selected).child(Ico::new(icon, foreground)),
			disabled: false,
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
		self.disabled = disabled;
		self
	}

	pub(in crate::gui) fn on_click(mut self, listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
		self.button = self.button.on_click(listener);
		self
	}
}

/// Rendering.
impl RenderOnce for Bico {
	fn render(self, _win: &mut Window, app: &mut App) -> impl IntoElement {
		let highlight = app.theme().foreground.opacity(0.18);
		div()
			.group("bico")
			.relative()
			.flex_none()
			.size(rems(Self::SIZE_REM))
			.child(self.button)
			.children((!self.disabled).then(|| {
				div()
					.absolute()
					.inset_0()
					.rounded_md()
					.cursor_pointer()
					.group_hover("bico", |style| style.bg(highlight))
			}))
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
		.text_size(rems(Ico::SIZE_REM))
}

// endregion: --- Support

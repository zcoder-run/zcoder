use super::ico::Ico;
use crate::gui::assets::AppIcon;
use gpui::{
	App, ClickEvent, ClipboardItem, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
	SharedString, Styled, Svg, Window, div, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme as _, Disableable, Sizable};

#[derive(IntoElement)]
pub(in crate::gui) struct Bico {
	button: Button,
	selected: bool,
	disabled: bool,
}

/// Constructors.
impl Bico {
	pub(in crate::gui) const SIZE_REM: f32 = 1.1;

	pub(in crate::gui) fn new(id: impl Into<ElementId>, glyph: impl Into<SharedString>) -> Self {
		Self {
			button: icon_button(id).child(glyph.into()),
			selected: false,
			disabled: false,
		}
	}

	pub(in crate::gui) fn svg(id: impl Into<ElementId>, icon: Svg, selected: bool, app: &App) -> Self {
		Self {
			button: icon_button(id).child(Ico::new(icon, app.theme().foreground)),
			selected,
			disabled: false,
		}
	}

	pub(in crate::gui) fn copy(
		id: impl Into<ElementId>,
		text: impl Into<SharedString>,
		tooltip: &'static str,
		app: &App,
	) -> Self {
		let text = text.into();
		Self::svg(id, AppIcon::cb_copy(), false, app)
			.tooltip(tooltip)
			.on_click(move |_, _, app| app.write_to_clipboard(ClipboardItem::new_string(text.to_string())))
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
		let foreground = app.theme().foreground;
		let selection_opacity = if self.selected { 0.14 } else { 0.0 };
		div()
			.group("bico")
			.relative()
			.flex_none()
			.size(rems(Self::SIZE_REM))
			.rounded_md()
			.bg(foreground.opacity(selection_opacity))
			.child(self.button)
			.children((!self.disabled).then(|| {
				div()
					.absolute()
					.inset_0()
					.rounded_md()
					.cursor_pointer()
					.group_hover("bico", |style| style.bg(foreground.opacity(0.18)))
			}))
	}
}

// region:    --- Support

fn icon_button(id: impl Into<ElementId>) -> Button {
	Button::new(id)
		.xsmall()
		.ghost()
		.size(rems(Bico::SIZE_REM))
		.flex_none()
		.p_0()
		.text_size(rems(Ico::SIZE_REM))
}

// endregion: --- Support

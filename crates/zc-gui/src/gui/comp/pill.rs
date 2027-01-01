use super::ico::Ico;
use crate::gui::theme::ThemeColors;
use gpui::{
	App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
	Styled, Svg, Window, div, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme as _, Disableable, Sizable};

#[derive(IntoElement)]
pub(in crate::gui) struct Pill {
	button: Button,
	icon: Option<Svg>,
	label: Option<SharedString>,
	selected: bool,
	disabled: bool,
}

/// Constructor.
impl Pill {
	pub(in crate::gui) const HEIGHT_REM: f32 = 1.5;

	pub(in crate::gui) fn new(id: impl Into<ElementId>, selected: bool) -> Self {
		Self {
			button: Button::new(id)
				.xsmall()
				.ghost()
				.h(rems(Self::HEIGHT_REM))
				.flex_none()
				.rounded_full()
				.p_0(),
			icon: None,
			label: None,
			selected,
			disabled: false,
		}
	}
}

/// Content.
impl Pill {
	pub(in crate::gui) fn with_icon(mut self, icon: Svg) -> Self {
		self.icon = Some(icon);
		self
	}

	pub(in crate::gui) fn with_label(mut self, label: impl Into<SharedString>) -> Self {
		self.label = Some(label.into());
		self
	}
}

/// Button behavior.
impl Pill {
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
impl RenderOnce for Pill {
	fn render(self, _win: &mut Window, app: &mut App) -> impl IntoElement {
		let foreground = app.theme().foreground;
		let mut content = div()
			.h(rems(Self::HEIGHT_REM))
			.flex()
			.items_center()
			.justify_center()
			.gap_1()
			.px_2()
			.rounded_full()
			.text_size(rems(0.8));

		let color = if self.selected {
			let colors = &app.global::<ThemeColors>().base;
			// Paint the selected surface inside the ghost button so its hover fill stays behind it.
			content = content.bg(colors.bkg_icon_tab_selected);
			colors.ico_tab_selected
		} else {
			foreground
		};
		let content = content
			.text_color(color)
			.children(self.icon.map(|icon| Ico::new(icon, color)))
			.children(self.label);

		let mut face = div()
			.group("pill")
			.relative()
			.flex_none()
			.rounded_full()
			.child(self.button.child(content));
		if !self.disabled {
			face = face.cursor_pointer();
			if !self.selected {
				face = face.child(
					div()
						.absolute()
						.inset_0()
						.rounded_full()
						.group_hover("pill", |style| style.bg(foreground.opacity(0.18))),
				);
			}
		}
		face
	}
}

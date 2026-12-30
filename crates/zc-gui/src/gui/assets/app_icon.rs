use gpui::{Svg, svg};

pub(in crate::gui) struct AppIcon;

/// Asset paths.
impl AppIcon {
	pub(super) const CHEVRON_DOWN: &'static str = "icons/chevron-down.svg";
	pub(super) const THEME_DARK: &'static str = "icons/theme-dark.svg";
	pub(super) const THEME_LIGHT: &'static str = "icons/theme-light.svg";
}

/// Named SVG constructors.
impl AppIcon {
	pub(in crate::gui) fn chevron_down() -> Svg {
		svg().path(Self::CHEVRON_DOWN)
	}

	pub(in crate::gui) fn theme_dark() -> Svg {
		svg().path(Self::THEME_DARK)
	}

	pub(in crate::gui) fn theme_light() -> Svg {
		svg().path(Self::THEME_LIGHT)
	}
}

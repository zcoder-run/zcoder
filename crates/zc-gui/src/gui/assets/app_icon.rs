use gpui::{Svg, svg};

pub(in crate::gui) struct AppIcon;

/// Asset paths.
impl AppIcon {
	pub(super) const CB_COPY: &'static str = "ico_cb_copy.svg";
	pub(super) const CHEVRON_DOWN: &'static str = "ico_chevron_down.svg";
	pub(super) const GLOBAL: &'static str = "ico_global.svg";
	pub(super) const ROBOT: &'static str = "ico_robot.svg";
	pub(super) const RUN_PROMPT: &'static str = "ico_run_prompt.svg";
	pub(super) const RUN_RESPONSE: &'static str = "ico_run_response.svg";
	pub(super) const SPACE: &'static str = "ico_space.svg";
	pub(super) const SYSTEM: &'static str = "ico_system.svg";
	pub(super) const THEME_DARK: &'static str = "ico_theme_dark.svg";
	pub(super) const THEME_LIGHT: &'static str = "ico_theme_light.svg";
	pub(super) const USER: &'static str = "ico_user.svg";
}

/// Named SVG constructors.
impl AppIcon {
	pub(in crate::gui) fn cb_copy() -> Svg {
		svg().path(Self::CB_COPY)
	}

	pub(in crate::gui) fn chevron_down() -> Svg {
		svg().path(Self::CHEVRON_DOWN)
	}

	pub(in crate::gui) fn global() -> Svg {
		svg().path(Self::GLOBAL)
	}

	pub(in crate::gui) fn robot() -> Svg {
		svg().path(Self::ROBOT)
	}

	pub(in crate::gui) fn run_prompt() -> Svg {
		svg().path(Self::RUN_PROMPT)
	}

	pub(in crate::gui) fn run_response() -> Svg {
		svg().path(Self::RUN_RESPONSE)
	}

	pub(in crate::gui) fn space() -> Svg {
		svg().path(Self::SPACE)
	}

	pub(in crate::gui) fn system() -> Svg {
		svg().path(Self::SYSTEM)
	}

	pub(in crate::gui) fn theme_dark() -> Svg {
		svg().path(Self::THEME_DARK)
	}

	pub(in crate::gui) fn theme_light() -> Svg {
		svg().path(Self::THEME_LIGHT)
	}

	pub(in crate::gui) fn user() -> Svg {
		svg().path(Self::USER)
	}
}

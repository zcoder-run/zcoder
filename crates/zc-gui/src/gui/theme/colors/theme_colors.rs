use super::super::component_theme::apply_component_theme;
use super::ColorScheme;
use super::semantic_base::BaseColors;
use super::semantic_chat::ChatColors;
use super::semantic_side_bar::SideBarColors;
use gpui::{App, Global};

/// Semantic colors for the active application mode.
#[allow(dead_code)]
pub(in crate::gui) struct ThemeColors {
	pub base: BaseColors,
	pub chat: ChatColors,
	pub side_bar: SideBarColors,
}

/// Lifecycle
impl ThemeColors {
	pub(in crate::gui) fn set_scheme(app: &mut App, scheme: &ColorScheme) {
		let colors = Self::from_scheme(scheme);
		let window_background = colors.base.win_background;
		app.set_global(colors);
		apply_component_theme(app, scheme, window_background);
	}
}

/// Application-wide colors
impl Global for ThemeColors {}

// region:    --- Support

/// Constructor
impl ThemeColors {
	fn from_scheme(scheme: &ColorScheme) -> Self {
		let base = BaseColors::from_scheme(scheme);
		let chat = ChatColors::from_scheme(scheme);
		let side_bar = SideBarColors::from_scheme(scheme, &base);

		Self { base, chat, side_bar }
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::ThemeColors;
	use crate::gui::support::color::oklch;
	use crate::gui::theme::{ColorScheme, ThemeMode};
	use gpui::{Hsla, rgb};

	#[test]
	fn test_theme_colors_use_mode_specific_surfaces_and_accents() {
		let dark = ColorScheme::for_mode(ThemeMode::Dark);
		let light = ColorScheme::for_mode(ThemeMode::Light);

		let dark_colors = ThemeColors::from_scheme(&dark);
		let light_colors = ThemeColors::from_scheme(&light);

		assert_eq!(dark_colors.base.win_background, oklch(0., 0., 0.));
		assert_eq!(dark_colors.base.bkg_content, dark_colors.base.win_background);
		assert_eq!(dark_colors.chat.bkg, oklch(0.15, 0.012, 255.));
		assert_eq!(dark_colors.chat.bkg_send, dark.prime.s300());
		assert_eq!(dark_colors.chat.bar_prompt, dark.prime.s400());
		assert_eq!(light_colors.base.win_background, light.chrome.s050());
		assert_eq!(light_colors.chat.bkg, light.slate.s100());
		assert_eq!(light_colors.chat.bkg_send, light.prime.s500());
		assert_eq!(light_colors.chat.bar_prompt, light.prime.s600());
	}

	#[test]
	fn test_selected_icon_tab_is_black_on_white_in_both_modes() {
		for mode in [ThemeMode::Dark, ThemeMode::Light] {
			let colors = ThemeColors::from_scheme(&ColorScheme::for_mode(mode));

			assert_eq!(colors.base.bkg_icon_tab_selected, oklch(1., 0., 0.));
			assert_eq!(colors.base.ico_tab_selected, oklch(0., 0., 0.));
		}
	}

	#[test]
	fn test_tab_colors_use_reference_swatches_in_dark_mode() {
		let colors = ThemeColors::from_scheme(&ColorScheme::for_mode(ThemeMode::Dark)).base;

		assert_eq!(colors.bkg_tab_selected, Hsla::from(rgb(0xffffff)));
		assert_eq!(colors.txt_tab_selected, Hsla::from(rgb(0x111111)));
		assert_eq!(colors.txt_tab_inactive, Hsla::from(rgb(0xd4d4d4)));
		assert_eq!(colors.bkg_tab_hover, Hsla::from(rgb(0x181818)));
		assert_eq!(colors.bdr_tab_bar, Hsla::from(rgb(0x303030)));
	}

	#[test]
	fn test_tab_colors_use_palette_swatches_in_light_mode() {
		let scheme = ColorScheme::for_mode(ThemeMode::Light);
		let colors = ThemeColors::from_scheme(&scheme).base;

		assert_eq!(colors.bkg_tab_selected, Hsla::from(rgb(0xffffff)));
		assert_eq!(colors.txt_tab_selected, scheme.chrome.s950());
		assert_eq!(colors.txt_tab_inactive, scheme.slate.s800());
		assert_eq!(colors.bkg_tab_hover, scheme.slate.s200());
		assert_eq!(colors.bdr_tab_bar, scheme.slate.s300());
	}

	#[test]
	fn test_dark_sidebar_uses_a_darker_ramp_for_surface_and_row_states() {
		let scheme = ColorScheme::for_mode(ThemeMode::Dark);
		let sidebar = ThemeColors::from_scheme(&scheme).side_bar;

		assert_eq!(sidebar.bkg, oklch(0.17, 0.014, 255.));
		assert_eq!(sidebar.bkg_hover, oklch(0.21, 0.016, 255.));
		assert_eq!(sidebar.bkg_selected_row, oklch(0.25, 0.018, 255.));
		assert_eq!(sidebar.bkg_selected_hover, oklch(0.29, 0.020, 255.));
		assert_eq!(sidebar.txt_selected_row, scheme.chrome.s100());
	}

	#[test]
	fn test_light_sidebar_keeps_shared_interaction_colors() {
		let colors = ThemeColors::from_scheme(&ColorScheme::for_mode(ThemeMode::Light));

		assert_eq!(colors.side_bar.bkg_hover, colors.base.bkg_hover);
		assert_eq!(colors.side_bar.bkg_selected_hover, colors.base.bkg_hover);
		assert_eq!(colors.side_bar.bkg_selected_row, colors.base.bkg_selected);
		assert_eq!(colors.side_bar.txt_selected_row, colors.base.txt_selected);
	}
}

// endregion: --- Tests

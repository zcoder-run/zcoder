use super::super::component_theme::apply_component_theme;
use super::{ColorScheme, semantic_base::BaseColors, semantic_chat::ChatColors, semantic_side_bar::SideBarColors};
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
		app.set_global(Self::from_scheme(scheme));
		apply_component_theme(app, scheme);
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
	use crate::gui::theme::{ColorScheme, ThemeMode};

	#[test]
	fn test_theme_colors_use_mode_specific_surfaces_and_accents() {
		let dark = ColorScheme::for_mode(ThemeMode::Dark);
		let light = ColorScheme::for_mode(ThemeMode::Light);

		let dark_colors = ThemeColors::from_scheme(&dark);
		let light_colors = ThemeColors::from_scheme(&light);

		assert_eq!(dark_colors.base.win_background, dark.chrome.s900());
		assert_eq!(dark_colors.chat.bkg, dark.slate.s850());
		assert_eq!(dark_colors.chat.bkg_send, dark.prime.s300());
		assert_eq!(light_colors.base.win_background, light.chrome.s050());
		assert_eq!(light_colors.chat.bkg, light.slate.s100());
		assert_eq!(light_colors.chat.bkg_send, light.prime.s500());
	}

	#[test]
	fn test_sidebar_selection_matches_shared_colors_in_both_modes() {
		for mode in [ThemeMode::Dark, ThemeMode::Light] {
			let colors = ThemeColors::from_scheme(&ColorScheme::for_mode(mode));

			assert_eq!(colors.side_bar.bkg_selected_row, colors.base.bkg_selected);
			assert_eq!(colors.side_bar.txt_selected_row, colors.base.txt_selected);
		}
	}
}

// endregion: --- Tests

use super::{ColorScheme, ThemeMode};
use super::font::{MONO_FONT_FAMILY, NORMAL_FONT_FAMILY};
use gpui::{App, Hsla, Pixels};
use gpui_component::{Theme, ThemeMode as ComponentThemeMode};

/// Selects the component mode before applying zcoder's theme overrides.
pub(super) fn apply_component_theme(app: &mut App, scheme: &ColorScheme, window_background: Hsla) {
	let component_mode = match scheme.mode {
		ThemeMode::Dark => ComponentThemeMode::Dark,
		ThemeMode::Light => ComponentThemeMode::Light,
	};
	Theme::change(component_mode, None, app);

	let theme = Theme::global_mut(app);
	let chrome = &scheme.chrome;
	let prime = &scheme.prime;

	// -- Surfaces & text
	theme.background = window_background;
	theme.foreground = scheme.dl(chrome.s100(), chrome.s900());
	theme.muted_foreground = scheme.dl(chrome.s500(), chrome.s400());
	theme.font_family = NORMAL_FONT_FAMILY.into();
	theme.mono_font_family = MONO_FONT_FAMILY.into();

	// -- Input
	theme.input = scheme.dl(chrome.s700(), chrome.s200());
	theme.ring = prime.s500();
	theme.caret = prime.s400();
	theme.selection = prime.s500().opacity(0.35);

	theme.primary = prime.s600();
	theme.primary_foreground = prime.s050();
	theme.primary_hover = prime.s500();
	theme.primary_active = prime.s700();
}

pub(in crate::gui) fn apply_component_rem_size(app: &mut App, rem_size: Pixels) {
	Theme::global_mut(app).font_size = rem_size;
}

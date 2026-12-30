use super::ThemeMode;
use crate::gui::support::color::oklch;
use gpui::{App, Pixels};
use gpui_component::{Theme, ThemeMode as ComponentThemeMode};

/// Selects the component mode before applying zcoder's theme overrides.
pub(in crate::gui) fn apply_component_theme(app: &mut App, mode: ThemeMode) {
	let (component_mode, ring) = match mode {
		ThemeMode::Dark => (ComponentThemeMode::Dark, oklch(0.704, 0.145, 158.)),
		ThemeMode::Light => (ComponentThemeMode::Light, oklch(0.446, 0.090, 160.)),
	};
	Theme::change(component_mode, None, app);
	Theme::global_mut(app).ring = ring;
}

pub(in crate::gui) fn apply_component_rem_size(app: &mut App, rem_size: Pixels) {
	Theme::global_mut(app).font_size = rem_size;
}

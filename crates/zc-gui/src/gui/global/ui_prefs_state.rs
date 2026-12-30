use crate::gui::theme::{ColorScheme, ThemeColors, ThemeMode, apply_component_rem_size};
use gpui::{App, Global, Pixels, px};

const DEFAULT_REM_SIZE: Pixels = px(20.);
const MIN_REM_SIZE: Pixels = px(4.);
const REM_SIZE_STEP: Pixels = px(4.);

pub(in crate::gui) struct UiPrefsState {
	rem_size: Pixels,
	color_mode: ThemeMode,
}

/// Startup.
impl UiPrefsState {
	pub(in crate::gui) fn init(app: &mut App) {
		app.set_global(Self::default());
		Self::apply_color_mode(app);
	}
}

/// Color mode.
impl UiPrefsState {
	pub(in crate::gui) fn color_mode(app: &App) -> ThemeMode {
		app.global::<Self>().color_mode
	}

	pub(in crate::gui) fn toggle_color_mode(app: &mut App) {
		let mode = match Self::color_mode(app) {
			ThemeMode::Dark => ThemeMode::Light,
			ThemeMode::Light => ThemeMode::Dark,
		};
		app.global_mut::<Self>().color_mode = mode;
		Self::apply_color_mode(app);
	}
}

/// Zoom.
impl UiPrefsState {
	pub(in crate::gui) fn zoom_in(app: &mut App) {
		app.global_mut::<Self>().adjust_zoom(REM_SIZE_STEP);
		Self::apply_rem_size(app);
	}

	pub(in crate::gui) fn zoom_out(app: &mut App) {
		app.global_mut::<Self>().adjust_zoom(px(0.) - REM_SIZE_STEP);
		Self::apply_rem_size(app);
	}

	pub(in crate::gui) fn reset_zoom(app: &mut App) {
		app.global_mut::<Self>().rem_size = DEFAULT_REM_SIZE;
		Self::apply_rem_size(app);
	}
}

/// Default user preferences.
impl Default for UiPrefsState {
	fn default() -> Self {
		Self {
			rem_size: DEFAULT_REM_SIZE,
			color_mode: ThemeMode::Dark,
		}
	}
}

/// Application-wide preferences.
impl Global for UiPrefsState {}

// region:    --- Support

/// State bounds and component synchronization.
impl UiPrefsState {
	fn adjust_zoom(&mut self, delta: Pixels) {
		self.rem_size = (self.rem_size + delta).max(MIN_REM_SIZE);
	}

	fn apply_color_mode(app: &mut App) {
		let scheme = ColorScheme::for_mode(Self::color_mode(app));
		ThemeColors::set_scheme(app, &scheme);
		Self::apply_rem_size(app);
	}

	fn apply_rem_size(app: &mut App) {
		let rem_size = app.global::<Self>().rem_size;
		apply_component_rem_size(app, rem_size);
		app.refresh_windows();
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[test]
	fn test_gui_global_ui_prefs_state_adjust_zoom_step_and_minimum() -> Result<()> {
		// -- Setup & Fixtures
		let mut prefs = UiPrefsState::default();

		// -- Exec
		prefs.adjust_zoom(REM_SIZE_STEP);
		let increased = prefs.rem_size;
		for _ in 0..8 {
			prefs.adjust_zoom(px(0.) - REM_SIZE_STEP);
		}

		// -- Check
		assert_eq!(increased, DEFAULT_REM_SIZE + REM_SIZE_STEP);
		assert_eq!(prefs.rem_size, MIN_REM_SIZE);
		Ok(())
	}
}

// endregion: --- Tests

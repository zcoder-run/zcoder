use super::scale::Scale;
use super::scale_colors;
use crate::gui::theme::ThemeMode;
use gpui::Hsla;
use std::sync::LazyLock;

pub(in crate::gui) struct ColorScheme {
	pub mode: ThemeMode,
	pub chrome: Scale,
	pub prime: Scale,
	pub slate: Scale,
}

/// Constructor
impl ColorScheme {
	pub(in crate::gui) fn for_mode(mode: ThemeMode) -> Self {
		static SHARED_SCALES: LazyLock<(Scale, Scale)> =
			LazyLock::new(|| (scale_colors::chrome(), scale_colors::prime()));
		static DARK_SLATE: LazyLock<Scale> = LazyLock::new(|| scale_colors::slate(ThemeMode::Dark));
		static LIGHT_SLATE: LazyLock<Scale> = LazyLock::new(|| scale_colors::slate(ThemeMode::Light));

		let (chrome, prime) = *SHARED_SCALES;
		let slate = match mode {
			ThemeMode::Dark => *DARK_SLATE,
			ThemeMode::Light => *LIGHT_SLATE,
		};

		Self {
			mode,
			chrome,
			prime,
			slate,
		}
	}
}

/// Mode-aware swatch selection
impl ColorScheme {
	pub(in crate::gui) fn dl(&self, dark: Hsla, light: Hsla) -> Hsla {
		match self.mode {
			ThemeMode::Dark => dark,
			ThemeMode::Light => light,
		}
	}
}

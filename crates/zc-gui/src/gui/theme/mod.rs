//! Color modes and component theme configuration.

// region:    --- Modules

mod colors;
mod component_theme;
mod font;
mod theme_mode;

pub(super) use colors::{ColorScheme, ThemeColors};
pub(super) use component_theme::apply_component_rem_size;
pub(super) use font::MONO_FONT_FAMILY;
pub(super) use theme_mode::ThemeMode;

// endregion: --- Modules

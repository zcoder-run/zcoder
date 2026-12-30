//! App-wide GUI shortcuts.

// region:    --- Modules

mod color_mode;
mod keys;
mod zoom;

pub(super) use color_mode::bind_color_mode_shortcut;
pub(super) use keys::bind_keys;
pub(super) use zoom::bind_zoom_shortcuts;

// endregion: --- Modules

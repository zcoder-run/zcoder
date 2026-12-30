use crate::gui::global::UiPrefsState;
use gpui::{App, KeyBinding, actions};

actions!(color_mode, [ToggleColorMode]);

pub(in crate::gui) fn bind_color_mode_shortcut(app: &mut App) {
	app.bind_keys([KeyBinding::new("cmd-shift-l", ToggleColorMode, None)]);
	app.on_action(|_: &ToggleColorMode, app| UiPrefsState::toggle_color_mode(app));
}

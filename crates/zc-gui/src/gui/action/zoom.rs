use crate::gui::global::UiPrefsState;
use gpui::{App, KeyBinding, actions};

actions!(zoom, [ZoomIn, ZoomOut, ZoomReset]);

pub(in crate::gui) fn bind_zoom_shortcuts(app: &mut App) {
	app.bind_keys([
		KeyBinding::new("cmd-+", ZoomIn, None),
		KeyBinding::new("cmd-=", ZoomIn, None),
		KeyBinding::new("cmd-shift-=", ZoomIn, None),
		KeyBinding::new("cmd--", ZoomOut, None),
		KeyBinding::new("cmd-0", ZoomReset, None),
	]);

	app.on_action(|_: &ZoomIn, app| UiPrefsState::zoom_in(app));
	app.on_action(|_: &ZoomOut, app| UiPrefsState::zoom_out(app));
	app.on_action(|_: &ZoomReset, app| UiPrefsState::reset_zoom(app));
}

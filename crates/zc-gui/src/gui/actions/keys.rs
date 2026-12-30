use crate::gui::comp::bind_text_popup_keys;
use gpui::{App, KeyBinding, actions};

actions!(lifecycle, [Quit]);

pub(in crate::gui) fn bind_keys(app: &mut App) {
	bind_text_popup_keys(app);
	app.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
	app.on_action(|_: &Quit, app| app.quit());
}

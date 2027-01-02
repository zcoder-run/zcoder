use super::tab_item_view::TabItemView;
use crate::gui::theme::ThemeColors;
use gpui::{
	App, FocusHandle, InteractiveElement, IntoElement, KeyBinding, ParentElement, Rems, RenderOnce, Styled, Window,
	actions, div, rems,
};
use std::rc::Rc;

const KEY_CONTEXT: &str = "TabBar";

actions!(tab_bar, [NextTab, PreviousTab, ActivateTab]);

#[derive(IntoElement)]
pub(in crate::gui) struct TabBarView {
	items: Vec<TabItemView>,
	right_inset: Rems,
}

/// Register the tab bar's scoped bindings once at app startup.
pub(in crate::gui) fn bind_tab_bar_keys(app: &mut App) {
	app.bind_keys([
		KeyBinding::new("right", NextTab, Some(KEY_CONTEXT)),
		KeyBinding::new("left", PreviousTab, Some(KEY_CONTEXT)),
		KeyBinding::new("enter", ActivateTab, Some(KEY_CONTEXT)),
		KeyBinding::new("space", ActivateTab, Some(KEY_CONTEXT)),
	]);
}

/// Constructor.
impl TabBarView {
	pub(in crate::gui) fn new(items: impl IntoIterator<Item = TabItemView>) -> Self {
		Self {
			items: items.into_iter().collect(),
			right_inset: rems(0.),
		}
	}
}

/// Layout options.
impl TabBarView {
	pub(in crate::gui) fn with_right_inset(mut self, inset: Rems) -> Self {
		self.right_inset = inset;
		self
	}
}

/// Rendering.
impl RenderOnce for TabBarView {
	fn render(self, _win: &mut Window, app: &mut App) -> impl IntoElement {
		let divider = app.global::<ThemeColors>().base.bdr_tab_bar;
		let handles: Rc<[FocusHandle]> = self.items.iter().map(|item| item.focus_handle().clone()).collect();
		let next_handles = handles.clone();

		div()
			// -- Layout
			.w_full()
			.flex()
			.flex_none()
			.flex_wrap()
			.items_center()
			.gap_1()
			.pr(self.right_inset)
			.border_b_1()
			.border_color(divider)
			// -- Content
			.children(self.items)
			// -- Behavior
			.key_context(KEY_CONTEXT)
			.on_action(move |_: &NextTab, win, app| move_focus(&next_handles, true, win, app))
			.on_action(move |_: &PreviousTab, win, app| move_focus(&handles, false, win, app))
	}
}

// region:    --- Support

fn move_focus(handles: &[FocusHandle], forward: bool, win: &mut Window, app: &mut App) {
	let Some(index) = handles.iter().position(|handle| handle.is_focused(win)) else {
		return;
	};

	let next = if forward {
		(index + 1) % handles.len()
	} else {
		index.checked_sub(1).unwrap_or(handles.len() - 1)
	};
	app.stop_propagation();
	win.focus(&handles[next], app);
}

// endregion: --- Support

use super::Bico;
use gpui::{
	AnyView, App, Context, FocusHandle, InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Styled,
	WeakFocusHandle, Window, actions, deferred, div, px, relative, rems,
};
use gpui_component::ActiveTheme as _;

const KEY_CONTEXT: &str = "TextPopup";
const EDITOR_KEY_CONTEXT: &str = "EditorPopup";
const INTERACTIVE_KEY_CONTEXT: &str = "InteractiveTextPopup";
const OVERLAY_PRIORITY: usize = 2;

actions!(text_popup, [Dismiss, KeepFocus]);
actions!(interactive_text_popup, [NextControl, PreviousControl, ActivateControl]);

pub(in crate::gui) struct TextPopup {
	focus: FocusHandle,
	previous_focus: Option<WeakFocusHandle>,
	content: Option<AnyView>,
	editor: bool,
	on_close: Option<OnClose>,
}

type OnClose = Box<dyn FnOnce(&mut App)>;

pub(in crate::gui) fn bind_text_popup_keys(app: &mut App) {
	app.bind_keys([
		KeyBinding::new("escape", Dismiss, Some(KEY_CONTEXT)),
		KeyBinding::new("enter", Dismiss, Some(KEY_CONTEXT)),
		KeyBinding::new("space", Dismiss, Some(KEY_CONTEXT)),
		KeyBinding::new("tab", KeepFocus, Some(KEY_CONTEXT)),
		KeyBinding::new("shift-tab", KeepFocus, Some(KEY_CONTEXT)),
		KeyBinding::new("escape", Dismiss, Some(EDITOR_KEY_CONTEXT)),
		KeyBinding::new("escape", Dismiss, Some(INTERACTIVE_KEY_CONTEXT)),
		KeyBinding::new("tab", NextControl, Some(INTERACTIVE_KEY_CONTEXT)),
		KeyBinding::new("right", NextControl, Some(INTERACTIVE_KEY_CONTEXT)),
		KeyBinding::new("shift-tab", PreviousControl, Some(INTERACTIVE_KEY_CONTEXT)),
		KeyBinding::new("left", PreviousControl, Some(INTERACTIVE_KEY_CONTEXT)),
		KeyBinding::new("enter", ActivateControl, Some(INTERACTIVE_KEY_CONTEXT)),
		KeyBinding::new("space", ActivateControl, Some(INTERACTIVE_KEY_CONTEXT)),
	]);
}

/// Constructor.
impl TextPopup {
	pub(in crate::gui) fn new(cx: &mut Context<Self>) -> Self {
		Self {
			focus: cx.focus_handle(),
			previous_focus: None,
			content: None,
			editor: false,
			on_close: None,
		}
	}
}

/// Modal lifecycle.
impl TextPopup {
	#[expect(dead_code, reason = "Retains the read-only popup mode for noninteractive content")]
	pub(in crate::gui) fn open(&mut self, content: AnyView, win: &mut Window, cx: &mut Context<Self>) {
		self.open_content(content, false, win, cx);
	}

	pub(in crate::gui) fn open_editor(&mut self, content: AnyView, win: &mut Window, cx: &mut Context<Self>) {
		self.open_content(content, true, win, cx);
	}

	pub(in crate::gui) fn open_interactive(
		&mut self,
		content: AnyView,
		focus: &FocusHandle,
		on_close: impl FnOnce(&mut App) + 'static,
		win: &mut Window,
		cx: &mut Context<Self>,
	) {
		self.open_content(content, false, win, cx);
		self.on_close = Some(Box::new(on_close));
		win.focus(focus, cx);
	}

	fn open_content(&mut self, content: AnyView, editor: bool, win: &mut Window, cx: &mut Context<Self>) {
		if !self.is_open() {
			self.previous_focus = win.focused(cx).map(|focus| focus.downgrade());
		}
		if let Some(on_close) = self.on_close.take() {
			on_close(cx);
		}
		self.content = Some(content);
		self.editor = editor;
		win.focus(&self.focus, cx);
		cx.notify();
	}

	pub(in crate::gui) fn close(&mut self, win: &mut Window, cx: &mut Context<Self>) {
		if self.content.take().is_none() {
			return;
		}
		self.editor = false;
		if let Some(on_close) = self.on_close.take() {
			on_close(cx);
		}
		let previous_focus = self.previous_focus.take().and_then(|focus| focus.upgrade());
		if let Some(focus) = previous_focus {
			win.focus(&focus, cx);
		} else {
			win.blur(cx);
		}
		cx.notify();
	}

	pub(in crate::gui) fn is_open(&self) -> bool {
		self.content.is_some()
	}

	pub(in crate::gui) fn is_editor(&self) -> bool {
		self.editor
	}
}

/// Rendering.
impl Render for TextPopup {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let theme = cx.theme();
		let backdrop = theme.background.opacity(0.7);
		let proportional_panel = self.editor || self.on_close.is_some();
		let key_context = if self.editor {
			EDITOR_KEY_CONTEXT
		} else if self.on_close.is_some() {
			INTERACTIVE_KEY_CONTEXT
		} else {
			KEY_CONTEXT
		};
		div()
			// -- Layout
			.absolute()
			.inset_0()
			// -- Content
			.children(self.content.as_ref().map(|content| {
				deferred(
					div()
						// -- Layout
						.size_full()
						.flex()
						.items_center()
						.justify_center()
						.p(if proportional_panel { rems(0.) } else { rems(1.) })
						// -- Style
						.bg(backdrop)
						// -- Content
						.child(self.div_panel(content.clone(), proportional_panel, cx))
						// -- Behavior
						.occlude()
						.key_context(key_context)
						.on_action(cx.listener(|this, _: &Dismiss, win, cx| {
							cx.stop_propagation();
							this.close(win, cx);
						}))
						.on_action(cx.listener(|this, _: &KeepFocus, win, cx| {
							cx.stop_propagation();
							win.focus(&this.focus, cx);
						}))
						.on_scroll(|_, _, app| app.stop_propagation()),
				)
				.with_priority(OVERLAY_PRIORITY)
			}))
	}
}

/// Sub Divs
impl TextPopup {
	fn div_panel(&self, content: AnyView, proportional_panel: bool, cx: &Context<Self>) -> impl IntoElement {
		let theme = cx.theme();
		let panel = div()
			// -- Layout
			.relative()
			.min_w_0();
		let panel = if proportional_panel {
			panel.w(relative(0.8)).h(relative(0.8))
		} else {
			panel.w_full().max_w(px(760.)).h_full().max_h(px(640.))
		};
		panel
			.min_h_0()
			.flex()
			.flex_col()
			.gap_2()
			.p_3()
			// -- Style
			.bg(theme.popover)
			.text_color(theme.popover_foreground)
			.border_1()
			.border_color(theme.border)
			.rounded_lg()
			.shadow_lg()
			// -- Content
			.child(content)
			.child(
				div()
					// -- Layout
					.absolute()
					.top_3()
					.right_3()
					.h(rems(Bico::SIZE_REM))
					.flex()
					.items_center()
					// -- Content
					.child(
						Bico::new("close-text-popup", "x")
							.tooltip("Close text popup (Esc)")
							.on_click(cx.listener(|this, _, win, cx| this.close(win, cx))),
					),
			)
			.child(
				div()
					// -- Identity
					.id("text-popup-body")
					// -- Behavior
					.track_focus(&self.focus),
			)
	}
}

use super::tab_bar_view::ActivateTab;
use crate::gui::comp::Ico;
use crate::gui::theme::ThemeColors;
use gpui::{
	App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
	Styled, Svg, Window, div, px, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme as _, Sizable};
use std::rc::Rc;

#[derive(IntoElement)]
pub(in crate::gui) struct TabItemView {
	id: ElementId,
	focus: FocusHandle,
	selected: bool,
	unavailable: bool,
	icon: Option<Svg>,
	label: Option<SharedString>,
	tooltip: Option<&'static str>,
	on_activate: Rc<OnActivate>,
}

type OnActivate = dyn Fn(&mut Window, &mut App);

/// Constructor.
impl TabItemView {
	pub(in crate::gui) fn new(
		id: impl Into<ElementId>,
		focus: FocusHandle,
		selected: bool,
		on_activate: impl Fn(&mut Window, &mut App) + 'static,
	) -> Self {
		Self {
			id: id.into(),
			focus,
			selected,
			unavailable: false,
			icon: None,
			label: None,
			tooltip: None,
			on_activate: Rc::new(on_activate),
		}
	}
}

/// Presentation.
impl TabItemView {
	pub(in crate::gui) fn with_icon(mut self, icon: Svg) -> Self {
		self.icon = Some(icon);
		self
	}

	pub(in crate::gui) fn with_label(mut self, label: impl Into<SharedString>) -> Self {
		self.label = Some(label.into());
		self
	}

	pub(in crate::gui) fn with_tooltip(mut self, tooltip: &'static str) -> Self {
		self.tooltip = Some(tooltip);
		self
	}

	pub(in crate::gui) fn with_unavailable(mut self, unavailable: bool) -> Self {
		self.unavailable = unavailable;
		self
	}
}

/// Focus.
impl TabItemView {
	pub(super) fn focus_handle(&self) -> &FocusHandle {
		&self.focus
	}
}

/// Rendering.
impl RenderOnce for TabItemView {
	fn render(self, win: &mut Window, app: &mut App) -> impl IntoElement {
		const HEIGHT_REM: f32 = 1.5;
		const TOP_RADIUS_PX: f32 = 6.;

		let colors = &app.global::<ThemeColors>().base;
		let ring = app.theme().ring;
		let focused = self.focus.is_focused(win);
		let color = match (self.selected, self.unavailable) {
			(true, true) => colors.txt_tab_selected.opacity(0.6),
			(true, false) => colors.txt_tab_selected,
			(false, true) => colors.txt_muted,
			(false, false) => colors.txt_tab_inactive,
		};
		let hover = colors.bkg_tab_hover;
		let mut content = div()
			.id("tab-content")
			// -- Layout
			.h(rems(HEIGHT_REM))
			.flex()
			.items_center()
			.justify_center()
			.gap_1()
			.px_2()
			// -- Style
			.rounded_tl(px(TOP_RADIUS_PX))
			.rounded_tr(px(TOP_RADIUS_PX))
			.text_size(rems(0.8))
			.text_color(color)
			// -- Content
			.children(self.icon.map(|icon| Ico::new(icon, color)))
			.children(self.label);
		if self.selected {
			content = content.bg(colors.bkg_tab_selected);
		} else {
			content = content.hover(move |style| style.bg(hover));
		}

		let click_focus = self.focus.clone();
		let click_activate = self.on_activate.clone();
		let mut button = Button::new("tab-face")
			.xsmall()
			.ghost()
			.h(rems(HEIGHT_REM))
			.flex_none()
			.rounded_none()
			.rounded_tl(px(TOP_RADIUS_PX))
			.rounded_tr(px(TOP_RADIUS_PX))
			.p_0()
			.child(content)
			.on_click(move |_, win, app| {
				win.focus(&click_focus, app);
				click_activate(win, app);
			});
		if let Some(tooltip) = self.tooltip {
			button = button.tooltip(tooltip);
		}

		let on_activate = self.on_activate;
		div()
			// -- Identity
			.id(self.id)
			// -- Layout
			.relative()
			.flex_none()
			// -- Style
			.cursor_pointer()
			// -- Content
			.child(button)
			.children(focused.then(|| {
				div()
					.absolute()
					.top_0()
					.right_0()
					.bottom_0()
					.left_0()
					.rounded_tl(px(TOP_RADIUS_PX))
					.rounded_tr(px(TOP_RADIUS_PX))
					.border_1()
					.border_color(ring)
			}))
			// -- Behavior
			.track_focus(&self.focus)
			.on_action(move |_: &ActivateTab, win, app| {
				app.stop_propagation();
				on_activate(win, app);
			})
	}
}

use super::super::app::TITLEBAR_H;
use super::space_catalog_state::{SpaceCatalogState, SpaceCatalogStatus};
use crate::gui::assets::AppIcon;
use crate::gui::global::UiPrefsState;
use crate::gui::theme::ThemeMode;
use gpui::{
	Context, Entity, EventEmitter, InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
	StatefulInteractiveElement, Styled, Transformation, Window, div, percentage, px,
};
use gpui_component::ActiveTheme as _;
use zc_core::model::Id;
use zc_router::WorkspaceCatalogEntry;

pub(super) struct TitleView {
	space_name: SharedString,
	menu_open: bool,

	// -- States
	catalog: Entity<SpaceCatalogState>,
}

pub(super) struct SpaceSelected {
	pub(super) id: Id,
	pub(super) dir: String,
}

/// Constructor
impl TitleView {
	pub(super) fn new(space_name: SharedString, catalog: Entity<SpaceCatalogState>) -> Self {
		Self {
			space_name,
			menu_open: false,
			catalog,
		}
	}
}

/// Workspace label.
impl TitleView {
	pub(super) fn set_space_name(&mut self, name: SharedString, cx: &mut Context<Self>) {
		self.space_name = name;
		cx.notify();
	}
}

/// Workspace selection intent.
impl EventEmitter<SpaceSelected> for TitleView {}

/// Rendering
impl Render for TitleView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		div()
			// -- Layout
			.flex_none()
			.flex()
			.flex_col()
			.items_center()
			// -- Content
			.child(self.div_titlebar(cx))
			.children(self.menu_open.then(|| self.div_space_menu(cx)))
			// -- Behavior
			.on_mouse_down_out(cx.listener(|this, _, _, cx| {
				if this.menu_open {
					this.menu_open = false;
					cx.notify();
				}
			}))
	}
}

/// Sub Divs
impl TitleView {
	fn div_titlebar(&self, cx: &Context<Self>) -> impl IntoElement {
		let chevron = AppIcon::chevron_down()
			.size(px(12.))
			.flex_none()
			.text_color(cx.theme().foreground);
		let chevron = if self.menu_open {
			chevron.with_transformation(Transformation::rotate(percentage(0.5)))
		} else {
			chevron
		};

		div()
			// -- Layout
			.relative()
			.h(px(TITLEBAR_H))
			.w_full()
			.flex_none()
			.flex()
			.items_center()
			.justify_center()
			.px(px(76.))
			// -- Content
			.child(
				div()
					// -- Identity
					.id("space-switcher")
					// -- Layout
					.min_w_0()
					.flex()
					.items_center()
					.gap_2()
					.px_2()
					// -- Style
					.cursor_pointer()
					.rounded_md()
					// -- Content
					.child(
						div()
							// -- Layout
							.min_w_0()
							// -- Style
							.truncate()
							// -- Content
							.child(self.space_name.clone()),
					)
					.child(chevron)
					// -- Behavior
					.hover(|style| style.bg(cx.theme().border))
					.on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
					.on_click(cx.listener(|this, _, _, cx| {
						this.menu_open = !this.menu_open;
						cx.notify();
					})),
			)
			.child(self.div_theme_toggle(cx))
			// -- Behavior
			.on_mouse_down(MouseButton::Left, |_event, win, _app| win.start_window_move())
	}

	fn div_theme_toggle(&self, cx: &Context<Self>) -> impl IntoElement {
		let theme = cx.theme();
		let icon = match UiPrefsState::color_mode(cx) {
			ThemeMode::Dark => AppIcon::theme_dark(),
			ThemeMode::Light => AppIcon::theme_light(),
		};
		let hover_background = theme.border;

		div()
			// -- Identity
			.id("theme-toggle")
			// -- Layout
			.absolute()
			.top(px((TITLEBAR_H - 22.) / 2.))
			.right(px(8.))
			.size(px(22.))
			.flex()
			.items_center()
			.justify_center()
			// -- Style
			.bg(theme.background)
			.rounded_full()
			.cursor_pointer()
			// -- Content
			.child(icon.size(px(14.)).text_color(theme.foreground))
			// -- Behavior
			.hover(move |style| style.bg(hover_background))
			.on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
			.on_click(|_, _, app| UiPrefsState::toggle_color_mode(app))
	}

	fn div_space_menu(&self, cx: &Context<Self>) -> impl IntoElement {
		let catalog = self.catalog.read(cx);
		let status = match catalog.status() {
			SpaceCatalogStatus::Loading => Some("Loading spaces…".into()),
			SpaceCatalogStatus::Ready if catalog.entries().is_empty() => Some("No known spaces.".into()),
			SpaceCatalogStatus::Failed(err) => Some(format!("Could not load spaces: {err}")),
			SpaceCatalogStatus::Disconnected => Some("Space catalog disconnected.".into()),
			SpaceCatalogStatus::Ready => None,
		};

		div()
			// -- Identity
			.id("space-menu")
			// -- Layout
			.w_full()
			.max_w(px(360.))
			.max_h(px(220.))
			.overflow_y_scroll()
			.p_1()
			// -- Style
			.bg(cx.theme().background)
			.border_1()
			.border_color(cx.theme().border)
			.rounded_md()
			// -- Content
			.children(status)
			.children(catalog.entries().iter().map(|entry| self.div_space_row(entry, cx)))
	}

	fn div_space_row(&self, entry: &WorkspaceCatalogEntry, cx: &Context<Self>) -> impl IntoElement {
		let id = entry.space.id;
		let dir = entry.space.dir.clone();
		let label = entry.space.label.clone().unwrap_or_else(|| dir.clone());
		let hover_color = cx.theme().border;

		div()
			// -- Identity
			.id(SharedString::from(dir.clone()))
			// -- Layout
			.flex()
			.items_center()
			.justify_between()
			.gap_2()
			.px_2()
			.py_1()
			// -- Style
			.cursor_pointer()
			.rounded_md()
			// -- Content
			.child(
				div()
					// -- Layout
					.min_w_0()
					// -- Style
					.truncate()
					// -- Content
					.child(if label == dir { label } else { format!("{label} ({dir})") }),
			)
			.children(entry.is_open.then(|| {
				div()
					// -- Layout
					.flex_none()
					.px_1()
					// -- Style
					.border_1()
					.border_color(hover_color)
					.rounded_md()
					// -- Content
					.child("Open")
			}))
			// -- Behavior
			.hover(move |style| style.bg(hover_color))
			.on_click(cx.listener(move |this, _, _, cx| {
				this.menu_open = false;
				cx.emit(SpaceSelected { id, dir: dir.clone() });
				cx.notify();
			}))
	}
}

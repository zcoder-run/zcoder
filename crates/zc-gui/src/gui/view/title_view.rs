use super::super::app::TITLEBAR_H;
use super::super::workspace_catalog_state::{WorkspaceCatalogState, WorkspaceCatalogStatus};
use gpui::{
	Context, Entity, EventEmitter, InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
	StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::ActiveTheme as _;
use zc_core::model::Id;
use zc_router::WorkspaceCatalogEntry;

pub(super) struct TitleView {
	workspace_name: SharedString,
	menu_open: bool,

	// -- States
	catalog: Entity<WorkspaceCatalogState>,
}

pub(super) struct WorkspaceSelected {
	pub(super) id: Id,
	pub(super) dir: String,
}

/// Constructor
impl TitleView {
	pub(super) fn new(workspace_name: SharedString, catalog: Entity<WorkspaceCatalogState>) -> Self {
		Self {
			workspace_name,
			menu_open: false,
			catalog,
		}
	}
}

/// Workspace label.
impl TitleView {
	pub(super) fn set_workspace_name(&mut self, name: SharedString, cx: &mut Context<Self>) {
		self.workspace_name = name;
		cx.notify();
	}
}

/// Workspace selection intent.
impl EventEmitter<WorkspaceSelected> for TitleView {}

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
			.children(self.menu_open.then(|| self.div_workspace_menu(cx)))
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
		div()
			// -- Layout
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
					.id("workspace-switcher")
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
							.child(self.workspace_name.clone()),
					)
					.child(if self.menu_open { "▴" } else { "▾" })
					// -- Behavior
					.hover(|style| style.bg(cx.theme().border))
					.on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
					.on_click(cx.listener(|this, _, _, cx| {
						this.menu_open = !this.menu_open;
						cx.notify();
					})),
			)
			// -- Behavior
			.on_mouse_down(MouseButton::Left, |_event, win, _app| win.start_window_move())
	}

	fn div_workspace_menu(&self, cx: &Context<Self>) -> impl IntoElement {
		let catalog = self.catalog.read(cx);
		let status = match catalog.status() {
			WorkspaceCatalogStatus::Loading => Some("Loading workspaces…".into()),
			WorkspaceCatalogStatus::Ready if catalog.entries().is_empty() => Some("No known workspaces.".into()),
			WorkspaceCatalogStatus::Failed(err) => Some(format!("Could not load workspaces: {err}")),
			WorkspaceCatalogStatus::Disconnected => Some("Workspace catalog disconnected.".into()),
			WorkspaceCatalogStatus::Ready => None,
		};

		div()
			// -- Identity
			.id("workspace-menu")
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
			.children(catalog.entries().iter().map(|entry| self.div_workspace_row(entry, cx)))
	}

	fn div_workspace_row(&self, entry: &WorkspaceCatalogEntry, cx: &Context<Self>) -> impl IntoElement {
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
				cx.emit(WorkspaceSelected { id, dir: dir.clone() });
				cx.notify();
			}))
	}
}

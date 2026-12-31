use super::super::app::TITLEBAR_H;
use super::space::{SpaceCatalogState, SpaceCatalogStatus};
use crate::gui::assets::AppIcon;
use crate::gui::comp::{Bico, popup};
use crate::gui::global::UiPrefsState;
use crate::gui::theme::{ThemeColors, ThemeMode};
use gpui::{
	App, Context, Entity, EventEmitter, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Render,
	SharedString, StatefulInteractiveElement, Styled, Transformation, Window, div, percentage, px,
};
use gpui_component::ActiveTheme as _;
use std::path::{Component, Path};
use zc_core::model::Id;
use zc_router::WorkspaceCatalogEntry;

const SPACE_MENU_WIDTH: Pixels = px(360.);
const SPACE_PATH_MAX_FOLDERS: usize = 4;

pub(in crate::gui) struct TitleView {
	space_name: SharedString,
	menu_open: bool,

	// -- States
	catalog: Entity<SpaceCatalogState>,
}

pub(in crate::gui) struct SpaceSelected {
	pub id: Id,
	pub dir: String,
}

pub(in crate::gui) struct AgentsRequested;

pub(in crate::gui) fn short_space_name(name: &str) -> &str {
	Path::new(name).file_name().and_then(|part| part.to_str()).unwrap_or(name)
}

pub(in crate::gui) fn workspace_header_height(app: &App) -> Pixels {
	px(TITLEBAR_H).max(app.theme().font_size * (Bico::SIZE_REM + 0.4))
}

/// Constructor
impl TitleView {
	pub(in crate::gui) fn new(space_name: SharedString, catalog: Entity<SpaceCatalogState>) -> Self {
		Self {
			space_name,
			menu_open: false,
			catalog,
		}
	}
}

/// Workspace label.
impl TitleView {
	pub(in crate::gui) fn set_space_name(&mut self, name: SharedString, cx: &mut Context<Self>) {
		self.space_name = name;
		cx.notify();
	}
}

/// Workspace selection intent.
impl EventEmitter<SpaceSelected> for TitleView {}

/// Agents dialog intent.
impl EventEmitter<AgentsRequested> for TitleView {}

/// Rendering
impl Render for TitleView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		div()
			// -- Layout
			.relative()
			.w_full()
			.flex_none()
			.flex()
			.flex_col()
			.items_center()
			// -- Content
			.child(self.div_titlebar(cx))
			.children(self.menu_open.then(|| self.div_space_menu(cx)))
	}
}

/// Sub Divs
impl TitleView {
	fn div_titlebar(&self, cx: &Context<Self>) -> impl IntoElement {
		let hover_background = cx.global::<ThemeColors>().base.bkg_hover;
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
			.h(workspace_header_height(cx))
			.w_full()
			.flex_none()
			.flex()
			.items_center()
			.justify_center()
			.px(px(76.).max(cx.theme().font_size * (2. * Bico::SIZE_REM + 0.5) + px(8.)))
			// -- Content
			.child(
				div()
					// -- Identity
					.id("space-switcher")
					// -- Layout
					.min_w_0()
					.max_w(SPACE_MENU_WIDTH)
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
					.hover(move |style| style.bg(hover_background))
					.on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
					.on_click(cx.listener(|this, _, _, cx| {
						this.menu_open = !this.menu_open;
						cx.notify();
					})),
			)
			.child(self.div_title_actions(cx))
			// -- Behavior
			.on_mouse_down(MouseButton::Left, |_event, win, _app| win.start_window_move())
	}

	fn div_title_actions(&self, cx: &Context<Self>) -> impl IntoElement {
		let (icon, tooltip) = match UiPrefsState::color_mode(cx) {
			ThemeMode::Dark => (AppIcon::theme_dark(), "Switch to light mode"),
			ThemeMode::Light => (AppIcon::theme_light(), "Switch to dark mode"),
		};

		div()
			// -- Identity
			.id("theme-toggle-anchor")
			// -- Layout
			.absolute()
			.top_0()
			.right(px(8.))
			.h_full()
			.flex()
			.items_center()
			.justify_center()
			.gap_1()
			// -- Style
			.text_color(cx.theme().foreground)
			// -- Content
			.child(
				Bico::svg("open-agents", AppIcon::robot(), false, cx)
					.tooltip("Edit agent templates")
					.on_click(cx.listener(|this, _, _, cx| {
						this.menu_open = false;
						cx.emit(AgentsRequested);
						cx.notify();
					})),
			)
			.child(
				Bico::svg("theme-toggle", icon, false, cx)
					.tooltip(tooltip)
					.on_click(|_, _, app| UiPrefsState::toggle_color_mode(app)),
			)
			// -- Behavior
			.on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
	}

	fn div_space_menu(&self, cx: &Context<Self>) -> impl IntoElement {
		let colors = &cx.global::<ThemeColors>().base;
		let catalog = self.catalog.read(cx);
		let status = match catalog.status() {
			SpaceCatalogStatus::Loading => Some("Loading spaces…".into()),
			SpaceCatalogStatus::Ready if catalog.entries().is_empty() => Some("No known spaces.".into()),
			SpaceCatalogStatus::Failed(err) => Some(format!("Could not load spaces: {err}")),
			SpaceCatalogStatus::Disconnected => Some("Space catalog disconnected.".into()),
			SpaceCatalogStatus::Ready => None,
		};
		let home = std::env::home_dir();

		let menu = div()
			// -- Identity
			.id("space-menu")
			// -- Layout
			.w_full()
			.max_h(px(220.))
			.overflow_y_scroll()
			.flex()
			.flex_col()
			.gap_1()
			.p_1()
			// -- Style
			.bg(colors.bkg_popup)
			.border_1()
			.border_color(colors.bdr_popup)
			.rounded_md()
			// -- Content
			.children(status)
			.children(
				catalog
					.entries()
					.iter()
					.map(|entry| self.div_space_row(entry, home.as_deref(), cx)),
			)
			// -- Behavior
			.occlude();

		popup(
			workspace_header_height(cx),
			SPACE_MENU_WIDTH,
			menu,
			// -- Behavior
			cx.listener(|this, _, _, cx| {
				if this.menu_open {
					this.menu_open = false;
					cx.notify();
				}
			}),
		)
	}

	fn div_space_row(
		&self,
		entry: &WorkspaceCatalogEntry,
		home: Option<&Path>,
		cx: &Context<Self>,
	) -> impl IntoElement {
		let id = entry.space.id;
		let dir = entry.space.dir.clone();
		let name = entry
			.space
			.label
			.as_deref()
			.filter(|label| !label.trim().is_empty())
			.unwrap_or(&dir);
		let label = short_space_name(name).to_owned();
		let display_path = format_space_path(&dir, home);
		let colors = &cx.global::<ThemeColors>().base;
		let hover_background = colors.bkg_hover;
		let row_background = if entry.is_open {
			colors.bkg_surface_emphasized
		} else {
			colors.bkg_popup
		};

		div()
			// -- Identity
			.id(SharedString::from(dir.clone()))
			// -- Layout
			.flex_none()
			.flex()
			.items_center()
			.px_2()
			.py_2()
			// -- Style
			.bg(row_background)
			.cursor_pointer()
			.rounded_md()
			// -- Content
			.child(
				div()
					// -- Layout
					.min_w_0()
					.flex_1()
					.flex()
					.flex_col()
					// -- Style
					.text_color(colors.txt_content)
					// -- Content
					.child(
						div()
							// -- Style
							.truncate()
							// -- Content
							.child(label),
					)
					.child(
						div()
							// -- Style
							.truncate()
							.text_sm()
							.text_color(colors.txt_muted)
							// -- Content
							.child(display_path),
					),
			)
			// -- Behavior
			.hover(move |style| style.bg(hover_background))
			.on_click(cx.listener(move |this, _, _, cx| {
				this.menu_open = false;
				cx.emit(SpaceSelected { id, dir: dir.clone() });
				cx.notify();
			}))
	}
}

// region:    --- Support

fn format_space_path(dir: &str, home: Option<&Path>) -> String {
	let path = Path::new(dir);
	let relative = home.and_then(|home| path.strip_prefix(home).ok());
	let mut folders: Vec<_> = relative
		.unwrap_or(path)
		.components()
		.rev()
		.filter(|part| matches!(part, Component::Normal(_) | Component::ParentDir))
		.take(SPACE_PATH_MAX_FOLDERS + 1)
		.collect();

	let truncated = folders.len() > SPACE_PATH_MAX_FOLDERS;
	if !truncated && relative.is_none() {
		return dir.to_owned();
	}

	folders.truncate(SPACE_PATH_MAX_FOLDERS);
	let tail = folders
		.iter()
		.rev()
		.map(|part| part.as_os_str().to_string_lossy())
		.collect::<Vec<_>>()
		.join("/");
	let prefix = if relative.is_some() { "~/" } else { "" };
	let omitted = if truncated { ".../" } else { "" };
	format!("{prefix}{omitted}{tail}")
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[test]
	fn test_gui_view_title_view_short_space_name() {
		assert_eq!(short_space_name("zc-repos/zcoder-rust"), "zcoder-rust");
		assert_eq!(short_space_name("/src/zcoder-rust/"), "zcoder-rust");
		assert_eq!(short_space_name("My workspace"), "My workspace");
		assert_eq!(short_space_name("/"), "/");
	}

	#[test]
	fn test_gui_view_title_view_format_space_path() -> Result<()> {
		// -- Setup & Fixtures
		let home = Path::new("/home/ada");
		let cases = [
			("/home/ada", "~/"),
			("/home/ada/src/app", "~/src/app"),
			("/home/ada/a/b/c/d", "~/a/b/c/d"),
			("/home/ada/a/b/c/d/e", "~/.../b/c/d/e"),
			("/home/ada-other/src", "/home/ada-other/src"),
			("/srv/a/b/c/d", ".../a/b/c/d"),
			("/srv/app", "/srv/app"),
		];

		// -- Exec & Check
		for (dir, expected) in cases {
			assert_eq!(format_space_path(dir, Some(home)), expected, "{dir}");
		}
		assert_eq!(format_space_path("/srv/app", None), "/srv/app");

		Ok(())
	}
}

// endregion: --- Tests

use super::actions::{bind_color_mode_shortcut, bind_keys, bind_zoom_shortcuts};
use super::assets::AppAssets;
use super::comp::bind_tab_bar_keys;
use super::fmc::SpaceCatalogFmc;
use super::global::UiPrefsState;
use super::view::RootView;
use super::win;
use crate::gui::view::space::SpaceCatalogState;
use gpui::{
	App, AppContext, Entity, Global, TitlebarOptions, WindowBounds, WindowHandle, WindowId, WindowOptions, point, px,
	size,
};
use gpui_component::Root;
use simple_fs::SPath;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use zc_router::{AppActivateReq, ClientInfo, ClientKind, RouterClient};

const INITIAL_WINDOW: (f32, f32) = (1200., 800.); // (width, height)
pub(super) const TITLEBAR_H: f32 = 36.;

pub enum ControlEvent {
	Activate(AppActivateReq),
	Disconnected,
	Reconnected(RouterClient),
}

#[derive(Clone)]
pub(super) struct SpaceIo {
	pub(super) runtime: Handle,
	pub(super) socket_path: SPath,
}

pub fn run_app(
	space_dir: String,
	client: RouterClient,
	control: RouterClient,
	socket_path: SPath,
	runtime: Handle,
	mut events: mpsc::Receiver<ControlEvent>,
) {
	let assets = match AppAssets::from_archive() {
		Ok(assets) => assets,
		Err(err) => {
			eprintln!("Could not load the zcoder GUI assets: {err}");
			return;
		}
	};

	gpui_platform::application().with_assets(assets).run(move |app| {
		// -- App-wide setup
		gpui_component::init(app);
		UiPrefsState::init(app);
		bind_zoom_shortcuts(app);
		bind_color_mode_shortcut(app);
		bind_keys(app);
		bind_tab_bar_keys(app);
		app.set_global(SpaceWindows::default());
		setup_window_lifecycle(app);

		// -- Shared catalog and initial window
		let io = SpaceIo { runtime, socket_path };
		let catalog_fmc = app.new(|_| SpaceCatalogFmc::default());
		let catalog = app.new(|cx| SpaceCatalogState::new(&catalog_fmc, cx));
		catalog_fmc.update(app, |fmc, cx| fmc.connect(control, &io.runtime, cx));
		let initial = open_root_window(app, io.clone(), catalog.clone(), space_dir, client);

		// region:    --- Router Control

		app.spawn(async move |cx| {
			if !matches!(initial.await, Ok(true)) {
				cx.update(|app| app.quit());
				return;
			}
			while let Some(event) = events.recv().await {
				match event {
					ControlEvent::Activate(req) if req.new_window => {
						let Ok(wait) = req.deadline.remaining() else {
							continue;
						};
						let attach_io = io.clone();
						let dir = req.space_dir.clone();
						let attached = io
							.runtime
							.spawn(async move { tokio::time::timeout(wait, attach_io.attach(&dir)).await })
							.await;
						let client = match attached {
							Ok(Ok(Ok(client))) if client.space_id() == Some(req.space_id) => client,
							Ok(Ok(Err(err))) => {
								eprintln!("Could not attach the new zcoder window: {err}");
								continue;
							}
							Ok(Ok(Ok(_))) => {
								eprintln!("Could not attach the new zcoder window: space identity changed");
								continue;
							}
							_ => continue,
						};
						let (done_tx, done_rx) = oneshot::channel();
						let window_io = io.clone();
						let window_catalog = catalog.clone();
						cx.update(move |app| {
							if req.deadline.remaining().is_ok() {
								let opened = open_root_window(app, window_io, window_catalog, req.space_dir, client);
								app.spawn(async move |_| {
									let _ = done_tx.send(opened.await);
								})
								.detach();
							}
						});
						let _ = done_rx.await;
					}
					ControlEvent::Activate(req) => {
						cx.update(|app| activate_space(app, req));
					}
					ControlEvent::Disconnected => {
						cx.update(|app| {
							catalog_fmc.update(app, SpaceCatalogFmc::disconnect);
							for_each_space_view(app, RootView::disconnect);
						});
					}
					ControlEvent::Reconnected(control) => {
						cx.update(|app| {
							catalog_fmc.update(app, |fmc, cx| fmc.connect(control, &io.runtime, cx));
							for_each_space_view(app, RootView::restore_space);
						});
					}
				}
			}

			// -- Cleanup when the control channel closes
			cx.update(|app| {
				catalog_fmc.update(app, SpaceCatalogFmc::disconnect);
				for_each_space_view(app, RootView::disconnect);
			});
		})
		.detach();

		// endregion: --- Router Control
	});
}

/// Router attachment on the Tokio runtime.
impl SpaceIo {
	pub(super) async fn attach(&self, dir: &str) -> zc_router::Result<RouterClient> {
		let info = ClientInfo::from_space_dir(dir).with_kind(ClientKind::App);
		RouterClient::uds(&self.socket_path, info).await
	}
}

// region:    --- Support

#[derive(Default)]
struct SpaceWindows(Vec<SpaceWindow>);

struct SpaceWindow {
	id: WindowId,
	handle: WindowHandle<Root>,
	view: Entity<RootView>,
}

impl Global for SpaceWindows {}

fn open_root_window(
	app: &mut App,
	io: SpaceIo,
	catalog: Entity<SpaceCatalogState>,
	space_dir: String,
	client: RouterClient,
) -> oneshot::Receiver<bool> {
	let (width, height) = INITIAL_WINDOW;
	let (bounds, bounds_store) = win::restore_window_bounds(app, size(px(width), px(height)));
	let options = WindowOptions {
		window_bounds: Some(WindowBounds::Windowed(bounds)),
		titlebar: Some(TitlebarOptions {
			appears_transparent: true,
			traffic_light_position: Some(point(px(12.), px(11.))),
			..Default::default()
		}),
		..Default::default()
	};

	let (view_tx, view_rx) = oneshot::channel();
	let open_task = app.open_window(options, move |win, app| {
		let view = app.new(|cx| {
			let view = RootView::new(io, catalog, space_dir, client, win, cx);
			if let Some(bounds_store) = bounds_store {
				bounds_store.track(bounds, win, cx);
			}
			view
		});
		let _ = view_tx.send((win.window_handle().window_id(), view.clone()));
		app.new(|cx| gpui_component::Root::new(view, win, cx))
	});

	// -- Register the view only if its window is still open
	let (opened_tx, opened_rx) = oneshot::channel();
	app.spawn(async move |cx| match open_task.await {
		Ok(handle) => {
			if let Ok((id, view)) = view_rx.await {
				cx.update(|app| {
					if app.windows().iter().any(|window| window.window_id() == id) {
						app.global_mut::<SpaceWindows>().0.push(SpaceWindow { id, handle, view });
						app.activate(true);
						let _ = opened_tx.send(true);
					}
				});
			}
		}
		Err(error) => {
			eprintln!("Could not open the zcoder app window: {error}");
		}
	})
	.detach();
	opened_rx
}

fn setup_window_lifecycle(app: &mut App) {
	app.on_window_closed(|app, win_id| {
		app.global_mut::<SpaceWindows>().0.retain(|window| window.id != win_id);
		if app.windows().is_empty() {
			app.quit();
		}
	})
	.detach();
}

fn activate_space(app: &mut App, req: AppActivateReq) {
	if req.deadline.remaining().is_err() {
		return;
	}
	let Some((handle, view)) = app
		.global::<SpaceWindows>()
		.0
		.last()
		.map(|window| (window.handle, window.view.clone()))
	else {
		return;
	};
	if handle
		.update(app, |_, win, cx| {
			win.activate_window();
			view.update(cx, |view, cx| view.switch_space(req, win, cx));
		})
		.is_ok()
	{
		app.activate(true);
	}
}

fn for_each_space_view(app: &mut App, update: fn(&mut RootView, &mut gpui::Context<RootView>)) {
	let views: Vec<_> = app
		.global::<SpaceWindows>()
		.0
		.iter()
		.map(|window| window.view.clone())
		.collect();
	for view in views {
		view.update(app, update);
	}
}

// endregion: --- Support

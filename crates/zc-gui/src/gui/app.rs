use super::view::RootView;
use super::workspace_catalog_fmc::WorkspaceCatalogFmc;
use super::workspace_catalog_state::WorkspaceCatalogState;
use gpui::{
	App, AppContext, Bounds, Entity, Global, TitlebarOptions, WindowBounds, WindowHandle, WindowId, WindowOptions,
	point, px, size,
};
use gpui_component::Root;
use simple_fs::SPath;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use zc_router::{AppActivateReq, ClientInfo, ClientKind, RouterClient};

const INITIAL_WINDOW: (f32, f32) = (640., 380.); // (width, height)
pub(super) const TITLEBAR_H: f32 = 36.;

pub enum ControlEvent {
	Activate(AppActivateReq),
	Disconnected,
	Reconnected(RouterClient),
}

#[derive(Clone)]
pub(super) struct WorkspaceIo {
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
	gpui_platform::application().run(move |app| {
		gpui_component::init(app);
		app.set_global(WorkspaceWindows::default());
		setup_window_lifecycle(app);

		let io = WorkspaceIo { runtime, socket_path };
		let catalog_fmc = app.new(|_| WorkspaceCatalogFmc::default());
		let catalog = app.new(|cx| WorkspaceCatalogState::new(&catalog_fmc, cx));
		catalog_fmc.update(app, |fmc, cx| fmc.connect(control, &io.runtime, cx));
		let initial = open_root_window(app, io.clone(), catalog.clone(), space_dir, client);
		app.spawn(async move |cx| {
			if !matches!(initial.await, Ok(true)) {
				let _ = cx.update(|app| app.quit());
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
								eprintln!("Could not attach the new zcoder window: workspace identity changed");
								continue;
							}
							_ => continue,
						};
						let (done_tx, done_rx) = oneshot::channel();
						let window_io = io.clone();
						let window_catalog = catalog.clone();
						let _ = cx.update(move |app| {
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
						let _ = cx.update(|app| activate_workspace(app, req));
					}
					ControlEvent::Disconnected => {
						let _ = cx.update(|app| {
							catalog_fmc.update(app, WorkspaceCatalogFmc::disconnect);
							for_each_workspace(app, RootView::disconnect);
						});
					}
					ControlEvent::Reconnected(control) => {
						let _ = cx.update(|app| {
							catalog_fmc.update(app, |fmc, cx| fmc.connect(control, &io.runtime, cx));
							for_each_workspace(app, RootView::restore_workspace);
						});
					}
				}
			}
			let _ = cx.update(|app| {
				catalog_fmc.update(app, WorkspaceCatalogFmc::disconnect);
				for_each_workspace(app, RootView::disconnect);
			});
		})
		.detach();
	});
}

/// Router attachment on the Tokio runtime.
impl WorkspaceIo {
	pub(super) async fn attach(&self, dir: &str) -> zc_router::Result<RouterClient> {
		let info = ClientInfo::from_space_dir(dir).with_kind(ClientKind::App);
		RouterClient::uds(&self.socket_path, info).await
	}
}

// region:    --- Support

#[derive(Default)]
struct WorkspaceWindows(Vec<WorkspaceWindow>);

struct WorkspaceWindow {
	id: WindowId,
	handle: WindowHandle<Root>,
	view: Entity<RootView>,
}

impl Global for WorkspaceWindows {}

fn open_root_window(
	app: &mut App,
	io: WorkspaceIo,
	catalog: Entity<WorkspaceCatalogState>,
	space_dir: String,
	client: RouterClient,
) -> oneshot::Receiver<bool> {
	let (width, height) = INITIAL_WINDOW;
	let bounds = Bounds::centered(None, size(px(width), px(height)), app);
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
		let view = app.new(|cx| RootView::new(io, catalog, space_dir, client, cx));
		let _ = view_tx.send((win.window_handle().window_id(), view.clone()));
		app.new(|cx| gpui_component::Root::new(view, win, cx))
	});

	let (opened_tx, opened_rx) = oneshot::channel();
	app.spawn(async move |cx| match open_task.await {
		Ok(handle) => {
			if let Ok((id, view)) = view_rx.await {
				let _ = cx.update(|app| {
					if app.windows().iter().any(|window| window.window_id() == id) {
						app.global_mut::<WorkspaceWindows>()
							.0
							.push(WorkspaceWindow { id, handle, view });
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
		app.global_mut::<WorkspaceWindows>().0.retain(|window| window.id != win_id);
		if app.windows().is_empty() {
			app.quit();
		}
	})
	.detach();
}

fn activate_workspace(app: &mut App, req: AppActivateReq) {
	if req.deadline.remaining().is_err() {
		return;
	}
	let Some((handle, view)) = app
		.global::<WorkspaceWindows>()
		.0
		.last()
		.map(|window| (window.handle, window.view.clone()))
	else {
		return;
	};
	if handle.update(app, |_, win, _| win.activate_window()).is_ok() {
		app.activate(true);
		view.update(app, |view, cx| view.switch_workspace(req, cx));
	}
}

fn for_each_workspace(app: &mut App, update: fn(&mut RootView, &mut gpui::Context<RootView>)) {
	let views: Vec<_> = app
		.global::<WorkspaceWindows>()
		.0
		.iter()
		.map(|window| window.view.clone())
		.collect();
	for view in views {
		view.update(app, update);
	}
}

// endregion: --- Support

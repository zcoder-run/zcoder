use super::super::app::WorkspaceIo;
use super::super::workspace_catalog_state::WorkspaceCatalogState;
use super::space_view::SpaceView;
use super::title_view::{TitleView, WorkspaceSelected};
use gpui::{
	AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Task, Window,
	div,
};
use gpui_component::ActiveTheme as _;
use std::time::Duration;
use zc_core::model::Id;
use zc_router::{AppActivateReq, AppDeadline, ClientInfo, RouterClient};

pub struct RootView {
	io: WorkspaceIo,
	space_dir: String,
	space_id: Option<Id>,
	client: Option<RouterClient>,
	error: Option<SharedString>,
	attach_task: Option<Task<()>>,

	// -- Subviews
	title: Entity<TitleView>,
	space: Entity<SpaceView>,
	_title_subscription: Subscription,
}

/// Constructor
impl RootView {
	pub(in crate::gui) fn new(
		io: WorkspaceIo,
		catalog: Entity<WorkspaceCatalogState>,
		space_dir: String,
		client: RouterClient,
		cx: &mut Context<Self>,
	) -> Self {
		let workspace_name = workspace_name(&space_dir);
		// -- Subviews
		let title = cx.new(|_| TitleView::new(workspace_name.clone(), catalog));
		let space = cx.new(|_| SpaceView::new(workspace_name));
		let title_subscription = cx.subscribe(&title, |this, _, event: &WorkspaceSelected, cx| {
			this.select_workspace(event.id, event.dir.clone(), None, cx);
		});
		let space_id = client.space_id();
		release_unused_receivers(&client);
		Self {
			io,
			space_dir,
			space_id,
			client: Some(client),
			error: None,
			attach_task: None,
			title,
			space,
			_title_subscription: title_subscription,
		}
	}
}

/// Workspace selection and recovery.
impl RootView {
	pub(in crate::gui) fn switch_workspace(&mut self, req: AppActivateReq, cx: &mut Context<Self>) {
		self.select_workspace(req.space_id, req.space_dir, Some(req.deadline), cx);
	}

	fn select_workspace(&mut self, id: Id, dir: String, deadline: Option<AppDeadline>, cx: &mut Context<Self>) {
		if deadline.is_some_and(|deadline| deadline.remaining().is_err()) {
			return;
		}
		if self.client.is_some() && self.space_id == Some(id) {
			self.attach_task = None;
			self.error = None;
			cx.notify();
			return;
		}
		self.attach(dir, Some(id), deadline, cx);
	}

	pub(in crate::gui) fn disconnect(&mut self, cx: &mut Context<Self>) {
		self.attach_task = None;
		self.client = None;
		self.error = None;
		self.space.update(cx, |view, cx| view.set_connected(false, cx));
		cx.notify();
	}

	pub(in crate::gui) fn restore_workspace(&mut self, cx: &mut Context<Self>) {
		self.attach(self.space_dir.clone(), None, None, cx);
	}

	fn attach(&mut self, dir: String, expected_id: Option<Id>, deadline: Option<AppDeadline>, cx: &mut Context<Self>) {
		let io = self.io.clone();
		self.error = None;
		self.attach_task = Some(cx.spawn(async move |view, cx| {
			let mut delay = Duration::from_millis(100);
			loop {
				let timeout = match deadline {
					Some(deadline) => match deadline.remaining() {
						Ok(wait) => wait,
						Err(_) => return,
					},
					None => Duration::from_secs(5),
				};
				let attach_io = io.clone();
				let attach_dir = dir.clone();
				let result = io.runtime.spawn(async move {
					tokio::time::timeout(timeout, attach_io.attach(&attach_dir)).await
				}).await;
				if deadline.is_some_and(|deadline| deadline.remaining().is_err()) {
					return;
				}
				let result = match result {
					Ok(Ok(Ok(client))) if expected_id.is_none_or(|id| client.space_id() == Some(id)) => Ok(client),
					Ok(Ok(Ok(_))) => Err("Workspace identity changed during attach".to_string()),
					Ok(Ok(Err(err))) => Err(err.to_string()),
					Ok(Err(err)) => Err(err.to_string()),
					Err(err) => Err(err.to_string()),
				};
				let retry = expected_id.is_none() && result.is_err();
				if view.update(cx, |view, cx| {
					match result {
						Ok(client) => view.install_workspace(&dir, client, cx),
						Err(err) => view.error = Some(format!("Could not attach {dir}: {err}").into()),
					}
					cx.notify();
				}).is_err() || !retry {
					return;
				}
				if io.runtime.spawn(async move { tokio::time::sleep(delay).await }).await.is_err() {
					return;
				}
				delay = (delay * 2).min(Duration::from_secs(2));
			}
		}));
		cx.notify();
	}

	fn install_workspace(&mut self, dir: &str, client: RouterClient, cx: &mut Context<Self>) {
		let space_id = client.space_id();
		if self.space_id != space_id {
			let name = workspace_name(dir);
			self.title.update(cx, |view, cx| view.set_workspace_name(name.clone(), cx));
			self.space = cx.new(|_| SpaceView::new(name));
		}
		self.space_dir = dir.to_owned();
		self.space_id = space_id;
		release_unused_receivers(&client);
		self.client = Some(client);
		self.error = None;
		self.space.update(cx, |view, cx| view.set_connected(true, cx));
	}
}

/// Rendering
impl Render for RootView {
	fn render(&mut self, _win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
		let theme = cx.theme();
		div()
			// -- Layout
			.size_full()
			.flex()
			.flex_col()
			// -- Style
			.bg(theme.background)
			.text_color(theme.foreground)
			// -- Content
			.child(self.title.clone())
			.child(self.space.clone())
			.children(self.error.clone())
	}
}

// region:    --- Support

fn workspace_name(dir: &str) -> SharedString {
	ClientInfo::from_space_dir(dir).label.unwrap_or_else(|| dir.to_owned()).into()
}

fn release_unused_receivers(client: &RouterClient) {
	// This shell displays attachment status only. Dropping the unused receivers
	// keeps workspace notifications from accumulating before data views exist.
	drop(client.take_model_change_rx());
	drop(client.take_exec_event_rx());
}

// endregion: --- Support

use super::super::app::SpaceIo;
use super::space::{SpaceCatalogState, SpaceView};
use super::title_view::{AgentsRequested, SpaceSelected, TitleView, short_space_name};
use gpui::{
	AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Task, Window,
	div,
};
use gpui_component::ActiveTheme as _;
use std::time::Duration;
use zc_core::model::Id;
use zc_router::{AppActivateReq, AppDeadline, RouterClient};

pub struct RootView {
	io: SpaceIo,
	space_dir: String,
	space_id: Option<Id>,
	client: Option<RouterClient>,
	attach_task: Option<Task<()>>,

	// -- Subviews
	title: Entity<TitleView>,
	space: Entity<SpaceView>,
	_title_subscription: Subscription,
	_agents_subscription: Subscription,
}

/// Constructor
impl RootView {
	pub(in crate::gui) fn new(
		io: SpaceIo,
		catalog: Entity<SpaceCatalogState>,
		space_dir: String,
		client: RouterClient,
		win: &mut Window,
		cx: &mut Context<Self>,
	) -> Self {
		let space_name = short_space_name(&space_dir).into();
		// -- Subviews
		let title = cx.new(|_| TitleView::new(space_name, catalog));
		let space = cx.new(|cx| SpaceView::new(title.clone(), io.runtime.clone(), win, cx));
		space.update(cx, |view, cx| view.connect(client.clone(), true, cx));
		let title_subscription = cx.subscribe_in(&title, win, |this, _, event: &SpaceSelected, win, cx| {
			this.select_space(event.id, event.dir.clone(), None, win, cx);
		});
		let agents_subscription = cx.subscribe_in(&title, win, |this, _, _: &AgentsRequested, win, cx| {
			if let Some(client) = this.client.clone() {
				let runtime = this.io.runtime.clone();
				this.space.update(cx, |view, cx| view.show_agents(client, runtime, win, cx));
			}
		});
		let space_id = client.space_id();
		release_unused_receivers(&client);
		Self {
			io,
			space_dir,
			space_id,
			client: Some(client),
			attach_task: None,
			title,
			space,
			_title_subscription: title_subscription,
			_agents_subscription: agents_subscription,
		}
	}
}

/// Workspace selection and recovery.
impl RootView {
	pub(in crate::gui) fn switch_space(&mut self, req: AppActivateReq, win: &mut Window, cx: &mut Context<Self>) {
		self.select_space(req.space_id, req.space_dir, Some(req.deadline), win, cx);
	}

	fn select_space(
		&mut self,
		id: Id,
		dir: String,
		deadline: Option<AppDeadline>,
		win: &mut Window,
		cx: &mut Context<Self>,
	) {
		if deadline.is_some_and(|deadline| deadline.remaining().is_err()) {
			return;
		}
		if self.client.is_some() && self.space_id == Some(id) {
			self.attach_task = None;
			self.set_attachment_error(None, cx);
			self.space.update(cx, |view, cx| view.request_prompt_focus(win, cx));
			return;
		}
		self.attach(dir, Some(id), deadline, cx);
	}

	pub(in crate::gui) fn disconnect(&mut self, cx: &mut Context<Self>) {
		self.attach_task = None;
		self.client = None;
		self.set_attachment_error(None, cx);
		self.space.update(cx, |view, cx| view.set_connected(false, cx));
	}

	pub(in crate::gui) fn restore_space(&mut self, cx: &mut Context<Self>) {
		self.attach(self.space_dir.clone(), None, None, cx);
	}

	fn attach(&mut self, dir: String, expected_id: Option<Id>, deadline: Option<AppDeadline>, cx: &mut Context<Self>) {
		let io = self.io.clone();
		self.set_attachment_error(None, cx);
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
				let result = io
					.runtime
					.spawn(async move { tokio::time::timeout(timeout, attach_io.attach(&attach_dir)).await })
					.await;
				if deadline.is_some_and(|deadline| deadline.remaining().is_err()) {
					return;
				}
				let result = match result {
					Ok(Ok(Ok(client))) if expected_id.is_none_or(|id| client.space_id() == Some(id)) => Ok(client),
					Ok(Ok(Ok(_))) => Err("Space identity changed during attach".to_string()),
					Ok(Ok(Err(err))) => Err(err.to_string()),
					Ok(Err(err)) => Err(err.to_string()),
					Err(err) => Err(err.to_string()),
				};
				let retry = expected_id.is_none() && result.is_err();
				if view
					.update(cx, |view, cx| match result {
						Ok(client) => view.install_space(&dir, client, expected_id.is_some(), cx),
						Err(err) => {
							view.set_attachment_error(Some(format!("Could not attach {dir}: {err}").into()), cx)
						}
					})
					.is_err()
					|| !retry
				{
					return;
				}
				if io.runtime.spawn(async move { tokio::time::sleep(delay).await }).await.is_err() {
					return;
				}
				delay = (delay * 2).min(Duration::from_secs(2));
			}
		}));
	}

	fn install_space(&mut self, dir: &str, client: RouterClient, focus_prompt: bool, cx: &mut Context<Self>) {
		let space_id = client.space_id();
		if self.space_id != space_id {
			self.title
				.update(cx, |view, cx| view.set_space_name(short_space_name(dir).into(), cx));
		}
		self.space_dir = dir.to_owned();
		self.space_id = space_id;
		self.space.update(cx, |view, cx| view.connect(client.clone(), focus_prompt, cx));
		release_unused_receivers(&client);
		self.client = Some(client);
	}

	fn set_attachment_error(&self, error: Option<SharedString>, cx: &mut Context<Self>) {
		self.space.update(cx, |view, cx| view.set_attachment_error(error, cx));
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
			.child(self.space.clone())
	}
}

// region:    --- Support

fn release_unused_receivers(client: &RouterClient) {
	// This shell displays attachment status only. Dropping the unused receivers
	// keeps workspace notifications from accumulating before data views exist.
	drop(client.take_model_change_rx());
	drop(client.take_exec_event_rx());
}

// endregion: --- Support

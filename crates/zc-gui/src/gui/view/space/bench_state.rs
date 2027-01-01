use crate::gui::fmc::{BenchEvent, BenchFmc, BenchRpcResult};
use gpui::{AppContext, Context, Entity, EventEmitter, Subscription, Task};
use std::time::Duration;
use tokio::runtime::Handle;
use zc_core::model::{Bench, EpochUs, Id, Run};
use zc_router::{RouterClient, RunModelInfo};

#[path = "run_popup_state.rs"]
mod run_popup_state;

#[cfg(test)]
pub(super) use run_popup_state::format_raw_responses;
pub(super) use run_popup_state::{RunPopupContent, RunPopupFeedback, RunPopupState, RunPopupTab};

pub(super) fn available_prompt_for_run_popup(prompt: Option<&str>) -> Option<&str> {
	prompt.filter(|text| !text.trim().is_empty())
}

const RUN_METRICS_INTERVAL: Duration = Duration::from_millis(200);

pub(super) struct BenchState {
	fmc: Entity<BenchFmc>,
	space_id: Option<Id>,
	connected: bool,
	benches: Vec<Bench>,
	selected: Option<Id>,
	run: Option<Run>,
	run_model_info: Option<RunModelInfo>,
	run_model_task: Option<Task<()>>,
	run_popup: RunPopupState,
	run_metrics_tick: Option<Task<()>>,
	catalog: Refresh,
	latest: Refresh,
	creation: Option<Task<()>>,
	create_error: Option<String>,
	submission: Option<Task<()>>,
	submit_error: Option<String>,
	_subscription: Subscription,
}

pub(super) enum BenchStateEvent {
	SelectionChanged,
	DisplayedRunChanged,
	PromptAccepted(String),
	WorkspaceDisconnected,
}

/// Constructor.
impl BenchState {
	pub(super) fn new(runtime: Handle, cx: &mut Context<Self>) -> Self {
		let fmc = cx.new(|_| BenchFmc::new(runtime));
		let subscription = cx.subscribe(&fmc, |this, _, event, cx| match event {
			BenchEvent::ActiveChanged => this.refresh_catalog(cx),
			BenchEvent::RunChanged(id) if this.selected == Some(*id) => this.refresh_latest(cx),
			BenchEvent::Disconnected => this.disconnect(cx),
			_ => {}
		});
		Self {
			fmc,
			space_id: None,
			connected: false,
			benches: Vec::new(),
			selected: None,
			run: None,
			run_model_info: None,
			run_model_task: None,
			run_popup: RunPopupState::default(),
			run_metrics_tick: None,
			catalog: Refresh::default(),
			latest: Refresh::default(),
			creation: None,
			create_error: None,
			submission: None,
			submit_error: None,
			_subscription: subscription,
		}
	}
}

/// Workspace lifecycle and user actions.
impl BenchState {
	pub(super) fn connect(&mut self, client: RouterClient, cx: &mut Context<Self>) {
		self.disconnect(cx);
		let space_id = client.space_id();
		if self.space_id != space_id {
			self.space_id = space_id;
			self.benches.clear();
			self.change_selection(None, cx);
		}
		self.connected = self.fmc.update(cx, |fmc, cx| fmc.connect(client, cx)).is_some();
		if self.connected {
			self.refresh_catalog(cx);
		}
		cx.notify();
	}

	pub(super) fn disconnect(&mut self, cx: &mut Context<Self>) {
		self.fmc.update(cx, |fmc, _| fmc.disconnect());
		if self.connected {
			cx.emit(BenchStateEvent::WorkspaceDisconnected);
		}
		self.connected = false;
		self.run_model_task = None;
		self.run_popup = RunPopupState::default();
		self.run_metrics_tick = None;
		self.catalog = Refresh::default();
		self.latest = Refresh::default();
		self.creation = None;
		self.create_error = None;
		self.submission = None;
		self.submit_error = None;
		cx.notify();
	}

	pub(super) fn select(&mut self, id: Id, cx: &mut Context<Self>) {
		if self.connected && self.benches.iter().any(|bench| bench.id == id) {
			self.change_selection(Some(id), cx);
		}
	}

	pub(super) fn retry(&mut self, cx: &mut Context<Self>) {
		self.refresh_catalog(cx);
	}

	pub(super) fn create_bench(&mut self, cx: &mut Context<Self>) {
		if !self.can_create_bench() {
			return;
		}
		let Some(reply) = self.fmc.read(cx).create_numbered(cx) else {
			return;
		};
		self.create_error = None;
		self.creation = Some(cx.spawn(async move |state, cx| {
			let reply = reply.await;
			let _ = state.update(cx, |this, cx| {
				this.creation = None;
				match reply {
					Ok(bench) => {
						let id = bench.id;
						if !this.benches.iter().any(|cached| cached.id == id) {
							this.benches.push(bench);
						}
						this.change_selection(Some(id), cx);
					}
					Err(err) => this.create_error = Some(err),
				}
				this.refresh_catalog(cx);
				cx.notify();
			});
		}));
		cx.notify();
	}

	pub(super) fn submit(&mut self, draft: String, cx: &mut Context<Self>) {
		if !self.can_submit() || draft.trim().is_empty() {
			return;
		}
		let (Some(space_id), Some(bench_id)) = (self.space_id, self.selected) else {
			return;
		};
		let Some(reply) = self.fmc.read(cx).submit(space_id, bench_id, draft.clone(), cx) else {
			return;
		};
		self.submit_error = None;
		self.submission = Some(cx.spawn(async move |state, cx| {
			let reply = reply.await;
			let _ = state.update(cx, |this, cx| {
				this.submission = None;
				match reply {
					Ok(_) => cx.emit(BenchStateEvent::PromptAccepted(draft)),
					Err(err) => this.submit_error = Some(err),
				}
				this.refresh_latest(cx);
				cx.notify();
			});
		}));
		cx.notify();
	}
}

/// Render state.
impl BenchState {
	pub(super) fn benches(&self) -> &[Bench] {
		&self.benches
	}

	pub(super) fn selected(&self) -> Option<Id> {
		self.selected
	}

	pub(super) fn run(&self) -> Option<&Run> {
		self.run.as_ref()
	}

	pub(super) fn run_model_info(&self) -> Option<&RunModelInfo> {
		self.run_model_info.as_ref()
	}

	pub(super) fn run_popup(&self) -> &RunPopupState {
		&self.run_popup
	}

	pub(super) fn run_elapsed_seconds(&self) -> Option<f64> {
		let run = self.run.as_ref()?;
		let end_us = run
			.end
			.as_ref()
			.map(EpochUs::as_i64)
			.or_else(|| self.run_metrics_tick.is_some().then(|| EpochUs::now().as_i64()))?;
		Some(end_us.saturating_sub(run.ctime.as_i64()).max(0) as f64 / 1_000_000.)
	}

	pub(super) fn connected(&self) -> bool {
		self.connected
	}

	pub(super) fn loading_benches(&self) -> bool {
		self.catalog.task.is_some()
	}

	pub(super) fn loading_result(&self) -> bool {
		self.latest.task.is_some()
	}

	pub(super) fn sending(&self) -> bool {
		self.submission.is_some()
	}

	pub(super) fn refresh_error(&self) -> Option<&str> {
		self.catalog.error.as_deref().or(self.latest.error.as_deref())
	}

	pub(super) fn submit_error(&self) -> Option<&str> {
		self.submit_error.as_deref()
	}

	pub(super) fn create_error(&self) -> Option<&str> {
		self.create_error.as_deref()
	}

	pub(super) fn can_create_bench(&self) -> bool {
		self.connected && self.creation.is_none()
	}

	pub(super) fn can_submit(&self) -> bool {
		self.connected
			&& self.selected.is_some()
			&& self.catalog.task.is_none()
			&& self.catalog.error.is_none()
			&& !self.sending()
	}
}

/// Prompt editor lifecycle.
impl EventEmitter<BenchStateEvent> for BenchState {}

/// Run details lifecycle.
impl BenchState {
	pub(super) fn open_run_popup(&mut self, run_id: Id, cx: &mut Context<Self>) -> bool {
		if !self.connected || !self.run.as_ref().is_some_and(|run| run.id == run_id) {
			return false;
		}
		self.run_popup.open(run_id, &self.fmc, cx);
		cx.notify();
		true
	}

	pub(super) fn close_run_popup(&mut self, cx: &mut Context<Self>) {
		self.run_popup.close();
		cx.notify();
	}

	pub(super) fn activate_run_popup_tab(&mut self, tab: RunPopupTab, cx: &mut Context<Self>) {
		self.run_popup.activate(tab, &self.fmc, cx);
		cx.notify();
	}

	pub(super) fn toggle_run_popup_message(&mut self, key: [usize; 2], cx: &mut Context<Self>) {
		self.run_popup.toggle_message(key);
		cx.notify();
	}
}

// region:    --- Support

#[derive(Default)]
struct Refresh {
	task: Option<Task<()>>,
	dirty: bool,
	error: Option<String>,
}

/// Selection and refresh lifecycle.
impl BenchState {
	fn change_selection(&mut self, selected: Option<Id>, cx: &mut Context<Self>) {
		if self.selected == selected {
			return;
		}
		self.selected = selected;
		self.run = None;
		self.run_model_info = None;
		self.run_model_task = None;
		self.run_popup = RunPopupState::default();
		self.run_metrics_tick = None;
		self.latest = Refresh::default();
		self.submission = None;
		self.submit_error = None;
		cx.emit(BenchStateEvent::SelectionChanged);
		self.refresh_latest(cx);
		cx.notify();
	}

	fn refresh_catalog(&mut self, cx: &mut Context<Self>) {
		if self.catalog.task.is_some() {
			self.catalog.dirty = true;
			return;
		}
		let Some(reply) = self.fmc.read(cx).list_active(cx) else {
			return;
		};
		self.catalog.task = Some(cx.spawn(async move |state, cx| {
			let reply = reply.await;
			let _ = state.update(cx, |this, cx| this.finish_catalog(reply, cx));
		}));
		cx.notify();
	}

	fn finish_catalog(&mut self, reply: BenchRpcResult<Vec<Bench>>, cx: &mut Context<Self>) {
		self.catalog.task = None;
		if std::mem::take(&mut self.catalog.dirty) {
			self.refresh_catalog(cx);
			return;
		}
		match reply {
			Ok(benches) => {
				self.catalog.error = None;
				let selected = resolve_selection(&benches, self.selected);
				self.benches = benches;
				if self.selected == selected {
					self.refresh_latest(cx);
				} else {
					self.change_selection(selected, cx);
				}
			}
			Err(err) => self.catalog.error = Some(err),
		}
		cx.notify();
	}

	fn refresh_latest(&mut self, cx: &mut Context<Self>) {
		if self.latest.task.is_some() {
			self.latest.dirty = true;
			return;
		}
		let Some(bench_id) = self.selected else {
			return;
		};
		let Some(reply) = self.fmc.read(cx).latest(bench_id, cx) else {
			return;
		};
		self.latest.task = Some(cx.spawn(async move |state, cx| {
			let reply = reply.await;
			let _ = state.update(cx, |this, cx| {
				this.latest.task = None;
				let dirty = std::mem::take(&mut this.latest.dirty);
				match reply {
					Ok(run) => {
						let changed = this.run.as_ref().map(|run| run.id) != run.as_ref().map(|run| run.id);
						this.run = run;
						this.latest.error = None;
						this.sync_run_metrics_tick(cx);
						if changed {
							this.run_model_info = None;
							this.run_model_task = None;
							this.run_popup = RunPopupState::default();
							cx.emit(BenchStateEvent::DisplayedRunChanged);
						} else if !dirty {
							this.run_popup.invalidate(&this.fmc, cx);
						}
						if !dirty {
							this.refresh_run_model_info(cx);
						}
					}
					Err(err) => this.latest.error = Some(err),
				}
				if dirty {
					this.refresh_latest(cx);
				}
				cx.notify();
			});
		}));
		cx.notify();
	}

	fn refresh_run_model_info(&mut self, cx: &mut Context<Self>) {
		let Some(run_id) = self.run.as_ref().map(|run| run.id) else {
			return;
		};
		let Some(reply) = self.fmc.read(cx).model_info(run_id, cx) else {
			return;
		};
		self.run_model_task = Some(cx.spawn(async move |state, cx| {
			let reply = reply.await;
			let _ = state.update(cx, |this, cx| {
				if !this.connected || !this.run.as_ref().is_some_and(|run| run.id == run_id) {
					return;
				}
				this.run_model_task = None;
				if let Ok(info) = reply
					&& this.run_model_info != info
				{
					this.run_model_info = info;
					cx.notify();
				}
			});
		}));
	}

	fn sync_run_metrics_tick(&mut self, cx: &mut Context<Self>) {
		let active = self.connected
			&& self
				.run
				.as_ref()
				.is_some_and(|run| run.end.is_none() && run.end_state.is_none() && run.error.is_none());
		if !active {
			self.run_metrics_tick = None;
		} else if self.run_metrics_tick.is_none() {
			let executor = cx.background_executor().clone();
			self.run_metrics_tick = Some(cx.spawn(async move |state, cx| {
				loop {
					executor.timer(RUN_METRICS_INTERVAL).await;
					if state.update(cx, |_, cx| cx.notify()).is_err() {
						break;
					}
				}
			}));
		}
	}
}

fn resolve_selection(benches: &[Bench], current: Option<Id>) -> Option<Id> {
	current
		.filter(|id| benches.iter().any(|bench| bench.id == *id))
		.or_else(|| benches.iter().find(|bench| bench.position == Some(-1)).map(|bench| bench.id))
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[test]
	fn test_gui_view_bench_state_resolve_selection_after_default_replacement() -> Result<()> {
		// -- Setup & Fixtures
		let active = [Bench {
			id: Id::default(),
			space_id: Id::default(),
			ctime: EpochUs::now(),
			mtime: EpochUs::now(),
			ltime: EpochUs::now(),
			name: "default".into(),
			position: Some(-1),
			archived: None,
		}];

		// -- Exec & Check
		assert_eq!(resolve_selection(&active, None), Some(active[0].id));
		assert_eq!(resolve_selection(&active, Some(active[0].id)), Some(active[0].id));
		assert_eq!(resolve_selection(&[], Some(active[0].id)), None);
		Ok(())
	}
}

// endregion: --- Tests

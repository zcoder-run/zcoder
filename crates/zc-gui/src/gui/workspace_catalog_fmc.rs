use gpui::{Context, EventEmitter, Task};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use zc_router::{RouterClient, WorkspaceCatalogChanges, WorkspaceCatalogEntry, workspace_catalog};

#[derive(Default)]
pub(super) struct WorkspaceCatalogFmc {
	bridge: Option<Task<()>>,
}

pub(super) enum WorkspaceCatalogEvent {
	Loading,
	Updated(CatalogResult),
	Disconnected,
}

type CatalogResult = Result<Vec<WorkspaceCatalogEntry>, String>;

/// Connection lifecycle.
impl WorkspaceCatalogFmc {
	pub(super) fn connect(&mut self, client: RouterClient, runtime: &Handle, cx: &mut Context<Self>) {
		self.bridge = None;
		cx.emit(WorkspaceCatalogEvent::Loading);

		let Some(changes) = client.take_workspace_catalog_changes() else {
			cx.emit(WorkspaceCatalogEvent::Updated(Err("Workspace catalog subscription unavailable.".into())));
			return;
		};

		let (updates_tx, mut updates_rx) = mpsc::channel(1);
		runtime.spawn(watch_catalog(client, changes, updates_tx));
		self.bridge = Some(cx.spawn(async move |fmc, cx| {
			while let Some(result) = updates_rx.recv().await {
				if fmc.update(cx, |_, cx| cx.emit(WorkspaceCatalogEvent::Updated(result))).is_err() {
					break;
				}
			}
		}));
	}

	pub(super) fn disconnect(&mut self, cx: &mut Context<Self>) {
		self.bridge = None;
		cx.emit(WorkspaceCatalogEvent::Disconnected);
	}
}

/// Catalog snapshots and connection state.
impl EventEmitter<WorkspaceCatalogEvent> for WorkspaceCatalogFmc {}

// region:    --- Support

async fn watch_catalog(
	client: RouterClient,
	mut changes: WorkspaceCatalogChanges,
	updates: mpsc::Sender<CatalogResult>,
) {
	// Dropping the foreground bridge closes the receiver and cancels even an in-flight query.
	tokio::select! {
		_ = updates.closed() => {}
		_ = async {
			loop {
				let result = match tokio::time::timeout(Duration::from_secs(5), workspace_catalog(&client)).await {
					Ok(result) => result.map_err(|err| err.to_string()),
					Err(_) => Err("Workspace catalog request timed out.".into()),
				};
				let failed = result.is_err();
				if updates.send(result).await.is_err() {
					break;
				}
				if failed {
					tokio::select! {
						result = changes.changed() => {
							if result.is_err() {
								break;
							}
						}
						_ = tokio::time::sleep(Duration::from_secs(2)) => {}
					}
				} else if changes.changed().await.is_err() {
					break;
				}
			}
		} => {}
	}
}

// endregion: --- Support

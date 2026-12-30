use super::workspace_catalog_fmc::{WorkspaceCatalogEvent, WorkspaceCatalogFmc};
use gpui::{Context, Entity, Subscription};
use zc_router::WorkspaceCatalogEntry;

pub(super) struct WorkspaceCatalogState {
	entries: Vec<WorkspaceCatalogEntry>,
	status: WorkspaceCatalogStatus,
	_subscription: Subscription,
}

pub(super) enum WorkspaceCatalogStatus {
	Loading,
	Ready,
	Failed(String),
	Disconnected,
}

/// Constructor.
impl WorkspaceCatalogState {
	pub(super) fn new(fmc: &Entity<WorkspaceCatalogFmc>, cx: &mut Context<Self>) -> Self {
		let subscription = cx.subscribe(fmc, |this, _, event, cx| {
			this.status = match event {
				WorkspaceCatalogEvent::Loading => {
					this.entries.clear();
					WorkspaceCatalogStatus::Loading
				}
				WorkspaceCatalogEvent::Updated(Ok(entries)) => {
					this.entries.clone_from(entries);
					WorkspaceCatalogStatus::Ready
				}
				WorkspaceCatalogEvent::Updated(Err(err)) => {
					if matches!(&this.status, WorkspaceCatalogStatus::Failed(previous) if previous == err) {
						return;
					}
					WorkspaceCatalogStatus::Failed(err.clone())
				}
				WorkspaceCatalogEvent::Disconnected => {
					this.entries.clear();
					WorkspaceCatalogStatus::Disconnected
				}
			};
			cx.notify();
		});
		Self {
			entries: Vec::new(),
			status: WorkspaceCatalogStatus::Loading,
			_subscription: subscription,
		}
	}
}

/// Render state.
impl WorkspaceCatalogState {
	pub(super) fn entries(&self) -> &[WorkspaceCatalogEntry] {
		&self.entries
	}

	pub(super) fn status(&self) -> &WorkspaceCatalogStatus {
		&self.status
	}
}

use crate::gui::fmc::{SpaceCatalogEvent, SpaceCatalogFmc};
use gpui::{Context, Entity, Subscription};
use zc_router::WorkspaceCatalogEntry;

pub(in crate::gui) struct SpaceCatalogState {
	entries: Vec<WorkspaceCatalogEntry>,
	status: SpaceCatalogStatus,
	_subscription: Subscription,
}

pub(super) enum SpaceCatalogStatus {
	Loading,
	Ready,
	Failed(String),
	Disconnected,
}

/// Constructor.
impl SpaceCatalogState {
	pub(in crate::gui) fn new(fmc: &Entity<SpaceCatalogFmc>, cx: &mut Context<Self>) -> Self {
		let subscription = cx.subscribe(fmc, |this, _, event, cx| {
			this.status = match event {
				SpaceCatalogEvent::Loading => {
					this.entries.clear();
					SpaceCatalogStatus::Loading
				}
				SpaceCatalogEvent::Updated(Ok(entries)) => {
					this.entries.clone_from(entries);
					SpaceCatalogStatus::Ready
				}
				SpaceCatalogEvent::Updated(Err(err)) => {
					if matches!(&this.status, SpaceCatalogStatus::Failed(previous) if previous == err) {
						return;
					}
					SpaceCatalogStatus::Failed(err.clone())
				}
				SpaceCatalogEvent::Disconnected => {
					this.entries.clear();
					SpaceCatalogStatus::Disconnected
				}
			};
			cx.notify();
		});
		Self {
			entries: Vec::new(),
			status: SpaceCatalogStatus::Loading,
			_subscription: subscription,
		}
	}
}

/// Render state.
impl SpaceCatalogState {
	pub(super) fn entries(&self) -> &[WorkspaceCatalogEntry] {
		&self.entries
	}

	pub(super) fn status(&self) -> &SpaceCatalogStatus {
		&self.status
	}
}

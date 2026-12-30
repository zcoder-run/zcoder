use crate::model::{SpaceBmc, get_model_bus};
use zc_router::{ModelChangeTx, RouterMsg, RouterMsgData};

/// Runs the model change loop, listening to the Core model bus and forwarding each
/// change to the frontend as a `RouterMsgData::ModelChange` message.
pub async fn run_model_change_loop(model_change_tx: ModelChangeTx) {
	let mut model_rx = get_model_bus().subscribe();

	while let Ok(event) = model_rx.recv().await {
		let space_id = event.rel_ids.space_id.unwrap_or_default();
		let mut msg = RouterMsg::new(RouterMsgData::ModelChange(event));
		msg.space_id = space_id;
		if model_change_tx.send(msg).await.is_err() {
			break;
		}
	}
}

/// Subscribes before server startup so a committed catalog change cannot race registration.
pub fn forward_workspace_catalog_changes(model_change_tx: ModelChangeTx) -> impl Future<Output = ()> {
	let mut changes = SpaceBmc::subscribe_catalog_changes();
	async move {
		while changes.changed().await.is_ok() {
			let msg = RouterMsg::new(RouterMsgData::WorkspaceCatalogChanged);
			if model_change_tx.send(msg).await.is_err() {
				break;
			}
		}
	}
}

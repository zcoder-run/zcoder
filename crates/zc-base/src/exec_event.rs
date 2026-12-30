use crate::model::{RunBmc, get_model_manager};
use zc_core::exec::ExecEventRx;
use zc_router::{RouterMsg, RouterMsgData, RouterMsgTx};

/// Reads run lifecycle events from the Core executor status stream and forwards
/// each one as a `RouterMsgData::ExecEvent` on the outbound Core message channel.
pub async fn run_exec_event_loop(mut exec_event_rx: ExecEventRx, exec_event_tx: RouterMsgTx) {
	while let Ok(exec_event) = exec_event_rx.recv().await {
		let run_id = match &exec_event {
			zc_core::exec::ExecEvent::RunStart(id) => *id,
			zc_core::exec::ExecEvent::RunEnd(id) => *id,
			zc_core::exec::ExecEvent::RunError(id) => *id,
		};
		let Ok(mm) = get_model_manager() else {
			tracing::warn!("cannot forward lifecycle event for run {run_id}: model unavailable");
			continue;
		};
		let run = match RunBmc::get(mm, run_id).await {
			Ok(run) => run,
			Err(err) => {
				tracing::warn!("cannot resolve workspace for lifecycle event for run {run_id}: {err}");
				continue;
			}
		};
		let mut msg = RouterMsg::new(RouterMsgData::ExecEvent(exec_event));
		msg.space_id = run.space_id;
		if exec_event_tx.send(msg).await.is_err() {
			break;
		}
	}
}

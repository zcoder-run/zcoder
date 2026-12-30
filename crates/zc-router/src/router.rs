use crate::error::Result;
use crate::exec::ExecCmd;
use crate::model_rpc::{ModelRpcCmdTx, ModelRpcError, ModelRpcReply, ModelRpcReq};
use crate::msg::{RouterMsg, RouterMsgData, RouterMsgRx, RouterMsgTx};
use zc_common::MsgId;
use zc_core::exec::{ExecCmdTx, ExecReq};
use zc_core::model::Id;

// region:    --- Router Loop

/// Receives [`RouterMsg`] values from the transport and routes each one to Core.
pub async fn run_router(
	mut router_rx: RouterMsgRx,
	exec_cmd_tx: ExecCmdTx,
	model_rpc_cmd_tx: ModelRpcCmdTx,
	reply_tx: RouterMsgTx,
) -> Result<()> {
	while let Ok(msg) = router_rx.recv().await {
		route(&exec_cmd_tx, &model_rpc_cmd_tx, &reply_tx, msg).await?;
	}

	Ok(())
}

// endregion: --- Router Loop

// region:    --- Router

/// Dispatches a [`RouterMsg`] to the appropriate Core subsystem.
pub async fn route(
	exec_cmd_tx: &ExecCmdTx,
	model_rpc_cmd_tx: &ModelRpcCmdTx,
	reply_tx: &RouterMsgTx,
	msg: RouterMsg,
) -> Result<()> {
	let msg_id = msg.msg_id;
	let space_id = msg.space_id;

	match msg.data {
		RouterMsgData::Exec(cmd) => {
			route_exec(exec_cmd_tx, reply_tx, msg_id, space_id, cmd).await?;
		}
		RouterMsgData::ModelRpcReq(req) => {
			route_model_rpc_req(
				model_rpc_cmd_tx,
				reply_tx,
				msg_id,
				space_id,
				None,
				req,
				std::convert::identity,
			)
			.await?;
		}
		RouterMsgData::ModelRpcRes(reply) => {
			route_model_rpc_res(reply_tx, msg_id, space_id, reply).await?;
		}
		RouterMsgData::ModelChange(_) | RouterMsgData::ExecEvent(_) => {
			// Notifications have a separate delivery path and do not need Core dispatch.
		}
		RouterMsgData::Attach(_) | RouterMsgData::AttachOk(_) | RouterMsgData::AttachErr(_) => {
			// The socket transport handles the attach handshake before regular routing.
		}
		RouterMsgData::AttachRole { .. }
		| RouterMsgData::AppOpen(_)
		| RouterMsgData::AppOpenOk(_)
		| RouterMsgData::AppOpenErr(_)
		| RouterMsgData::AppActivate(_)
		| RouterMsgData::WorkspaceCatalogChanged => {
			return Err("app-control messages require the socket role dispatcher".into());
		}
	}

	Ok(())
}

// endregion: --- Router

// region:    --- Support

async fn route_exec(
	exec_cmd_tx: &ExecCmdTx,
	reply_tx: &RouterMsgTx,
	msg_id: MsgId,
	space_id: Id,
	cmd: ExecCmd,
) -> Result<()> {
	let (accepted, acceptance_rx) = zc_common::event_base::new_once("exec_acceptance");
	let enqueue = exec_cmd_tx
		.send(ExecReq {
			space_id,
			cmd,
			accepted,
		})
		.await;
	let reply_tx = reply_tx.clone();
	tokio::spawn(async move {
		let reply = match enqueue {
			Ok(()) => match acceptance_rx.recv().await {
				Ok(result) => result.map_err(ModelRpcError::custom),
				Err(err) => Err(ModelRpcError::custom(err.to_string())),
			},
			Err(err) => Err(ModelRpcError::custom(err.to_string())),
		};
		let msg = RouterMsg {
			msg_id,
			space_id,
			data: RouterMsgData::ModelRpcRes(ModelRpcReply::PromptAccepted(reply)),
		};
		let _ = reply_tx.send(msg).await;
	});
	Ok(())
}

pub(crate) async fn route_model_rpc_req(
	model_rpc_cmd_tx: &ModelRpcCmdTx,
	reply_tx: &RouterMsgTx,
	msg_id: MsgId,
	space_id: Id,
	assigned_space_id: Option<Id>,
	req: ModelRpcReq,
	map_reply: impl FnOnce(ModelRpcReply) -> ModelRpcReply + Send + 'static,
) -> Result<()> {
	let (res_tx, res_rx) = zc_common::event_base::new_once("model_rpc_local");
	let cmd = req.into_cmd_for_space(res_tx, assigned_space_id);
	model_rpc_cmd_tx.send(cmd).await?;
	let reply_tx = reply_tx.clone();

	tokio::spawn(async move {
		if let Ok(reply) = res_rx.recv().await {
			let res_msg = RouterMsg {
				msg_id,
				space_id,
				data: RouterMsgData::ModelRpcRes(map_reply(reply)),
			};
			if reply_tx.send(res_msg).await.is_err() {
				tracing::warn!("failed to route model RPC reply msg_id={msg_id:?}");
			}
		}
	});

	Ok(())
}

async fn route_model_rpc_res(reply_tx: &RouterMsgTx, msg_id: MsgId, space_id: Id, reply: ModelRpcReply) -> Result<()> {
	reply_tx
		.send(RouterMsg {
			msg_id,
			space_id,
			data: RouterMsgData::ModelRpcRes(reply),
		})
		.await?;
	Ok(())
}

// endregion: --- Support

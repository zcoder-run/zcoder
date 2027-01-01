// region:    --- Modules

use zc_base::model::{AixcBmc, BenchBmc, ModelManager, RunBmc, get_model_manager};
use zc_common::event_base::new_mpsc_bounded;
use zc_core::model::Id;
use zc_router::{
	ModelRpcCmd, ModelRpcCmdRx, ModelRpcError, ModelRpcReply, RouterClient, new_model_rpc_cmd_channel, run_router,
};

type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

// endregion: --- Modules

// region:    --- Test Router Support

/// Starts a router wired to a local model RPC stub for the `zc-tui` tests.
///
/// `zc-tui` does not own the model layer, so the router forwards its model RPC
/// commands to the stub below, which serves them by reading the model manager.
/// This mirrors what `zc-base` does in production and keeps the tests runnable
/// without a base process.
pub fn start_router_with_stub() -> Result<RouterClient> {
	start_router(None)
}

pub fn start_router_with_scoped_stub(space_id: Id) -> Result<RouterClient> {
	start_router(Some(space_id))
}

// endregion: --- Test Router Support

// region:    --- Support

fn start_router(attached_space_id: Option<Id>) -> Result<RouterClient> {
	let (router_msg_tx, router_msg_rx) = new_mpsc_bounded("test_router_msg", 10)?;
	let (reply_tx, reply_rx) = new_mpsc_bounded("test_router_reply", 10)?;
	let (exec_cmd_tx, _exec_cmd_rx) = new_mpsc_bounded("test_exec_cmd", 10)?;
	let (_model_change_tx, model_change_rx) = new_mpsc_bounded("test_model_change", 10)?;
	let (_exec_event_tx, exec_event_rx) = new_mpsc_bounded("test_exec_event", 10)?;

	let (model_rpc_cmd_tx, model_rpc_cmd_rx) = new_model_rpc_cmd_channel();
	tokio::spawn(run_model_rpc_stub(model_rpc_cmd_rx, attached_space_id));
	tokio::spawn(run_router(router_msg_rx, exec_cmd_tx, model_rpc_cmd_tx, reply_tx));

	Ok(RouterClient::in_proc(
		router_msg_tx,
		model_change_rx,
		exec_event_rx,
		reply_rx,
	))
}

async fn run_model_rpc_stub(mut model_rpc_cmd_rx: ModelRpcCmdRx, attached_space_id: Option<Id>) {
	while let Ok(cmd) = model_rpc_cmd_rx.recv().await {
		match cmd {
			ModelRpcCmd::RunGet { id, res_tx } => {
				let reply = match get_model_manager() {
					Ok(mm) => RunBmc::get(mm, id).await.map(Some).map_err(map_model_err),
					Err(err) => Err(map_model_err(err)),
				};
				res_tx.send(ModelRpcReply::Run(reply));
			}
			ModelRpcCmd::RunList { options, res_tx } => {
				let reply = match get_model_manager() {
					Ok(mm) => RunBmc::list(mm, Some(options)).await.map_err(map_model_err),
					Err(err) => Err(map_model_err(err)),
				};
				res_tx.send(ModelRpcReply::RunList(reply));
			}
			ModelRpcCmd::AirGet { id, res_tx } => {
				let reply = match get_model_manager() {
					Ok(mm) => AixcBmc::get(mm, id).await.map(Some).map_err(map_model_err),
					Err(err) => Err(map_model_err(err)),
				};
				res_tx.send(ModelRpcReply::Air(reply));
			}
			ModelRpcCmd::AirList { options, res_tx } => {
				let reply = match get_model_manager() {
					Ok(mm) => AixcBmc::list(mm, Some(options)).await.map_err(map_model_err),
					Err(err) => Err(map_model_err(err)),
				};
				res_tx.send(ModelRpcReply::AirList(reply));
			}
			ModelRpcCmd::DbSize { res_tx } => {
				let reply = match get_model_manager() {
					Ok(mm) => mm.db_size().await.map_err(map_model_err),
					Err(err) => Err(map_model_err(err)),
				};
				res_tx.send(ModelRpcReply::DbSize(reply));
			}
			ModelRpcCmd::WorkspaceCatalog { res_tx } => {
				res_tx.send(ModelRpcReply::WorkspaceCatalog(Err(ModelRpcError::custom(
					"workspace catalog is not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::BenchGetDefault { space_id, res_tx } => {
				let reply = match workspace_model(attached_space_id.or(space_id)) {
					Ok((mm, space_id)) => BenchBmc::get_default(mm, space_id).await.map_err(map_model_err),
					Err(err) => Err(err),
				};
				res_tx.send(ModelRpcReply::BenchGetDefault(reply));
			}
			ModelRpcCmd::BenchListActive { space_id, res_tx } => {
				let reply = match workspace_model(attached_space_id.or(space_id)) {
					Ok((mm, space_id)) => BenchBmc::list_active(mm, space_id).await.map_err(map_model_err),
					Err(err) => Err(err),
				};
				res_tx.send(ModelRpcReply::BenchListActive(reply));
			}
			ModelRpcCmd::BenchCreateNumbered { space_id, res_tx } => {
				let reply = match workspace_model(attached_space_id.or(space_id)) {
					Ok((mm, space_id)) => BenchBmc::create_numbered(mm, space_id).await.map_err(map_model_err),
					Err(err) => Err(err),
				};
				res_tx.send(ModelRpcReply::BenchCreateNumbered(reply));
			}
			ModelRpcCmd::RunLatestForBench {
				space_id,
				bench_id,
				res_tx,
			} => {
				let reply = match workspace_model(attached_space_id.or(space_id)) {
					Ok((mm, space_id)) => RunBmc::latest_for_bench(mm, space_id, bench_id).await.map_err(map_model_err),
					Err(err) => Err(err),
				};
				res_tx.send(ModelRpcReply::RunLatestForBench(reply));
			}
			ModelRpcCmd::RunModelInfo { res_tx, .. } => {
				res_tx.send(ModelRpcReply::RunModelInfo(Err(ModelRpcError::custom(
					"run model info is not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::RunRawResponses { res_tx, .. } => {
				res_tx.send(ModelRpcReply::RunRawResponses(Err(ModelRpcError::custom(
					"raw responses are not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::RunTabAvailability { res_tx, .. } => {
				res_tx.send(ModelRpcReply::RunTabAvailability(Err(ModelRpcError::custom(
					"run tab availability is not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::RunUserPrompt { res_tx, .. } => {
				res_tx.send(ModelRpcReply::RunUserPrompt(Err(ModelRpcError::custom(
					"user prompts are not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::RunAiPrompts { res_tx, .. } => {
				res_tx.send(ModelRpcReply::RunAiPrompts(Err(ModelRpcError::custom(
					"AI prompts are not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::RunUserResponse { res_tx, .. } => {
				res_tx.send(ModelRpcReply::RunUserResponse(Err(ModelRpcError::custom(
					"user responses are not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::AgentListVisible { res_tx, .. } => {
				res_tx.send(ModelRpcReply::AgentListVisible(Err(ModelRpcError::custom(
					"agent listing is not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::AgentGetVisible { res_tx, .. } => {
				res_tx.send(ModelRpcReply::AgentGetVisible(Err(ModelRpcError::custom(
					"agent reads are not supported by the TUI test stub",
				))));
			}
			ModelRpcCmd::AgentUpdateMainTmpl { res_tx, .. } => {
				res_tx.send(ModelRpcReply::AgentUpdateMainTmpl(Err(ModelRpcError::custom(
					"agent template updates are not supported by the TUI test stub",
				))));
			}
		}
	}
}

fn workspace_model(space_id: Option<Id>) -> core::result::Result<(&'static ModelManager, Id), ModelRpcError> {
	let space_id = space_id.ok_or_else(|| ModelRpcError::custom("scoped operations require an attached workspace"))?;
	Ok((get_model_manager().map_err(map_model_err)?, space_id))
}

fn map_model_err(err: impl std::fmt::Display) -> ModelRpcError {
	ModelRpcError::custom(err.to_string())
}

// endregion: --- Support

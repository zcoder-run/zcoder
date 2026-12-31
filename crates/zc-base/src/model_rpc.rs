use crate::model::{AgentBmc, AixcBmc, BenchBmc, Id, ListSpaceOptions, ModelManager, RunBmc, SpaceBmc, get_model_manager};
use zc_router::{
	ModelRpcCmd, ModelRpcCmdRx, ModelRpcError, ModelRpcReply, ModelRpcResult, RunRawResponse, WorkspaceCatalogEntry,
};

// region:    --- Model RPC Handler

/// Runs the model RPC handler loop, serving the read requests that the router forwards
/// by reading Core state.
pub async fn run_model_rpc_handler(mut model_rpc_cmd_rx: ModelRpcCmdRx) {
	while let Ok(cmd) = model_rpc_cmd_rx.recv().await {
		handle_model_rpc_cmd(cmd).await;
	}
}

// endregion: --- Model RPC Handler

// region:    --- Support

async fn handle_model_rpc_cmd(cmd: ModelRpcCmd) {
	match cmd {
		ModelRpcCmd::RunGet { id, res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => RunBmc::get(mm, id).await.map(Some).map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::Run(reply));
		}
		ModelRpcCmd::RunList { options, res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => RunBmc::list(mm, Some(options)).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunList(reply));
		}
		ModelRpcCmd::AirGet { id, res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => AixcBmc::get(mm, id).await.map(Some).map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::Air(reply));
		}
		ModelRpcCmd::AirList { options, res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => AixcBmc::list(mm, Some(options)).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::AirList(reply));
		}
		ModelRpcCmd::DbSize { res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => mm.db_size().await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::DbSize(reply));
		}
		ModelRpcCmd::WorkspaceCatalog { res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => load_workspace_catalog(mm).await,
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::WorkspaceCatalog(reply));
		}
		ModelRpcCmd::BenchGetDefault { space_id, res_tx } => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => BenchBmc::get_default(mm, space_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::BenchGetDefault(reply));
		}
		ModelRpcCmd::BenchListActive { space_id, res_tx } => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => BenchBmc::list_active(mm, space_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::BenchListActive(reply));
		}
		ModelRpcCmd::BenchCreateNumbered { space_id, res_tx } => {
			let reply = match workspace_model(space_id) {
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
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => RunBmc::latest_for_bench(mm, space_id, bench_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunLatestForBench(reply));
		}
		ModelRpcCmd::RunRawResponses {
			space_id,
			run_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => RunBmc::raw_responses(mm, space_id, run_id)
					.await
					.map(|responses| {
						responses
							.into_iter()
							.map(|(call_number, raw_text)| RunRawResponse { call_number, raw_text })
							.collect()
					})
					.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunRawResponses(reply));
		}
		ModelRpcCmd::AgentListVisible { space_id, res_tx } => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => AgentBmc::list_visible(mm, space_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::AgentListVisible(reply));
		}
		ModelRpcCmd::AgentGetVisible {
			space_id,
			agent_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => AgentBmc::get_visible(mm, space_id, agent_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::AgentGetVisible(reply));
		}
		ModelRpcCmd::AgentUpdateMainTmpl {
			space_id,
			agent_id,
			main_tmpl,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => AgentBmc::update_main_tmpl(mm, space_id, agent_id, main_tmpl)
					.await
					.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::AgentUpdateMainTmpl(reply));
		}
	}
}

async fn load_workspace_catalog(mm: &ModelManager) -> ModelRpcResult<Vec<WorkspaceCatalogEntry>> {
	const PAGE_SIZE: i64 = 100;
	let mut offset = 0;
	let mut entries = Vec::new();
	loop {
		let mut options = ListSpaceOptions::default().with_offset(offset).with_limit(PAGE_SIZE);
		options.order_bys = Some("id".into());
		let spaces = SpaceBmc::list(mm, Some(options)).await.map_err(map_model_err)?;
		if spaces.is_empty() {
			break;
		}
		offset += spaces.len() as i64;
		entries.extend(spaces.into_iter().map(|space| WorkspaceCatalogEntry { space, is_open: false }));
	}
	entries.sort_by(|a, b| a.space.dir.cmp(&b.space.dir));
	Ok(entries)
}

fn model_manager() -> ModelRpcResult<&'static ModelManager> {
	get_model_manager().map_err(ModelRpcError::custom)
}

fn workspace_model(space_id: Option<Id>) -> ModelRpcResult<(&'static ModelManager, Id)> {
	let space_id = space_id.ok_or_else(|| ModelRpcError::custom("scoped operations require an attached workspace"))?;
	Ok((model_manager()?, space_id))
}

fn map_model_err(err: crate::model::Error) -> ModelRpcError {
	ModelRpcError::custom(err.to_string())
}

// endregion: --- Support

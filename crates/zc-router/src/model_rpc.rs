use crate::client::RouterClient;
use crate::msg::{RouterMsg, RouterMsgData};
use derive_more::Display;
use serde::{Deserialize, Serialize};
use zc_common::MsgId;
use zc_common::event_base::{OnceRx, OnceTx, new_once};
use zc_core::model::{Agent, AgentSummary, Aixc, Bench, Id, ListAirOptions, ListRunOptions, Run, Space};

// region:    --- Types

/// Wire-safe RPC request variants without live channel handles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ModelRpcReq {
	RunGet {
		id: Id,
	},
	RunList {
		#[serde(with = "list_options_serde")]
		options: ListRunOptions,
	},
	AirGet {
		id: Id,
	},
	AirList {
		#[serde(with = "list_options_serde")]
		options: ListAirOptions,
	},
	DbSize,
	WorkspaceCatalog,
	BenchGetDefault,
	BenchListActive,
	RunLatestForBench {
		bench_id: Id,
	},
	BenchCreateNumbered,
	RunRawResponses {
		run_id: Id,
	},
	AgentListVisible,
	AgentGetVisible {
		agent_id: Id,
	},
	AgentUpdateMainTmpl {
		agent_id: Id,
		main_tmpl: String,
	},
	RunModelInfo {
		run_id: Id,
	},
	RunTabAvailability {
		run_id: Id,
	},
	RunUserPrompt {
		run_id: Id,
	},
	RunAiPrompts {
		run_id: Id,
	},
	RunUserResponse {
		run_id: Id,
	},
}

impl ModelRpcReq {
	/// Couples this request with a local single-use reply handle for Core processing.
	pub fn into_cmd(self, res_tx: OnceTx<ModelRpcReply>) -> ModelRpcCmd {
		self.into_cmd_for_space(res_tx, None)
	}

	pub(crate) fn into_cmd_for_space(self, res_tx: OnceTx<ModelRpcReply>, space_id: Option<Id>) -> ModelRpcCmd {
		match self {
			ModelRpcReq::RunGet { id } => ModelRpcCmd::RunGet { id, res_tx },
			ModelRpcReq::RunList { options } => ModelRpcCmd::RunList { options, res_tx },
			ModelRpcReq::AirGet { id } => ModelRpcCmd::AirGet { id, res_tx },
			ModelRpcReq::AirList { options } => ModelRpcCmd::AirList { options, res_tx },
			ModelRpcReq::DbSize => ModelRpcCmd::DbSize { res_tx },
			ModelRpcReq::WorkspaceCatalog => ModelRpcCmd::WorkspaceCatalog { res_tx },
			ModelRpcReq::BenchGetDefault => ModelRpcCmd::BenchGetDefault { space_id, res_tx },
			ModelRpcReq::BenchListActive => ModelRpcCmd::BenchListActive { space_id, res_tx },
			ModelRpcReq::RunLatestForBench { bench_id } => ModelRpcCmd::RunLatestForBench {
				space_id,
				bench_id,
				res_tx,
			},
			ModelRpcReq::BenchCreateNumbered => ModelRpcCmd::BenchCreateNumbered { space_id, res_tx },
			ModelRpcReq::RunRawResponses { run_id } => ModelRpcCmd::RunRawResponses {
				space_id,
				run_id,
				res_tx,
			},
			ModelRpcReq::AgentListVisible => ModelRpcCmd::AgentListVisible { space_id, res_tx },
			ModelRpcReq::AgentGetVisible { agent_id } => ModelRpcCmd::AgentGetVisible {
				space_id,
				agent_id,
				res_tx,
			},
			ModelRpcReq::AgentUpdateMainTmpl { agent_id, main_tmpl } => ModelRpcCmd::AgentUpdateMainTmpl {
				space_id,
				agent_id,
				main_tmpl,
				res_tx,
			},
			ModelRpcReq::RunModelInfo { run_id } => ModelRpcCmd::RunModelInfo {
				space_id,
				run_id,
				res_tx,
			},
			ModelRpcReq::RunTabAvailability { run_id } => ModelRpcCmd::RunTabAvailability {
				space_id,
				run_id,
				res_tx,
			},
			ModelRpcReq::RunUserPrompt { run_id } => ModelRpcCmd::RunUserPrompt {
				space_id,
				run_id,
				res_tx,
			},
			ModelRpcReq::RunAiPrompts { run_id } => ModelRpcCmd::RunAiPrompts {
				space_id,
				run_id,
				res_tx,
			},
			ModelRpcReq::RunUserResponse { run_id } => ModelRpcCmd::RunUserResponse {
				space_id,
				run_id,
				res_tx,
			},
		}
	}
}

/// RPC-style commands directed at Core model operations.
///
/// Each command carries a single-use `res_tx` reply handle. The router completes
/// it after the read, so the caller awaits the matching `res_rx` without a
/// reverse channel or a correlation map. The handle is a live in-process value,
/// so this form stays behind the client facade below, which is the seam where a
/// serialization-friendly correlated reply can replace it at the wire boundary.
#[derive(Debug)]
pub enum ModelRpcCmd {
	// -- Run
	RunGet {
		id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	RunList {
		options: ListRunOptions,
		res_tx: OnceTx<ModelRpcReply>,
	},

	// -- Air
	AirGet {
		id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	AirList {
		options: ListAirOptions,
		res_tx: OnceTx<ModelRpcReply>,
	},

	// -- Db
	DbSize {
		res_tx: OnceTx<ModelRpcReply>,
	},

	WorkspaceCatalog {
		res_tx: OnceTx<ModelRpcReply>,
	},

	BenchGetDefault {
		space_id: Option<Id>,
		res_tx: OnceTx<ModelRpcReply>,
	},

	BenchListActive {
		space_id: Option<Id>,
		res_tx: OnceTx<ModelRpcReply>,
	},

	RunLatestForBench {
		space_id: Option<Id>,
		bench_id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	BenchCreateNumbered {
		space_id: Option<Id>,
		res_tx: OnceTx<ModelRpcReply>,
	},

	RunRawResponses {
		space_id: Option<Id>,
		run_id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	AgentListVisible {
		space_id: Option<Id>,
		res_tx: OnceTx<ModelRpcReply>,
	},

	AgentGetVisible {
		space_id: Option<Id>,
		agent_id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	AgentUpdateMainTmpl {
		space_id: Option<Id>,
		agent_id: Id,
		main_tmpl: String,
		res_tx: OnceTx<ModelRpcReply>,
	},

	RunModelInfo {
		space_id: Option<Id>,
		run_id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	RunTabAvailability {
		space_id: Option<Id>,
		run_id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	RunUserPrompt {
		space_id: Option<Id>,
		run_id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	RunAiPrompts {
		space_id: Option<Id>,
		run_id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},

	RunUserResponse {
		space_id: Option<Id>,
		run_id: Id,
		res_tx: OnceTx<ModelRpcReply>,
	},
}

/// Reply payload returned for a [`ModelRpcCmd`].
///
/// Errors travel inside the variant, so a failed read surfaces its cause
/// instead of only a dropped channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum ModelRpcReply {
	Run(ModelRpcResult<Option<Run>>),
	RunList(ModelRpcResult<Vec<Run>>),
	Air(ModelRpcResult<Option<Aixc>>),
	AirList(ModelRpcResult<Vec<Aixc>>),
	DbSize(ModelRpcResult<i64>),
	WorkspaceCatalog(ModelRpcResult<Vec<WorkspaceCatalogEntry>>),
	BenchGetDefault(ModelRpcResult<Bench>),
	BenchListActive(ModelRpcResult<Vec<Bench>>),
	RunLatestForBench(ModelRpcResult<Option<Run>>),
	PromptAccepted(ModelRpcResult<Id>),
	BenchCreateNumbered(ModelRpcResult<Bench>),
	RunRawResponses(ModelRpcResult<Vec<RunRawResponse>>),
	AgentListVisible(ModelRpcResult<Vec<AgentSummary>>),
	AgentGetVisible(ModelRpcResult<Option<Agent>>),
	AgentUpdateMainTmpl(ModelRpcResult<Option<Agent>>),
	RunModelInfo(ModelRpcResult<Option<RunModelInfo>>),
	RunTabAvailability(ModelRpcResult<Option<RunTabAvailability>>),
	RunUserPrompt(ModelRpcResult<Option<String>>),
	RunAiPrompts(ModelRpcResult<Vec<RunAiPrompt>>),
	RunUserResponse(ModelRpcResult<Option<String>>),
}

/// Candidate availability based on stored references, not decoded tab content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunTabAvailability {
	pub user_prompt: bool,
	pub ai_prompt: bool,

	#[serde(rename = "ai_response")]
	pub ai_raw_response: bool,

	#[serde(rename = "user_response")]
	pub ai_user_response: bool,
	pub finished: bool,
}

/// One stored application chat request, retaining its original call number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunAiPrompt {
	pub call_number: i64,
	pub messages: Vec<RunAiPromptMessage>,
	pub request_fields: Vec<RunAiPromptField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunAiPromptMessage {
	pub role: String,
	pub text: Option<String>,

	/// Complete message content, including parts that have no plain-text representation.
	pub content_json: String,
	pub message_fields: Vec<RunAiPromptField>,
}

/// JSON strings retain arbitrary field values without requiring a self-describing wire format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunAiPromptField {
	pub name: String,
	pub value_json: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunModelInfo {
	pub resolved_model: Option<String>,
	pub response_model: Option<String>,
	pub rates: Option<RunModelRates>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RunModelRates {
	pub input_per_million: f64,
	pub output_per_million: f64,
}

/// Raw model response text and its original call sequence within a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRawResponse {
	pub call_number: i64,
	pub raw_text: String,
}

/// A persisted workspace and its attachment status at the time of the reply.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceCatalogEntry {
	pub space: Space,
	pub is_open: bool,
}

/// Error carried by a [`ModelRpcReply`] variant.
#[derive(Debug, Clone, Display, Serialize, Deserialize)]
#[display("{message}")]
pub struct ModelRpcError {
	message: String,
}

/// Result type for model RPC replies.
pub type ModelRpcResult<T> = core::result::Result<T, ModelRpcError>;

// endregion: --- Types

// region:    --- Model RPC Command Channel

/// Channel carrying model RPC commands from the router to the `zc-base` handler.
pub type ModelRpcCmdTx = zc_common::event_base::MpscTx<ModelRpcCmd>;
pub type ModelRpcCmdRx = zc_common::event_base::MpscRx<ModelRpcCmd>;

/// Creates the bounded `ModelRpcCmd` channel used to forward model RPC commands to a handler.
pub fn new_model_rpc_cmd_channel() -> (ModelRpcCmdTx, ModelRpcCmdRx) {
	let (tx, rx) = zc_common::event_base::new_mpsc_bounded_default("model_rpc_cmd_channel")
		.expect("model rpc cmd channel capacity is non-zero");
	(tx, rx)
}

// endregion: --- Model RPC Command Channel

// region:    --- Client Facade

/// Requests a run by id through the router client and awaits the single-use reply.
pub async fn run_get(client: &RouterClient, id: Id) -> ModelRpcResult<Option<Run>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_get");
	let req = ModelRpcReq::RunGet { id };
	match request(client, req, res_tx, res_rx).await? {
		ModelRpcReply::Run(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_get")),
	}
}

/// Requests a run list through the router client and awaits the single-use reply.
pub async fn run_list(client: &RouterClient, options: ListRunOptions) -> ModelRpcResult<Vec<Run>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_list");
	let req = ModelRpcReq::RunList { options };
	match request(client, req, res_tx, res_rx).await? {
		ModelRpcReply::RunList(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_list")),
	}
}

/// Requests an air by id through the router client and awaits the single-use reply.
pub async fn aixc_get(client: &RouterClient, id: Id) -> ModelRpcResult<Option<Aixc>> {
	let (res_tx, res_rx) = new_once("model_rpc_aixc_get");
	let req = ModelRpcReq::AirGet { id };
	match request(client, req, res_tx, res_rx).await? {
		ModelRpcReply::Air(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for air_get")),
	}
}

/// Requests an air list through the router client and awaits the single-use reply.
pub async fn air_list(client: &RouterClient, options: ListAirOptions) -> ModelRpcResult<Vec<Aixc>> {
	let (res_tx, res_rx) = new_once("model_rpc_air_list");
	let req = ModelRpcReq::AirList { options };
	match request(client, req, res_tx, res_rx).await? {
		ModelRpcReply::AirList(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for air_list")),
	}
}

/// Requests the database size in bytes through the router client and awaits the single-use reply.
pub async fn db_size(client: &RouterClient) -> ModelRpcResult<i64> {
	let (res_tx, res_rx) = new_once("model_rpc_db_size");
	let req = ModelRpcReq::DbSize;
	match request(client, req, res_tx, res_rx).await? {
		ModelRpcReply::DbSize(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for db_size")),
	}
}

/// Lists known workspaces, open first and ordered by directory within each group.
pub async fn workspace_catalog(client: &RouterClient) -> ModelRpcResult<Vec<WorkspaceCatalogEntry>> {
	let (res_tx, res_rx) = new_once("model_rpc_workspace_catalog");
	match request(client, ModelRpcReq::WorkspaceCatalog, res_tx, res_rx).await? {
		ModelRpcReply::WorkspaceCatalog(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for workspace_catalog")),
	}
}

/// Gets the active default for the workspace assigned to this connection.
pub async fn bench_get_default(client: &RouterClient) -> ModelRpcResult<Bench> {
	let (res_tx, res_rx) = new_once("model_rpc_bench_get_default");
	match request(client, ModelRpcReq::BenchGetDefault, res_tx, res_rx).await? {
		ModelRpcReply::BenchGetDefault(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for bench_get_default")),
	}
}

/// Lists active benches for the workspace assigned to this connection.
pub async fn bench_list_active(client: &RouterClient) -> ModelRpcResult<Vec<Bench>> {
	let (res_tx, res_rx) = new_once("model_rpc_bench_list_active");
	match request(client, ModelRpcReq::BenchListActive, res_tx, res_rx).await? {
		ModelRpcReply::BenchListActive(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for bench_list_active")),
	}
}

/// Creates a numbered bench in the workspace assigned to this connection.
pub async fn bench_create_numbered(client: &RouterClient) -> ModelRpcResult<Bench> {
	let (res_tx, res_rx) = new_once("model_rpc_bench_create_numbered");
	match request(client, ModelRpcReq::BenchCreateNumbered, res_tx, res_rx).await? {
		ModelRpcReply::BenchCreateNumbered(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for bench_create_numbered")),
	}
}

/// Reads the newest run in a bench within the workspace assigned to this connection.
pub async fn run_latest_for_bench(client: &RouterClient, bench_id: Id) -> ModelRpcResult<Option<Run>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_latest_for_bench");
	match request(client, ModelRpcReq::RunLatestForBench { bench_id }, res_tx, res_rx).await? {
		ModelRpcReply::RunLatestForBench(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_latest_for_bench")),
	}
}

/// Reads the model names and rates for a run in the attached workspace.
pub async fn run_model_info(client: &RouterClient, run_id: Id) -> ModelRpcResult<Option<RunModelInfo>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_model_info");
	match request(client, ModelRpcReq::RunModelInfo { run_id }, res_tx, res_rx).await? {
		ModelRpcReply::RunModelInfo(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_model_info")),
	}
}

/// Reads raw responses in call order for a run in the attached workspace.
pub async fn run_raw_responses(client: &RouterClient, run_id: Id) -> ModelRpcResult<Vec<RunRawResponse>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_raw_responses");
	match request(client, ModelRpcReq::RunRawResponses { run_id }, res_tx, res_rx).await? {
		ModelRpcReply::RunRawResponses(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_raw_responses")),
	}
}

/// Reads tab availability hints for a run in the attached workspace.
pub async fn run_tab_availability(client: &RouterClient, run_id: Id) -> ModelRpcResult<Option<RunTabAvailability>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_tab_availability");
	match request(client, ModelRpcReq::RunTabAvailability { run_id }, res_tx, res_rx).await? {
		ModelRpcReply::RunTabAvailability(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_tab_availability")),
	}
}

/// Reads the original user prompt for a run in the attached workspace.
pub async fn run_user_prompt(client: &RouterClient, run_id: Id) -> ModelRpcResult<Option<String>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_user_prompt");
	match request(client, ModelRpcReq::RunUserPrompt { run_id }, res_tx, res_rx).await? {
		ModelRpcReply::RunUserPrompt(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_user_prompt")),
	}
}

/// Reads stored application chat requests in call order for a run in the attached workspace.
pub async fn run_ai_prompts(client: &RouterClient, run_id: Id) -> ModelRpcResult<Vec<RunAiPrompt>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_ai_prompts");
	match request(client, ModelRpcReq::RunAiPrompts { run_id }, res_tx, res_rx).await? {
		ModelRpcReply::RunAiPrompts(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_ai_prompts")),
	}
}

/// Reads the processed user response for a run in the attached workspace.
pub async fn run_user_response(client: &RouterClient, run_id: Id) -> ModelRpcResult<Option<String>> {
	let (res_tx, res_rx) = new_once("model_rpc_run_user_response");
	match request(client, ModelRpcReq::RunUserResponse { run_id }, res_tx, res_rx).await? {
		ModelRpcReply::RunUserResponse(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for run_user_response")),
	}
}

/// Lists global and workspace agents without loading their templates.
pub async fn agent_list_visible(client: &RouterClient) -> ModelRpcResult<Vec<AgentSummary>> {
	let (res_tx, res_rx) = new_once("model_rpc_agent_list_visible");
	match request(client, ModelRpcReq::AgentListVisible, res_tx, res_rx).await? {
		ModelRpcReply::AgentListVisible(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for agent_list_visible")),
	}
}

/// Reads an agent and its template. Missing or out-of-scope agents return `None`.
pub async fn agent_get_visible(client: &RouterClient, agent_id: Id) -> ModelRpcResult<Option<Agent>> {
	let (res_tx, res_rx) = new_once("model_rpc_agent_get_visible");
	let req = ModelRpcReq::AgentGetVisible { agent_id };
	match request(client, req, res_tx, res_rx).await? {
		ModelRpcReply::AgentGetVisible(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for agent_get_visible")),
	}
}

/// Saves a visible agent's template and returns the persisted row.
/// Blank input clears the template. Missing or out-of-scope agents return `None`.
pub async fn agent_update_main_tmpl(
	client: &RouterClient,
	agent_id: Id,
	main_tmpl: impl Into<String>,
) -> ModelRpcResult<Option<Agent>> {
	let (res_tx, res_rx) = new_once("model_rpc_agent_update_main_tmpl");
	let req = ModelRpcReq::AgentUpdateMainTmpl {
		agent_id,
		main_tmpl: main_tmpl.into(),
	};
	match request(client, req, res_tx, res_rx).await? {
		ModelRpcReply::AgentUpdateMainTmpl(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for agent_update_main_tmpl")),
	}
}

/// Submits a prompt and returns its ID after the executor creates the run.
pub async fn submit_prompt(client: &RouterClient, cmd: crate::ExecCmd) -> ModelRpcResult<Id> {
	let (res_tx, res_rx) = new_once("exec_submit_prompt");
	match request_data(client, RouterMsgData::Exec(cmd), res_tx, res_rx).await? {
		ModelRpcReply::PromptAccepted(reply) => reply,
		_ => Err(ModelRpcError::custom("unexpected reply for submit_prompt")),
	}
}

// endregion: --- Client Facade

// region:    --- Custom

impl ModelRpcError {
	pub fn custom(message: impl Into<String>) -> Self {
		Self {
			message: message.into(),
		}
	}
}

// endregion: --- Custom

// region:    --- ListOptions Serde

mod list_options_serde {
	use super::ListRunOptions;
	use serde::{Deserialize, Deserializer, Serialize, Serializer};

	#[derive(Serialize, Deserialize)]
	struct ListOptionsDef {
		offset: Option<i64>,
		limit: Option<i64>,
		order_bys: Option<String>,
	}

	fn order_bys_to_string(ob_debug: &str) -> Option<String> {
		let mut parts = Vec::new();
		let mut rest = ob_debug;
		while let Some(start_quote) = rest.find('"') {
			let after_start = &rest[start_quote + 1..];
			let Some(end_quote) = after_start.find('"') else { break };
			let col = &after_start[..end_quote];
			let after_end = &after_start[end_quote + 1..];

			let next_delim = after_end.find(['}', ')', '"']).unwrap_or(after_end.len());
			let segment = &after_end[..next_delim];
			let dir = if segment.contains("Desc") || segment.contains("desc") {
				"desc"
			} else {
				"asc"
			};
			parts.push(format!("{col} {dir}"));
			rest = &after_end[next_delim..];
		}
		if parts.is_empty() { None } else { Some(parts.join(", ")) }
	}

	pub fn serialize<S>(options: &ListRunOptions, serializer: S) -> Result<S::Ok, S::Error>
	where
		S: Serializer,
	{
		let def = ListOptionsDef {
			offset: options.offset,
			limit: options.limit,
			order_bys: options
				.order_bys
				.as_ref()
				.and_then(|ob| order_bys_to_string(&format!("{ob:?}"))),
		};
		def.serialize(serializer)
	}

	pub fn deserialize<'de, D>(deserializer: D) -> Result<ListRunOptions, D::Error>
	where
		D: Deserializer<'de>,
	{
		let def = ListOptionsDef::deserialize(deserializer)?;
		let options = ListRunOptions {
			offset: def.offset,
			limit: def.limit,
			order_bys: def.order_bys.map(|order_bys| order_bys.as_str().into()),
		};
		Ok(options)
	}
}

// endregion: --- ListOptions Serde

// region:    --- Support

struct PendingRequest<'a> {
	client: &'a RouterClient,
	msg_id: MsgId,
}

impl Drop for PendingRequest<'_> {
	fn drop(&mut self) {
		self.client.remove_pending(self.msg_id);
	}
}

/// Sends a model RPC request and awaits its correlated reply.
async fn request(
	client: &RouterClient,
	req: ModelRpcReq,
	res_tx: OnceTx<ModelRpcReply>,
	res_rx: OnceRx<ModelRpcReply>,
) -> ModelRpcResult<ModelRpcReply> {
	request_data(client, RouterMsgData::ModelRpcReq(req), res_tx, res_rx).await
}

async fn request_data(
	client: &RouterClient,
	data: RouterMsgData,
	res_tx: OnceTx<ModelRpcReply>,
	res_rx: OnceRx<ModelRpcReply>,
) -> ModelRpcResult<ModelRpcReply> {
	let msg = RouterMsg::new(data);
	let msg_id = msg.msg_id;
	client.register_pending(msg_id, res_tx)?;
	let _pending = PendingRequest { client, msg_id };

	if let Err(err) = client.send(msg).await {
		return Err(ModelRpcError::custom(err.to_string()));
	}
	res_rx.recv().await.map_err(|err| ModelRpcError::custom(err.to_string()))
}

// endregion: --- Support

// region:    --- Error Boilerplate

impl std::error::Error for ModelRpcError {}

// endregion: --- Error Boilerplate

// region:    --- Tests

#[cfg(test)]
#[path = "model_rpc_tests.rs"]
mod tests;

// endregion: --- Tests

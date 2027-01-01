// region:    --- Modules

mod error;

pub use error::{Error, Result};

pub mod app_control;
pub mod client;
pub mod client_filter;
pub mod client_info;
pub mod exec;
pub mod exec_event;
pub mod model_change;
pub mod model_rpc;
pub mod msg;
pub mod router;
#[cfg(feature = "server")]
pub mod server;
pub mod space_resolver;
pub mod transport;

pub use app_control::{
	AppActivateReq, AppDeadline, AppLaunchContext, AppOpenReq, AppOpenResult, ClientRole, LinuxLaunchContext,
};
pub use client::RouterClient;
#[cfg(feature = "client")]
pub use client::WorkspaceCatalogChanges;
pub use client_filter::client_filter;
pub use client_info::{ClientInfo, ClientKind};
pub use exec::{ExecCmd, ExecCmdRx, ExecCmdTx, ExecReq, ExecReqRx, ExecReqTx};
pub use exec_event::{ExecEvent, ExecEventRx, ExecEventTx, new_exec_event_channel};
pub use model_change::{ModelChangeEvent, ModelChangeRx, ModelChangeTx, new_model_change_channel};
pub use model_rpc::{
	ModelRpcCmd, ModelRpcCmdRx, ModelRpcCmdTx, ModelRpcError, ModelRpcReply, ModelRpcReq, ModelRpcResult,
	RunAiPrompt, RunAiPromptField, RunAiPromptMessage, RunModelInfo, RunModelRates, RunRawResponse, RunTabAvailability,
	WorkspaceCatalogEntry, agent_get_visible, agent_list_visible, agent_update_main_tmpl, air_list, aixc_get,
	bench_create_numbered, bench_get_default, bench_list_active, db_size, new_model_rpc_cmd_channel, run_ai_prompts,
	run_get, run_latest_for_bench, run_list, run_model_info, run_raw_responses, run_tab_availability, run_user_prompt,
	run_user_response, submit_prompt, workspace_catalog,
};
pub use msg::{RouterMsg, RouterMsgData, RouterMsgRx, RouterMsgTx, new_router_msg_channel};
pub use router::{route, run_router};
#[cfg(feature = "server")]
pub use server::{AppControl, AppOpenCall, ConnWatch, RouterServer};
pub use space_resolver::SpaceResolver;

// endregion: --- Modules

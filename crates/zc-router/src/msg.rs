use crate::app_control::{AppActivateReq, AppOpenReq, AppOpenResult, ClientRole};
use crate::client_info::{ClientInfo, legacy_attach_serde};
use crate::exec::ExecCmd;
use crate::exec_event::ExecEvent;
use crate::model_change::ModelChangeEvent;
use crate::model_rpc::{ModelRpcReply, ModelRpcReq};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use zc_common::MsgId;
use zc_core::model::Id;

// region:    --- Types

/// Generic envelope carrying messages between frontends (TUI, base) and Core.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouterMsg {
	pub msg_id: MsgId,
	pub space_id: Id,
	pub data: RouterMsgData,
}

/// Payload carried by a [`RouterMsg`]. The variants are intentionally not all the same semantic kind.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum RouterMsgData {
	ModelRpcReq(ModelRpcReq),
	ModelRpcRes(ModelRpcReply),
	ModelChange(ModelChangeEvent),
	Exec(ExecCmd),
	ExecEvent(ExecEvent),
	Attach(#[serde(with = "legacy_attach_serde")] ClientInfo),
	AttachOk(Id),
	AttachErr(String),
	AttachRole {
		version: u16,
		role: ClientRole,
		info: ClientInfo,
	},
	AppOpen(AppOpenReq),
	AppOpenOk(AppOpenResult),
	AppOpenErr(String),
	AppActivate(AppActivateReq),
	WorkspaceCatalogChanged,
}

// endregion: --- Types

// region:    --- RouterMsg Constructors

/// Monotonic source of `MsgId` values for messages created in this process.
static NEXT_MSG_ID: AtomicU64 = AtomicU64::new(1);

impl RouterMsg {
	/// Creates a message with a fresh [`MsgId`] and the single-workspace stub `space_id`.
	pub fn new(data: RouterMsgData) -> Self {
		let msg_id = MsgId::new(NEXT_MSG_ID.fetch_add(1, Ordering::Relaxed));
		Self {
			msg_id,
			space_id: Id::default(),
			data,
		}
	}
}

// endregion: --- RouterMsg Constructors

// region:    --- RouterMsg Channels

pub type RouterMsgTx = zc_common::event_base::MpscTx<RouterMsg>;
pub type RouterMsgRx = zc_common::event_base::MpscRx<RouterMsg>;

/// Creates the bounded `RouterMsg` channel used between frontends and the router.
pub fn new_router_msg_channel() -> (RouterMsgTx, RouterMsgRx) {
	let (tx, rx) = zc_common::event_base::new_mpsc_bounded_default("router_msg_channel")
		.expect("core msg channel capacity is non-zero");
	(tx, rx)
}

// endregion: --- RouterMsg Channels

// region:    --- Tests

#[cfg(test)]
#[path = "msg_tests.rs"]
mod tests;

// endregion: --- Tests

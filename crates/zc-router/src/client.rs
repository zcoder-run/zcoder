#[cfg(feature = "client")]
use crate::app_control::{AppActivateReq, AppOpenReq, AppOpenResult, ClientRole, ROUTER_ROLE_VERSION};
#[cfg(feature = "client")]
use crate::client_info::{ClientInfo, ClientKind};
#[cfg(feature = "client")]
use crate::error::Error;
use crate::error::Result;
use crate::exec_event::ExecEventRx;
use crate::model_change::ModelChangeRx;
use crate::model_rpc::{ModelRpcError, ModelRpcReply, ModelRpcResult};
use crate::msg::{RouterMsg, RouterMsgData, RouterMsgRx, RouterMsgTx};
#[cfg(feature = "client")]
use crate::transport::{ClientConn, ClientConnSink, WireReader, WireWriter};
#[cfg(feature = "client")]
use futures_util::future::BoxFuture;
use std::collections::HashMap;
#[cfg(feature = "client")]
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
#[cfg(feature = "client")]
use std::time::Duration;
#[cfg(feature = "client")]
use tokio::net::UnixStream;
#[cfg(feature = "client")]
use tokio::sync::{mpsc, oneshot, watch};
use zc_common::MsgId;
use zc_common::event_base::OnceTx;
use zc_core::model::Id;

// region:    --- Types

/// Frontend client handle for sending messages and receiving notifications.
#[derive(Clone)]
pub struct RouterClient {
	inner: Arc<RouterClientInner>,
}

/// Coalescing catalog invalidations from an app-control connection.
#[cfg(feature = "client")]
pub struct WorkspaceCatalogChanges {
	rx: watch::Receiver<()>,
}

pub(crate) struct RouterClientInner {
	pub(crate) outbound: Outbound,
	pub(crate) space_id: Mutex<Option<Id>>,
	pub(crate) model_change_rx: Mutex<Option<ModelChangeRx>>,
	pub(crate) exec_event_rx: Mutex<Option<ExecEventRx>>,
	pub(crate) pending_replies: Arc<Mutex<Option<PendingReplyMap>>>,
	#[cfg(feature = "client")]
	app_open_pending: Option<Arc<Mutex<Option<AppOpenPendingMap>>>>,
	#[cfg(feature = "client")]
	app_activate_rx: Mutex<Option<mpsc::Receiver<AppActivateReq>>>,
	#[cfg(feature = "client")]
	workspace_catalog_changes: Mutex<Option<WorkspaceCatalogChanges>>,
}

pub(crate) enum Outbound {
	InProc(RouterMsgTx),
	#[cfg(feature = "client")]
	Uds(ClientConn),
}

type PendingReplyMap = HashMap<MsgId, OnceTx<ModelRpcReply>>;

#[cfg(feature = "client")]
type AppOpenReply = core::result::Result<AppOpenResult, String>;
#[cfg(feature = "client")]
type AppOpenPendingMap = HashMap<MsgId, oneshot::Sender<AppOpenReply>>;

impl std::fmt::Debug for RouterClient {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("RouterClient").finish_non_exhaustive()
	}
}

// endregion: --- Types

// region:    --- Constructors & Transport

impl RouterClient {
	/// Creates an in-process router client from the send half and the two event receivers.
	pub fn in_proc(
		router_msg_tx: RouterMsgTx,
		model_change_rx: ModelChangeRx,
		exec_event_rx: ExecEventRx,
		reply_rx: RouterMsgRx,
	) -> Self {
		let client = Self {
			inner: Arc::new(RouterClientInner {
				outbound: Outbound::InProc(router_msg_tx),
				space_id: Mutex::new(None),
				model_change_rx: Mutex::new(Some(model_change_rx)),
				exec_event_rx: Mutex::new(Some(exec_event_rx)),
				pending_replies: Arc::new(Mutex::new(Some(HashMap::new()))),
				#[cfg(feature = "client")]
				app_open_pending: None,
				#[cfg(feature = "client")]
				app_activate_rx: Mutex::new(None),
				#[cfg(feature = "client")]
				workspace_catalog_changes: Mutex::new(None),
			}),
		};
		tokio::spawn(Self::run_reply_loop(Arc::downgrade(&client.inner), reply_rx));
		client
	}

	/// Connects to a base server over a Unix domain socket, performs the attach
	/// handshake, and returns a client handle ready to send and receive.
	#[cfg(feature = "client")]
	pub async fn uds(socket_path: impl AsRef<Path>, client_info: ClientInfo) -> Result<Self> {
		Self::uds_with_role(socket_path, client_info, ClientRole::Workspace).await
	}

	/// Attaches a workspace client, registers GUI control, or opens a transient launcher connection.
	#[cfg(feature = "client")]
	pub async fn uds_with_role(
		socket_path: impl AsRef<Path>,
		client_info: ClientInfo,
		role: ClientRole,
	) -> Result<Self> {
		let stream = UnixStream::connect(socket_path.as_ref()).await?;
		let (reader, writer) = stream.into_split();
		let mut reader = WireReader::<_, RouterMsg>::new(reader);
		let mut writer = WireWriter::<_, RouterMsg>::new(writer);

		// -- Inline attach handshake before the reader task starts.
		let legacy = role == ClientRole::Workspace && client_info.kind == ClientKind::Tui;
		let attach_data = if legacy {
			RouterMsgData::Attach(client_info)
		} else {
			RouterMsgData::AttachRole {
				version: ROUTER_ROLE_VERSION,
				role,
				info: client_info,
			}
		};
		let attach_msg = RouterMsg::new(attach_data);
		let attach_msg_id = attach_msg.msg_id;
		let exchange = async {
			writer.write_frame(&attach_msg).await?;
			reader.read_frame().await
		};
		let reply = match tokio::time::timeout(Duration::from_secs(5), exchange).await {
			Ok(Ok(Some(reply))) => reply,
			Ok(Err(err)) if legacy => return Err(err),
			Ok(Ok(None)) if legacy => return Err("connection closed during attach".into()),
			_ if legacy => return Err("workspace attach timed out".into()),
			_ => return Err("role-aware attach failed; check that the client and zc base versions match".into()),
		};

		let space_id = match reply.data {
			RouterMsgData::AttachOk(id) if reply.msg_id == attach_msg_id => id,
			RouterMsgData::AttachErr(err) if reply.msg_id == attach_msg_id => return Err(Error::custom(err)),
			_ if legacy => return Err(Error::custom("unexpected response during attach")),
			_ => {
				return Err(
					"unexpected role-aware attach reply; check that the client and zc base versions match".into(),
				);
			}
		};

		// -- Local event channels for the client facade.
		let pending_replies = Arc::new(Mutex::new(Some(HashMap::new())));
		let app_open_pending = (role == ClientRole::Launcher).then(|| Arc::new(Mutex::new(Some(HashMap::new()))));
		let (app_activate_tx, app_activate_rx) = if role == ClientRole::AppControl {
			let (tx, rx) = mpsc::channel(32);
			(Some(tx), Some(rx))
		} else {
			(None, None)
		};
		let (catalog_tx, workspace_catalog_changes) = if role == ClientRole::AppControl {
			let (tx, rx) = watch::channel(());
			(Some(tx), Some(WorkspaceCatalogChanges { rx }))
		} else {
			(None, None)
		};
		let (model_tx, model_rx, exec_tx, exec_rx) = if role == ClientRole::Workspace {
			let (model_tx, model_rx) = crate::model_change::new_model_change_channel();
			let (exec_tx, exec_rx) = crate::exec_event::new_exec_event_channel();

			let (model_fwd_tx, mut model_fwd_rx) = mpsc::unbounded_channel::<RouterMsg>();
			tokio::spawn(async move {
				while let Some(msg) = model_fwd_rx.recv().await {
					if model_tx.send(msg).await.is_err() {
						break;
					}
				}
			});

			let (exec_fwd_tx, mut exec_fwd_rx) = mpsc::unbounded_channel::<RouterMsg>();
			tokio::spawn(async move {
				while let Some(msg) = exec_fwd_rx.recv().await {
					if exec_tx.send(msg).await.is_err() {
						break;
					}
				}
			});
			(Some(model_fwd_tx), Some(model_rx), Some(exec_fwd_tx), Some(exec_rx))
		} else {
			(None, None, None, None)
		};
		let sink = Arc::new(UdsSink {
			pending_replies: pending_replies.clone(),
			model_tx,
			exec_tx,
			app_open_pending: app_open_pending.clone(),
			app_activate_tx,
			catalog_tx,
		});
		let inner = Arc::new(RouterClientInner {
			outbound: Outbound::Uds(ClientConn::from_halves("router_client_uds", reader, writer, sink)),
			space_id: Mutex::new((role == ClientRole::Workspace).then_some(space_id)),
			model_change_rx: Mutex::new(model_rx),
			exec_event_rx: Mutex::new(exec_rx),
			pending_replies,
			app_open_pending,
			app_activate_rx: Mutex::new(app_activate_rx),
			workspace_catalog_changes: Mutex::new(workspace_catalog_changes),
		});

		Ok(Self { inner })
	}

	/// Sends a launcher request and waits for its correlated acceptance within the request deadline.
	#[cfg(feature = "client")]
	pub async fn app_open(&self, req: AppOpenReq) -> Result<AppOpenResult> {
		let wait = req.validate()?;
		let pending = self
			.inner
			.app_open_pending
			.as_deref()
			.ok_or("app open requires a launcher connection")?;
		let msg = RouterMsg::new(RouterMsgData::AppOpen(req));
		let msg_id = msg.msg_id;
		let (tx, rx) = oneshot::channel();
		{
			let mut pending = pending.lock().unwrap_or_else(|err| err.into_inner());
			let map = pending.as_mut().ok_or("app open reply channel is closed")?;
			let std::collections::hash_map::Entry::Vacant(entry) = map.entry(msg_id) else {
				return Err("duplicate pending app open message id".into());
			};
			entry.insert(tx);
		}
		let _pending = PendingAppOpen { pending, msg_id };
		let deadline = tokio::time::Instant::now() + wait;
		tokio::time::timeout_at(deadline, self.send(msg))
			.await
			.map_err(|_| Error::custom("app open request expired"))??;
		tokio::time::timeout_at(deadline, rx)
			.await
			.map_err(|_| Error::custom("app open request expired"))?
			.map_err(|_| Error::custom("app open reply channel is closed"))?
			.map_err(Error::custom)
	}

	/// Takes the activation receiver once, on an app-control connection.
	#[cfg(feature = "client")]
	pub fn take_app_activate_rx(&self) -> Option<mpsc::Receiver<AppActivateReq>> {
		self.inner.app_activate_rx.lock().ok()?.take()
	}

	/// Takes the catalog subscription once. Take it before querying the initial snapshot.
	#[cfg(feature = "client")]
	pub fn take_workspace_catalog_changes(&self) -> Option<WorkspaceCatalogChanges> {
		self.inner.workspace_catalog_changes.lock().ok()?.take()
	}

	async fn run_reply_loop(inner: Weak<RouterClientInner>, mut reply_rx: RouterMsgRx) {
		while let Ok(msg) = reply_rx.recv().await {
			let Some(inner) = inner.upgrade() else {
				return;
			};
			match msg.data {
				RouterMsgData::ModelRpcRes(reply) => {
					Self { inner }.complete_pending(msg.msg_id, reply);
				}
				_ => tracing::warn!("unexpected message on model RPC reply channel"),
			}
		}
		if let Some(inner) = inner.upgrade() {
			let pending = inner.pending_replies.lock().unwrap_or_else(|err| err.into_inner()).take();
			drop(pending);
		}
	}

	/// Sends a router message asynchronously.
	pub async fn send(&self, mut msg: RouterMsg) -> Result<()> {
		if msg.space_id == Id::default()
			&& let Some(space_id) = self.space_id()
		{
			msg.space_id = space_id;
		}
		match &self.inner.outbound {
			Outbound::InProc(tx) => tx.send(msg).await.map_err(Into::into),
			#[cfg(feature = "client")]
			Outbound::Uds(conn) => conn.send(msg).await,
		}
	}

	/// Returns a reference to the inner router message sender if in-process.
	pub fn router_msg_tx(&self) -> Option<&RouterMsgTx> {
		match &self.inner.outbound {
			Outbound::InProc(tx) => Some(tx),
			#[cfg(feature = "client")]
			Outbound::Uds(_) => None,
		}
	}

	/// Returns the workspace id assigned to this client, if any.
	pub fn space_id(&self) -> Option<Id> {
		*self.inner.space_id.lock().unwrap_or_else(|err| err.into_inner())
	}

	/// Takes the model change receiver if it has not been taken yet.
	pub fn take_model_change_rx(&self) -> Option<ModelChangeRx> {
		self.inner.model_change_rx.lock().ok().and_then(|mut guard| guard.take())
	}

	/// Takes the exec event receiver if it has not been taken yet.
	pub fn take_exec_event_rx(&self) -> Option<ExecEventRx> {
		self.inner.exec_event_rx.lock().ok().and_then(|mut guard| guard.take())
	}

	/// Returns the model change receiver if available.
	pub fn model_change_rx(&self) -> Option<ModelChangeRx> {
		self.take_model_change_rx()
	}

	/// Returns the exec event receiver if available.
	pub fn exec_event_rx(&self) -> Option<ExecEventRx> {
		self.take_exec_event_rx()
	}

	// region:    --- Pending Map

	pub(crate) fn register_pending(&self, msg_id: MsgId, res_tx: OnceTx<ModelRpcReply>) -> ModelRpcResult<()> {
		let mut pending = self.inner.pending_replies.lock().unwrap_or_else(|err| err.into_inner());
		let map = pending
			.as_mut()
			.ok_or_else(|| ModelRpcError::custom("model RPC reply channel is closed"))?;
		match map.entry(msg_id) {
			std::collections::hash_map::Entry::Vacant(entry) => {
				entry.insert(res_tx);
				Ok(())
			}
			std::collections::hash_map::Entry::Occupied(_) => {
				Err(ModelRpcError::custom("duplicate pending model RPC message id"))
			}
		}
	}

	pub(crate) fn remove_pending(&self, msg_id: MsgId) -> Option<OnceTx<ModelRpcReply>> {
		self.inner
			.pending_replies
			.lock()
			.unwrap_or_else(|err| err.into_inner())
			.as_mut()
			.and_then(|map| map.remove(&msg_id))
	}

	pub fn complete_pending(&self, msg_id: MsgId, reply: ModelRpcReply) {
		if let Some(res_tx) = self.remove_pending(msg_id) {
			res_tx.send(reply);
		}
	}

	// endregion: --- Pending Map
}

#[cfg(feature = "client")]
struct UdsSink {
	pending_replies: Arc<Mutex<Option<PendingReplyMap>>>,
	model_tx: Option<mpsc::UnboundedSender<RouterMsg>>,
	exec_tx: Option<mpsc::UnboundedSender<RouterMsg>>,
	app_open_pending: Option<Arc<Mutex<Option<AppOpenPendingMap>>>>,
	app_activate_tx: Option<mpsc::Sender<AppActivateReq>>,
	catalog_tx: Option<watch::Sender<()>>,
}

#[cfg(feature = "client")]
impl ClientConnSink for UdsSink {
	fn on_reply(&self, msg_id: MsgId, reply: ModelRpcReply) {
		let tx = self
			.pending_replies
			.lock()
			.unwrap_or_else(|err| err.into_inner())
			.as_mut()
			.and_then(|map| map.remove(&msg_id));
		if let Some(tx) = tx {
			tx.send(reply);
		}
	}

	fn on_model_change(&self, msg: RouterMsg) {
		if let Some(tx) = &self.model_tx {
			let _ = tx.send(msg);
		}
	}

	fn on_exec_event(&self, msg: RouterMsg) {
		if let Some(tx) = &self.exec_tx {
			let _ = tx.send(msg);
		}
	}

	fn on_app_open_reply(&self, msg_id: MsgId, reply: AppOpenReply) {
		if let Some(pending) = &self.app_open_pending
			&& let Some(tx) = remove_app_open_pending(pending, msg_id)
		{
			let _ = tx.send(reply);
		}
	}

	fn on_app_activate(&self, req: AppActivateReq) -> BoxFuture<'_, ()> {
		Box::pin(async move {
			if let Some(tx) = &self.app_activate_tx
				&& let Ok(wait) = req.deadline.remaining()
			{
				let _ = tokio::time::timeout(wait, tx.send(req)).await;
			}
		})
	}

	fn on_workspace_catalog_changed(&self) {
		if let Some(tx) = &self.catalog_tx {
			tx.send_replace(());
		}
	}

	fn on_closed(&self) {
		let pending = self.pending_replies.lock().unwrap_or_else(|err| err.into_inner()).take();
		drop(pending);
		if let Some(pending) = &self.app_open_pending {
			let pending = pending.lock().unwrap_or_else(|err| err.into_inner()).take();
			drop(pending);
		}
	}
}

// endregion: --- Constructors & Transport

#[cfg(feature = "client")]
/// Catalog subscription operations.
impl WorkspaceCatalogChanges {
	/// Waits for an invalidation, or returns an error when the connection closes.
	pub async fn changed(&mut self) -> ModelRpcResult<()> {
		self.rx
			.changed()
			.await
			.map_err(|_| ModelRpcError::custom("workspace catalog subscription closed"))
	}
}

// region:    --- Support

#[cfg(feature = "client")]
struct PendingAppOpen<'a> {
	pending: &'a Mutex<Option<AppOpenPendingMap>>,
	msg_id: MsgId,
}

#[cfg(feature = "client")]
impl Drop for PendingAppOpen<'_> {
	fn drop(&mut self) {
		remove_app_open_pending(self.pending, self.msg_id);
	}
}

#[cfg(feature = "client")]
fn remove_app_open_pending(
	pending: &Mutex<Option<AppOpenPendingMap>>,
	msg_id: MsgId,
) -> Option<oneshot::Sender<AppOpenReply>> {
	pending.lock().unwrap_or_else(|err| err.into_inner()).as_mut()?.remove(&msg_id)
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

// endregion: --- Tests

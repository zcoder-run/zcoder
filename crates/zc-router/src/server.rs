// region:    --- Modules

use crate::app_control::{AppActivateReq, AppOpenReq, AppOpenResult, ClientRole, ROUTER_ROLE_VERSION};
use crate::client_filter::client_filter;
use crate::client_info::{ClientInfo, ClientKind};
use crate::error::{Error, Result};
use crate::exec_event::ExecEventRx;
use crate::model_change::ModelChangeRx;
use crate::model_rpc::{ModelRpcCmdTx, ModelRpcReply, ModelRpcReq};
use crate::msg::{RouterMsg, RouterMsgData, RouterMsgTx, new_router_msg_channel};
use crate::router::{route, route_model_rpc_req};
use crate::space_resolver::SpaceResolver;
use crate::transport::{WireReader, WireWriter, is_live, unlink_if_exists};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{mpsc, oneshot, watch};
use zc_core::exec::ExecCmdTx;
use zc_core::model::Id;

// endregion: --- Modules

// region:    --- Types

/// Bound socket service that accepts frontend connections and routes them to Core.
///
/// Each connection is served by its own task: it performs the inline attach
/// exchange, then forwards every other frame to [`route`]. Base-originated
/// events fan out to every attached connection that passes `client_filter`.
pub struct RouterServer {
	listener: UnixListener,
	exec_cmd_tx: ExecCmdTx,
	model_rpc_cmd_tx: ModelRpcCmdTx,
	space_resolver: Arc<dyn SpaceResolver>,
	model_change_rx: ModelChangeRx,
	exec_event_rx: ExecEventRx,
	registry: ConnRegistry,
	conn_watch: ConnWatch,
	app_open_tx: Option<mpsc::Sender<AppOpenCall>>,
}

/// Watches the attached connection count so the binary can run its idle shutdown timer.
///
/// The exit decision stays in the binary, because a library that calls
/// `std::process::exit` cannot be tested.
#[derive(Clone)]
pub struct ConnWatch {
	rx: watch::Receiver<usize>,
}

/// Sends activations to the attached app without owning launch policy.
#[derive(Clone)]
pub struct AppControl {
	registry: ConnRegistry,
}

/// One launcher request delivered to the daemon's app-open policy.
pub struct AppOpenCall {
	pub req: AppOpenReq,
	reply_tx: oneshot::Sender<core::result::Result<AppOpenResult, String>>,
}

// endregion: --- Types

// region:    --- RouterServer

impl RouterServer {
	/// Binds the socket path, refusing when a live server already answers on it.
	///
	/// A path nobody answers on is stale and is unlinked before binding.
	pub async fn bind(
		socket_path: impl AsRef<Path>,
		exec_cmd_tx: ExecCmdTx,
		model_rpc_cmd_tx: ModelRpcCmdTx,
		space_resolver: Arc<dyn SpaceResolver>,
		model_change_rx: ModelChangeRx,
		exec_event_rx: ExecEventRx,
	) -> Result<Self> {
		let socket_path = socket_path.as_ref();
		if is_live(socket_path).await {
			return Err(Error::custom(format!(
				"a live server already owns the socket path {}",
				socket_path.display()
			)));
		}
		unlink_if_exists(socket_path)?;
		let listener = UnixListener::bind(socket_path)?;
		let (registry, conn_watch) = ConnRegistry::new();

		Ok(Self {
			listener,
			exec_cmd_tx,
			model_rpc_cmd_tx,
			space_resolver,
			model_change_rx,
			exec_event_rx,
			registry,
			conn_watch,
			app_open_tx: None,
		})
	}

	/// Returns a handle that reports the attached connection count.
	///
	/// Call this before [`RouterServer::run`], which consumes the server.
	pub fn conn_watch(&self) -> ConnWatch {
		self.conn_watch.clone()
	}

	/// Installs the bounded handoff to the daemon's app-open policy before `run`.
	pub fn enable_app_open(&mut self) -> Result<(mpsc::Receiver<AppOpenCall>, AppControl)> {
		if self.app_open_tx.is_some() {
			return Err("app open policy is already enabled".into());
		}
		let (tx, rx) = mpsc::channel(32);
		self.app_open_tx = Some(tx);
		Ok((
			rx,
			AppControl {
				registry: self.registry.clone(),
			},
		))
	}

	/// Runs the accept loop plus the two event fan-out loops.
	///
	/// Spawns one task per connection and returns only on an accept error.
	pub async fn run(self) -> Result<()> {
		let Self {
			listener,
			exec_cmd_tx,
			model_rpc_cmd_tx,
			space_resolver,
			model_change_rx,
			exec_event_rx,
			registry,
			app_open_tx,
			..
		} = self;

		// -- Fan base-originated events out to every matching connection.
		tokio::spawn(run_model_change_fanout(model_change_rx, registry.clone()));
		tokio::spawn(run_exec_event_fanout(exec_event_rx, registry.clone()));

		loop {
			let (stream, _addr) = listener.accept().await?;
			let exec_cmd_tx = exec_cmd_tx.clone();
			let model_rpc_cmd_tx = model_rpc_cmd_tx.clone();
			let space_resolver = space_resolver.clone();
			let registry = registry.clone();
			let app_open_tx = app_open_tx.clone();
			tokio::spawn(async move {
				if let Err(err) = handle_conn(
					stream,
					exec_cmd_tx,
					model_rpc_cmd_tx,
					space_resolver,
					registry,
					app_open_tx,
				)
				.await
				{
					tracing::error!("->> service connection error: {err}");
				}
			});
		}
	}
}

// endregion: --- RouterServer

// region:    --- ConnWatch

impl ConnWatch {
	/// Returns the current attached connection count.
	pub fn count(&self) -> usize {
		*self.rx.borrow()
	}

	/// Waits until no client is attached.
	pub async fn wait_for_zero(&mut self) {
		while *self.rx.borrow_and_update() != 0 {
			if self.rx.changed().await.is_err() {
				return;
			}
		}
	}

	/// Waits until at least one client is attached.
	pub async fn wait_for_nonzero(&mut self) {
		while *self.rx.borrow_and_update() == 0 {
			if self.rx.changed().await.is_err() {
				return;
			}
		}
	}
}

// endregion: --- ConnWatch

/// Delivers a workspace activation to the attached app.
impl AppControl {
	/// Returns whether a GUI control connection is ready for activation.
	pub fn is_registered(&self) -> bool {
		self.registry.app_sender().is_some()
	}

	pub async fn activate(&self, req: AppActivateReq) -> Result<()> {
		let wait = req.deadline.remaining()?;
		let tx = self.registry.app_sender().ok_or("no app-control client is attached")?;
		tokio::time::timeout(wait, tx.send(RouterMsg::new(RouterMsgData::AppActivate(req))))
			.await
			.map_err(|_| Error::custom("app activation expired"))??;
		Ok(())
	}
}

/// Completes the correlated launcher call once the daemon has made its decision.
impl AppOpenCall {
	pub fn reply(self, reply: core::result::Result<AppOpenResult, String>) {
		let _ = self.reply_tx.send(reply);
	}
}

// region:    --- Support

/// Serves one connection: inline attach exchange, then route every other frame.
async fn handle_conn(
	stream: UnixStream,
	exec_cmd_tx: ExecCmdTx,
	model_rpc_cmd_tx: ModelRpcCmdTx,
	space_resolver: Arc<dyn SpaceResolver>,
	registry: ConnRegistry,
	app_open_tx: Option<mpsc::Sender<AppOpenCall>>,
) -> Result<()> {
	let (reader, writer) = stream.into_split();
	let mut reader = WireReader::<_, RouterMsg>::new(reader);
	let mut writer = WireWriter::<_, RouterMsg>::new(writer);
	let (res_tx, mut res_rx) = new_router_msg_channel();

	// -- Single writer task, so concurrent frames cannot interleave.
	let writer_task = tokio::spawn(async move {
		while let Ok(msg) = res_rx.recv().await {
			if let Err(err) = writer.write_frame(&msg).await {
				tracing::error!("->> connection write error: {err}");
				break;
			}
		}
	});

	// -- Attach exchange, inline on the fresh connection, before any other frame is routed.
	let Some(first) = reader.read_frame().await? else {
		drop(res_tx);
		let _ = writer_task.await;
		return Ok(());
	};

	let attach = match first.data {
		RouterMsgData::Attach(_) => Err(Error::custom(
			"unversioned workspace attach is no longer supported; update the client and zc base together",
		)),
		RouterMsgData::AttachRole { version, role, info } if version == ROUTER_ROLE_VERSION => Ok((role, info)),
		RouterMsgData::AttachRole { version, .. } => Err(Error::custom(format!(
			"incompatible router protocol version {version}; zc base expects {ROUTER_ROLE_VERSION}"
		))),
		_ => {
			tracing::error!("->> first frame is not an attach, closing connection");
			drop(res_tx);
			let _ = writer_task.await;
			return Ok(());
		}
	};

	let attach = async {
		let (role, info) = attach?;
		let space_id = match role {
			ClientRole::Workspace => match space_resolver.resolve(&info).await {
				Ok(space_id) => space_id,
				Err(err) => {
					tracing::error!("->> attach failed for {}: {err}", info.space_dir);
					return Err(err);
				}
			},
			ClientRole::AppControl if info.kind != ClientKind::App => {
				return Err("app-control registration requires an App client".into());
			}
			ClientRole::AppControl | ClientRole::Launcher => Id::default(),
		};
		Ok((space_id, role, registry.register(space_id, role, info, res_tx.clone())?))
	}
	.await;

	let (space_id, role, conn_id) = match attach {
		Ok(attached) => attached,
		Err(err) => {
			let reply = RouterMsg {
				msg_id: first.msg_id,
				space_id: Id::default(),
				data: RouterMsgData::AttachErr(err.reason()),
			};
			let _ = res_tx.send(reply).await;
			drop(res_tx);
			let _ = writer_task.await;
			return Ok(());
		}
	};

	// -- Register so base-originated events can reach this connection.
	let conn_guard = ConnGuard {
		registry: registry.clone(),
		conn_id,
	};

	let ack = RouterMsg {
		msg_id: first.msg_id,
		space_id,
		data: RouterMsgData::AttachOk(space_id),
	};
	res_tx.send(ack).await?;
	let mut catalog_changes = registry.catalog_changes.subscribe();
	registry.mark_ready(conn_id);

	// -- Read loop, one routed message at a time.
	let read_loop = async {
		while let Some(mut msg) = reader.read_frame().await? {
			match (role, &msg.data) {
				(
					ClientRole::Workspace | ClientRole::AppControl,
					RouterMsgData::ModelRpcReq(ModelRpcReq::WorkspaceCatalog),
				) => {
					let registry = registry.clone();
					if let Err(err) = route_model_rpc_req(
						&model_rpc_cmd_tx,
						&res_tx,
						msg.msg_id,
						space_id,
						None,
						ModelRpcReq::WorkspaceCatalog,
						move |reply| registry.apply_open_status(reply),
					)
					.await
					{
						tracing::error!("->> workspace catalog route error: {err}");
					}
				}
				(ClientRole::Workspace, RouterMsgData::ModelRpcReq(_)) => {
					let RouterMsgData::ModelRpcReq(req) = msg.data else {
						break;
					};
					if let Err(err) = route_model_rpc_req(
						&model_rpc_cmd_tx,
						&res_tx,
						msg.msg_id,
						space_id,
						Some(space_id),
						req,
						std::convert::identity,
					)
					.await
					{
						tracing::error!("->> route error: {err}");
					}
				}
				(ClientRole::Workspace, RouterMsgData::Exec(_)) => {
					msg.space_id = space_id;
					if let Err(err) = route(&exec_cmd_tx, &model_rpc_cmd_tx, &res_tx, msg).await {
						tracing::error!("->> route error: {err}");
					}
				}
				(ClientRole::Launcher, RouterMsgData::AppOpen(_)) => {
					let RouterMsgData::AppOpen(req) = msg.data else {
						break;
					};
					let data = match dispatch_app_open(app_open_tx.as_ref(), req).await {
						Ok(result) => RouterMsgData::AppOpenOk(result),
						Err(err) => RouterMsgData::AppOpenErr(err.reason()),
					};
					res_tx
						.send(RouterMsg {
							msg_id: msg.msg_id,
							space_id,
							data,
						})
						.await?;
				}
				_ => {
					tracing::warn!("message not allowed for connection role {role:?}");
					break;
				}
			}
		}
		Ok::<(), Error>(())
	};

	let forward_catalog_changes = async {
		while catalog_changes.changed().await.is_ok() {
			let msg = RouterMsg::new(RouterMsgData::WorkspaceCatalogChanged);
			if res_tx.send(msg).await.is_err() {
				break;
			}
		}
	};

	tokio::select! {
		result = read_loop => result?,
		() = forward_catalog_changes, if role == ClientRole::AppControl => {}
	}

	// Unregister before awaiting the writer, so dropping the registry's sender closes the channel.
	drop(conn_guard);
	drop(res_tx);
	let _ = writer_task.await;

	Ok(())
}

async fn dispatch_app_open(tx: Option<&mpsc::Sender<AppOpenCall>>, req: AppOpenReq) -> Result<AppOpenResult> {
	let wait = req.validate()?;
	let tx = tx.ok_or("app open is not enabled by this daemon")?;
	let (reply_tx, reply_rx) = oneshot::channel();
	tx.try_send(AppOpenCall { req, reply_tx }).map_err(|err| match err {
		mpsc::error::TrySendError::Full(_) => Error::custom("app open queue is full"),
		mpsc::error::TrySendError::Closed(_) => Error::custom("app open policy is unavailable"),
	})?;
	tokio::time::timeout(wait, reply_rx)
		.await
		.map_err(|_| Error::custom("app open request expired"))?
		.map_err(|_| Error::custom("app open policy dropped the request"))?
		.map_err(Error::custom)
}

async fn run_model_change_fanout(mut model_change_rx: ModelChangeRx, registry: ConnRegistry) {
	while let Ok(msg) = model_change_rx.recv().await {
		if matches!(&msg.data, RouterMsgData::WorkspaceCatalogChanged) {
			registry.catalog_changes.send_replace(());
		} else {
			registry.broadcast(msg).await;
		}
	}
}

async fn run_exec_event_fanout(mut exec_event_rx: ExecEventRx, registry: ConnRegistry) {
	while let Ok(msg) = exec_event_rx.recv().await {
		registry.broadcast(msg).await;
	}
}

/// Connection identifier, unique per server run.
type ConnId = u64;

/// One attached connection: its workspace, its client info, and its response sender.
struct ConnEntry {
	space_id: Id,
	role: ClientRole,
	ready: bool,
	#[allow(dead_code)]
	client_info: ClientInfo,
	res_tx: RouterMsgTx,
}

/// Shared registry of attached connections, plus the count watch the binary reads.
#[derive(Clone)]
struct ConnRegistry {
	inner: Arc<Mutex<ConnRegistryInner>>,
	catalog_changes: watch::Sender<()>,
}

struct ConnRegistryInner {
	next_id: ConnId,
	conns: HashMap<ConnId, ConnEntry>,
	conn_count_tx: watch::Sender<usize>,
}

impl ConnRegistry {
	fn new() -> (Self, ConnWatch) {
		let (conn_count_tx, conn_count_rx) = watch::channel(0usize);
		let registry = Self {
			inner: Arc::new(Mutex::new(ConnRegistryInner {
				next_id: 1,
				conns: HashMap::new(),
				conn_count_tx,
			})),
			catalog_changes: watch::channel(()).0,
		};
		(registry, ConnWatch { rx: conn_count_rx })
	}

	fn register(&self, space_id: Id, role: ClientRole, client_info: ClientInfo, res_tx: RouterMsgTx) -> Result<ConnId> {
		let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
		if role == ClientRole::AppControl && inner.conns.values().any(|entry| entry.role == role) {
			return Err("an app-control client is already registered".into());
		}
		let conn_id = inner.next_id;
		inner.next_id += 1;
		tracing::debug!(
			"->> client attached conn_id={conn_id} space_id={space_id:?} space_dir={}",
			client_info.space_dir
		);
		inner.conns.insert(
			conn_id,
			ConnEntry {
				space_id,
				role,
				ready: false,
				client_info,
				res_tx,
			},
		);
		Ok(conn_id)
	}

	fn mark_ready(&self, conn_id: ConnId) {
		let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
		if let Some(entry) = inner.conns.get_mut(&conn_id) {
			entry.ready = true;
			let opened_space = open_space_id(entry);
			if let Some(space_id) = opened_space
				&& !inner
					.conns
					.iter()
					.any(|(&id, entry)| id != conn_id && open_space_id(entry) == Some(space_id))
			{
				self.catalog_changes.send_replace(());
			}
			let count = inner.conns.values().filter(|entry| entry.ready).count();
			inner.conn_count_tx.send_replace(count);
		}
	}

	fn app_sender(&self) -> Option<RouterMsgTx> {
		let inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
		inner
			.conns
			.values()
			.find(|entry| entry.ready && entry.role == ClientRole::AppControl)
			.map(|entry| entry.res_tx.clone())
	}

	fn remove(&self, conn_id: ConnId) {
		let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
		if let Some(entry) = inner.conns.remove(&conn_id) {
			tracing::debug!("->> client detached conn_id={conn_id}");
			if let Some(space_id) = open_space_id(&entry)
				&& !inner.conns.values().any(|entry| open_space_id(entry) == Some(space_id))
			{
				self.catalog_changes.send_replace(());
			}
			if entry.ready {
				let count = inner.conns.values().filter(|entry| entry.ready).count();
				inner.conn_count_tx.send_replace(count);
			}
		}
	}

	fn apply_open_status(&self, mut reply: ModelRpcReply) -> ModelRpcReply {
		if let ModelRpcReply::WorkspaceCatalog(Ok(entries)) = &mut reply {
			let open_spaces: HashSet<_> = {
				let inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
				inner.conns.values().filter_map(open_space_id).collect()
			};
			for entry in entries.iter_mut() {
				entry.is_open = open_spaces.contains(&entry.space.id);
			}
			entries.sort_by(|a, b| b.is_open.cmp(&a.is_open).then_with(|| a.space.dir.cmp(&b.space.dir)));
		}
		reply
	}

	/// Sends one event to every attached connection that passes `client_filter`.
	///
	/// Delivery awaits each target channel in turn. With a handful of local
	/// clients and a writer task draining each channel, that keeps every event
	/// rather than dropping it when a channel is briefly full.
	async fn broadcast(&self, msg: RouterMsg) {
		let targets: Vec<RouterMsgTx> = {
			let inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
			inner
				.conns
				.values()
				.filter(|entry| {
					entry.ready && entry.role == ClientRole::Workspace && client_filter(entry.space_id, &msg)
				})
				.map(|entry| entry.res_tx.clone())
				.collect()
		};

		for res_tx in targets {
			if let Err(err) = res_tx.send(msg.clone()).await {
				tracing::warn!("failed to deliver event to a connection: {err}");
			}
		}
	}
}

fn open_space_id(entry: &ConnEntry) -> Option<Id> {
	(entry.ready
		&& entry.role == ClientRole::Workspace
		&& matches!(entry.client_info.kind, ClientKind::Tui | ClientKind::App))
	.then_some(entry.space_id)
}

/// Removes the connection from the registry when the connection task ends.
struct ConnGuard {
	registry: ConnRegistry,
	conn_id: ConnId,
}

impl Drop for ConnGuard {
	fn drop(&mut self) {
		self.registry.remove(self.conn_id);
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;
	use crate::exec::ExecCmd;
	use futures_util::future::BoxFuture;
	use std::path::PathBuf;
	use zc_common::MsgId;

	/// Resolver stub returning a fixed id, or failing on demand.
	struct StubResolver {
		id: Id,
		fail: bool,
	}

	impl SpaceResolver for StubResolver {
		fn resolve<'a>(&'a self, _info: &'a ClientInfo) -> BoxFuture<'a, crate::error::Result<Id>> {
			Box::pin(async move {
				if self.fail {
					Err(Error::custom("stub resolver failure"))
				} else {
					Ok(self.id)
				}
			})
		}
	}

	#[tokio::test]
	async fn test_server_attach_ok() -> Result<()> {
		// -- Setup & Fixtures
		let space_id = test_space_id("1")?;
		let resolver: Arc<dyn SpaceResolver> = Arc::new(StubResolver {
			id: space_id,
			fail: false,
		});
		let (socket_path, _watch) = start_test_server("zc-router-test-attach-ok.sock", resolver).await?;
		let stream = UnixStream::connect(&socket_path).await?;
		let (read_half, write_half) = stream.into_split();
		let mut reader = WireReader::<_, RouterMsg>::new(read_half);
		let mut writer = WireWriter::<_, RouterMsg>::new(write_half);

		// -- Exec
		writer.write_frame(&attach_msg(1, "/home/dev/zc-space")).await?;
		let reply = reader.read_frame().await?.ok_or("missing attach reply")?;

		// -- Check
		assert_eq!(reply.msg_id.as_u64(), 1);
		match reply.data {
			RouterMsgData::AttachOk(id) => assert_eq!(id, space_id),
			_ => panic!("unexpected attach reply"),
		}

		Ok(())
	}

	#[tokio::test]
	async fn test_server_attach_err_closes_connection() -> Result<()> {
		// -- Setup & Fixtures
		let resolver: Arc<dyn SpaceResolver> = Arc::new(StubResolver {
			id: Id::default(),
			fail: true,
		});
		let (socket_path, watch) = start_test_server("zc-router-test-attach-err.sock", resolver).await?;
		let stream = UnixStream::connect(&socket_path).await?;
		let (read_half, write_half) = stream.into_split();
		let mut reader = WireReader::<_, RouterMsg>::new(read_half);
		let mut writer = WireWriter::<_, RouterMsg>::new(write_half);

		// -- Exec
		writer.write_frame(&attach_msg(2, "/home/dev/zc-space")).await?;
		let reply = reader.read_frame().await?.ok_or("missing attach reply")?;

		// -- Check
		assert_eq!(reply.msg_id.as_u64(), 2);
		match reply.data {
			RouterMsgData::AttachErr(message) => assert_eq!(message, "stub resolver failure"),
			_ => panic!("unexpected attach reply"),
		}
		assert_eq!(watch.count(), 0);

		Ok(())
	}

	#[tokio::test]
	async fn test_server_rejects_incompatible_workspace_attach() -> Result<()> {
		// -- Setup & Fixtures
		let resolver: Arc<dyn SpaceResolver> = Arc::new(StubResolver {
			id: test_space_id("1")?,
			fail: false,
		});
		let (socket_path, watch) = start_test_server("zc-router-test-attach-incompatible.sock", resolver).await?;
		let info = ClientInfo::from_space_dir("/home/dev/zc-space");
		let attempts = [
			(RouterMsgData::Attach(info.clone()), "unversioned workspace attach"),
			(
				RouterMsgData::AttachRole {
					version: ROUTER_ROLE_VERSION - 1,
					role: ClientRole::Workspace,
					info,
				},
				"incompatible router protocol version",
			),
		];

		// -- Exec & Check
		for (data, expected) in attempts {
			let (read_half, write_half) = UnixStream::connect(&socket_path).await?.into_split();
			let mut reader = WireReader::<_, RouterMsg>::new(read_half);
			let mut writer = WireWriter::<_, RouterMsg>::new(write_half);
			let msg = RouterMsg::new(data);
			writer.write_frame(&msg).await?;
			let reply = reader.read_frame().await?.ok_or("missing attach rejection")?;
			assert_eq!(reply.msg_id, msg.msg_id);
			assert!(matches!(reply.data, RouterMsgData::AttachErr(reason) if reason.contains(expected)));
			assert!(reader.read_frame().await?.is_none());
			assert_eq!(watch.count(), 0);
		}
		Ok(())
	}

	#[tokio::test]
	async fn test_server_registry_count_tracks_connections() -> Result<()> {
		// -- Setup & Fixtures
		let (registry, watch) = ConnRegistry::new();
		assert_eq!(watch.count(), 0);

		// -- Exec: register
		let (res_tx, _res_rx) = new_router_msg_channel();
		let conn_id = registry.register(
			Id::default(),
			ClientRole::Workspace,
			ClientInfo::from_space_dir("/home/dev/zc-space"),
			res_tx,
		)?;
		assert_eq!(watch.count(), 0);
		registry.mark_ready(conn_id);

		// -- Check
		assert_eq!(watch.count(), 1);

		// -- Exec: remove
		registry.remove(conn_id);

		// -- Check
		assert_eq!(watch.count(), 0);

		Ok(())
	}

	#[tokio::test]
	async fn test_server_registry_broadcast_filters_by_space_id() -> Result<()> {
		// -- Setup & Fixtures
		let (registry, _watch) = ConnRegistry::new();
		let space_a = test_space_id("1")?;
		let space_b = test_space_id("2")?;
		let (tx_b, mut rx_b) = new_router_msg_channel();
		let conn_id = registry.register(
			space_b,
			ClientRole::Workspace,
			ClientInfo::from_space_dir("/home/dev/zc-b"),
			tx_b,
		)?;
		registry.mark_ready(conn_id);

		// -- Exec: one event for another workspace, then one for this workspace
		registry.broadcast(make_exec_msg(1, space_a, "other")).await;
		registry.broadcast(make_exec_msg(2, space_b, "mine")).await;

		// -- Check: only the matching event arrives
		let received = rx_b.recv().await?;
		assert_eq!(received.msg_id.as_u64(), 2);

		Ok(())
	}

	// region:    --- Test Support

	async fn start_test_server(socket_name: &str, resolver: Arc<dyn SpaceResolver>) -> Result<(PathBuf, ConnWatch)> {
		let socket_path = std::env::temp_dir().join(socket_name);
		unlink_if_exists(&socket_path)?;

		let (exec_cmd_tx, exec_cmd_rx) = zc_common::event_base::new_mpsc_bounded("test_exec_cmd", 8)?;
		let (model_rpc_cmd_tx, model_rpc_cmd_rx) = crate::model_rpc::new_model_rpc_cmd_channel();
		let (model_change_tx, model_change_rx) = crate::model_change::new_model_change_channel();
		let (exec_event_tx, exec_event_rx) = crate::exec_event::new_exec_event_channel();

		let server = RouterServer::bind(
			&socket_path,
			exec_cmd_tx,
			model_rpc_cmd_tx,
			resolver,
			model_change_rx,
			exec_event_rx,
		)
		.await?;
		let watch = server.conn_watch();
		tokio::spawn(async move {
			if let Err(err) = server.run().await {
				tracing::error!("->> test server stopped: {err}");
			}
		});

		// Hold the core-side channel ends open for the lifetime of the test.
		tokio::spawn(async move {
			let (_exec_cmd_rx, _model_rpc_cmd_rx, _model_change_tx, _exec_event_tx) =
				(exec_cmd_rx, model_rpc_cmd_rx, model_change_tx, exec_event_tx);
			std::future::pending::<()>().await;
		});

		Ok((socket_path, watch))
	}

	fn attach_msg(msg_id: u64, space_dir: &str) -> RouterMsg {
		RouterMsg {
			msg_id: MsgId::new(msg_id),
			space_id: Id::default(),
			data: RouterMsgData::AttachRole {
				version: ROUTER_ROLE_VERSION,
				role: ClientRole::Workspace,
				info: ClientInfo::from_space_dir(space_dir),
			},
		}
	}

	fn make_exec_msg(msg_id: u64, space_id: Id, prompt: &str) -> RouterMsg {
		RouterMsg {
			msg_id: MsgId::new(msg_id),
			space_id,
			data: RouterMsgData::Exec(ExecCmd::RunPrompt(prompt.to_string())),
		}
	}

	fn test_space_id(tail: &str) -> Result<Id> {
		let uuid = format!("00000000-0000-0000-0000-{tail:0>12}");
		Ok(Id::try_from(uuid)?)
	}

	// endregion: --- Test Support
}

// endregion: --- Tests

#[cfg(all(test, feature = "client"))]
#[path = "server_app_tests.rs"]
mod app_tests;

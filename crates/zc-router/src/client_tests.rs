type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use crate::exec::ExecCmd;
use crate::exec_event::new_exec_event_channel;
use crate::model_change::new_model_change_channel;
use crate::msg::new_router_msg_channel;
use zc_common::event_base::new_once;

#[tokio::test]
async fn test_router_client_in_proc_lifecycle() -> Result<()> {
	let (router_tx, mut router_rx) = new_router_msg_channel();
	let (model_tx, model_rx) = new_model_change_channel();
	let (exec_tx, exec_rx) = new_exec_event_channel();
	let (reply_tx, reply_rx) = new_router_msg_channel();

	let client = RouterClient::in_proc(router_tx, model_rx, exec_rx, reply_rx);

	// -- Receivers take once
	let taken_model = client.take_model_change_rx();
	assert!(taken_model.is_some());
	assert!(client.take_model_change_rx().is_none());

	let taken_exec = client.take_exec_event_rx();
	assert!(taken_exec.is_some());
	assert!(client.take_exec_event_rx().is_none());

	// -- Send through client
	let msg = RouterMsg::new(RouterMsgData::Exec(ExecCmd::RunPrompt("test prompt".to_string())));
	client.send(msg).await?;

	let received = router_rx.recv().await?;
	assert!(matches!(received.data, RouterMsgData::Exec(ExecCmd::RunPrompt(_))));

	// -- Pending replies completion
	let (res_tx, res_rx) = new_once("test_client_pending");
	let test_msg_id = MsgId::new(999);
	client.register_pending(test_msg_id, res_tx)?;
	reply_tx
		.send(RouterMsg {
			msg_id: test_msg_id,
			space_id: Default::default(),
			data: RouterMsgData::ModelRpcRes(ModelRpcReply::DbSize(Ok(1234))),
		})
		.await?;

	let reply = res_rx.recv().await?;
	match reply {
		ModelRpcReply::DbSize(Ok(size)) => assert_eq!(size, 1234),
		_ => panic!("unexpected reply"),
	}

	// Silence unused sender warnings in test
	drop(model_tx);
	drop(exec_tx);

	Ok(())
}

#[tokio::test]
async fn test_router_client_pending_maps_are_isolated() -> Result<()> {
	let (router_tx_a, _router_rx_a) = new_router_msg_channel();
	let (_model_tx_a, model_rx_a) = new_model_change_channel();
	let (_exec_tx_a, exec_rx_a) = new_exec_event_channel();
	let (reply_tx_a, reply_rx_a) = new_router_msg_channel();
	let client_a = RouterClient::in_proc(router_tx_a, model_rx_a, exec_rx_a, reply_rx_a);

	let (router_tx_b, _router_rx_b) = new_router_msg_channel();
	let (_model_tx_b, model_rx_b) = new_model_change_channel();
	let (_exec_tx_b, exec_rx_b) = new_exec_event_channel();
	let (reply_tx_b, reply_rx_b) = new_router_msg_channel();
	let client_b = RouterClient::in_proc(router_tx_b, model_rx_b, exec_rx_b, reply_rx_b);

	let msg_id = MsgId::new(1);
	let (tx_a, rx_a) = new_once("isolated_reply_a");
	let (tx_b, rx_b) = new_once("isolated_reply_b");
	client_a.register_pending(msg_id, tx_a)?;
	client_b.register_pending(msg_id, tx_b)?;

	reply_tx_a
		.send(RouterMsg {
			msg_id,
			space_id: Default::default(),
			data: RouterMsgData::ModelRpcRes(ModelRpcReply::DbSize(Ok(10))),
		})
		.await?;
	assert!(matches!(rx_a.recv().await?, ModelRpcReply::DbSize(Ok(10))));
	assert!(
		client_b
			.inner
			.pending_replies
			.lock()
			.unwrap()
			.as_ref()
			.unwrap()
			.contains_key(&msg_id)
	);

	reply_tx_b
		.send(RouterMsg {
			msg_id,
			space_id: Default::default(),
			data: RouterMsgData::ModelRpcRes(ModelRpcReply::DbSize(Ok(20))),
		})
		.await?;
	assert!(matches!(rx_b.recv().await?, ModelRpcReply::DbSize(Ok(20))));
	Ok(())
}

#[tokio::test]
async fn test_router_client_rpc_return_path_and_disconnect() -> Result<()> {
	let (router_tx, mut router_rx) = new_router_msg_channel();
	let (_model_tx, model_rx) = new_model_change_channel();
	let (_exec_tx, exec_rx) = new_exec_event_channel();
	let (reply_tx, reply_rx) = new_router_msg_channel();
	let client = RouterClient::in_proc(router_tx, model_rx, exec_rx, reply_rx);

	let request_client = client.clone();
	let request = tokio::spawn(async move { crate::model_rpc::db_size(&request_client).await });
	let msg = router_rx.recv().await?;
	assert!(matches!(
		msg.data,
		RouterMsgData::ModelRpcReq(crate::model_rpc::ModelRpcReq::DbSize)
	));
	reply_tx
		.send(RouterMsg {
			msg_id: msg.msg_id,
			space_id: msg.space_id,
			data: RouterMsgData::ModelRpcRes(ModelRpcReply::DbSize(Ok(42))),
		})
		.await?;
	assert_eq!(request.await??, 42);

	let request_client = client.clone();
	let request = tokio::spawn(async move { crate::model_rpc::db_size(&request_client).await });
	router_rx.recv().await?;
	drop(reply_tx);
	assert!(request.await?.is_err());
	assert!(crate::model_rpc::db_size(&client).await.is_err());
	assert!(client.inner.pending_replies.lock().unwrap().is_none());
	Ok(())
}

#[tokio::test]
async fn test_router_client_cancelled_rpc_removes_pending() -> Result<()> {
	let (router_tx, mut router_rx) = new_router_msg_channel();
	let (_model_tx, model_rx) = new_model_change_channel();
	let (_exec_tx, exec_rx) = new_exec_event_channel();
	let (_reply_tx, reply_rx) = new_router_msg_channel();
	let client = RouterClient::in_proc(router_tx, model_rx, exec_rx, reply_rx);

	let request_client = client.clone();
	let request = tokio::spawn(async move { crate::model_rpc::db_size(&request_client).await });
	router_rx.recv().await?;
	request.abort();
	assert!(request.await.unwrap_err().is_cancelled());
	assert!(client.inner.pending_replies.lock().unwrap().as_ref().unwrap().is_empty());
	Ok(())
}

#[cfg(all(feature = "client", feature = "server"))]
mod uds_tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;
	use crate::SpaceResolver;
	use crate::model_change::{ModelChangeEvent, ModelChangeTx, new_model_change_channel};
	use crate::model_rpc::{ModelRpcCmd, ModelRpcCmdRx, new_model_rpc_cmd_channel};
	use crate::server::{ConnWatch, RouterServer};
	use crate::transport::unlink_if_exists;
	use futures_util::future::BoxFuture;
	use std::path::PathBuf;
	use std::time::Duration;
	use zc_core::model::{EntityAction, EntityType, RelIds};

	struct StubResolver {
		id: Id,
		fail: bool,
	}

	impl SpaceResolver for StubResolver {
		fn resolve<'a>(&'a self, _info: &'a ClientInfo) -> BoxFuture<'a, crate::error::Result<Id>> {
			Box::pin(async move {
				if self.fail {
					Err(crate::error::Error::custom("stub resolver failure"))
				} else {
					Ok(self.id)
				}
			})
		}
	}

	struct PathStubResolver;

	impl SpaceResolver for PathStubResolver {
		fn resolve<'a>(&'a self, info: &'a ClientInfo) -> BoxFuture<'a, crate::error::Result<Id>> {
			Box::pin(async move {
				let id_str = if info.space_dir.ends_with("zc-a") {
					"00000000-0000-0000-0000-000000000001"
				} else {
					"00000000-0000-0000-0000-000000000002"
				};
				Ok(Id::try_from(id_str.to_string())?)
			})
		}
	}

	async fn start_server(
		socket_name: &str,
		resolver: Arc<dyn SpaceResolver>,
	) -> Result<(PathBuf, ConnWatch, ModelRpcCmdRx, ModelChangeTx)> {
		let socket_path = std::env::temp_dir().join(socket_name);
		unlink_if_exists(&socket_path)?;

		let (exec_cmd_tx, _exec_cmd_rx) = zc_common::event_base::new_mpsc_bounded("test_exec_cmd", 8)?;
		let (model_rpc_cmd_tx, model_rpc_cmd_rx) = new_model_rpc_cmd_channel();
		let (model_change_tx, model_change_rx) = new_model_change_channel();
		let (_exec_event_tx, exec_event_rx) = crate::exec_event::new_exec_event_channel();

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
				tracing::error!("test server stopped: {err}");
			}
		});

		Ok((socket_path, watch, model_rpc_cmd_rx, model_change_tx))
	}

	#[tokio::test]
	async fn test_router_client_uds_attach_and_rpc() -> Result<()> {
		let assigned_id = Id::try_from("00000000-0000-0000-0000-000000000077".to_string())?;
		let resolver = Arc::new(StubResolver {
			id: assigned_id,
			fail: false,
		});
		let (socket_path, _watch, mut rpc_rx, _model_tx) =
			start_server("zc-router-test-uds-attach-rpc.sock", resolver).await?;

		tokio::spawn(async move {
			if let Ok(ModelRpcCmd::DbSize { res_tx }) = rpc_rx.recv().await {
				res_tx.send(ModelRpcReply::DbSize(Ok(42)));
			}
		});

		let client = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-space")).await?;
		assert_eq!(client.space_id(), Some(assigned_id));

		let size = crate::model_rpc::db_size(&client).await?;
		assert_eq!(size, 42);

		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_uds_fanout_filters_by_space() -> Result<()> {
		let (socket_path, _watch, _rpc_rx, model_tx) =
			start_server("zc-router-test-uds-fanout.sock", Arc::new(PathStubResolver)).await?;

		let client_a = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-a")).await?;
		let client_b = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-b")).await?;

		let space_a = client_a.space_id().ok_or("missing space_a")?;
		let space_b = client_b.space_id().ok_or("missing space_b")?;
		assert_ne!(space_a, space_b);

		let mut model_rx_a = client_a.take_model_change_rx().ok_or("missing rx_a")?;
		let mut model_rx_b = client_b.take_model_change_rx().ok_or("missing rx_b")?;

		let model_event = ModelChangeEvent::new(
			EntityType::Run,
			EntityAction::Created,
			Some(Id::default()),
			RelIds::default(),
		);
		let event = RouterMsg {
			msg_id: MsgId::new(50),
			space_id: space_a,
			data: RouterMsgData::ModelChange(model_event),
		};
		model_tx.send(event).await?;

		let received_a = tokio::time::timeout(Duration::from_secs(1), model_rx_a.recv()).await??;
		assert_eq!(received_a.msg_id.as_u64(), 50);

		let timeout_b = tokio::time::timeout(Duration::from_millis(50), model_rx_b.recv()).await;
		assert!(
			timeout_b.is_err(),
			"client b should not have received event for space_a"
		);

		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_workspace_catalog_refresh() -> Result<()> {
		// -- Setup & Fixtures
		use crate::{ClientKind, ClientRole, ModelRpcReply, WorkspaceCatalogEntry, workspace_catalog};
		use zc_core::model::{EpochUs, Space};

		let (socket_path, watch, mut rpc_rx, model_tx) =
			start_server("zc-router-test-workspace-catalog.sock", Arc::new(PathStubResolver)).await?;
		let info = ClientInfo::from_space_dir("/home/dev/zc-b");
		let control = RouterClient::uds_with_role(
			&socket_path,
			info.clone().with_kind(ClientKind::App),
			ClientRole::AppControl,
		)
		.await?;
		let mut changes = control.take_workspace_catalog_changes().ok_or("missing catalog subscription")?;
		let space_a = Id::try_from("00000000-0000-0000-0000-000000000001".to_string())?;
		let space_b = Id::try_from("00000000-0000-0000-0000-000000000002".to_string())?;
		let entry = |id, dir: &str| WorkspaceCatalogEntry {
			space: Space {
				id,
				dir: dir.to_string(),
				label: None,
				ctime: EpochUs::now(),
				mtime: EpochUs::now(),
			},
			is_open: false,
		};
		let entries = vec![entry(space_a, "/home/dev/zc-a"), entry(space_b, "/home/dev/zc-b")];
		tokio::spawn(async move {
			while let Ok(ModelRpcCmd::WorkspaceCatalog { res_tx }) = rpc_rx.recv().await {
				res_tx.send(ModelRpcReply::WorkspaceCatalog(Ok(entries.clone())));
			}
		});
		let wait = Duration::from_secs(1);

		// -- Exec & Check
		let initial = tokio::time::timeout(wait, workspace_catalog(&control)).await??;
		assert_eq!(initial[0].space.id, space_a);
		assert!(initial.iter().all(|entry| !entry.is_open));

		let tui = RouterClient::uds(&socket_path, info.clone()).await?;
		tokio::time::timeout(wait, changes.changed()).await??;
		let gui = RouterClient::uds(&socket_path, info.with_kind(ClientKind::App)).await?;
		let opened = tokio::time::timeout(wait, workspace_catalog(&control)).await??;
		assert_eq!(opened[0].space.id, space_b);
		assert!(opened[0].is_open);
		assert!(!opened[1].is_open);

		drop(tui);
		tokio::time::timeout(wait, async {
			loop {
				let open = tokio::time::timeout(wait, workspace_catalog(&control)).await??;
				if watch.count() == 2 {
					assert!(open[0].is_open);
					return Ok::<(), Box<dyn std::error::Error>>(());
				}
				tokio::task::yield_now().await;
			}
		})
		.await??;
		drop(gui);
		tokio::time::timeout(wait, changes.changed()).await??;
		let closed = tokio::time::timeout(wait, workspace_catalog(&control)).await??;
		assert_eq!(closed[0].space.id, space_a);
		assert!(closed.iter().all(|entry| !entry.is_open));

		model_tx.send(RouterMsg::new(RouterMsgData::WorkspaceCatalogChanged)).await?;
		tokio::time::timeout(wait, changes.changed()).await??;
		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_uds_bench_reads_use_assigned_space() -> Result<()> {
		// -- Setup & Fixtures
		use crate::{ModelRpcReq, bench_get_default, bench_list_active};
		use zc_core::model::{Bench, EpochUs};

		let (socket_path, _watch, mut rpc_rx, _model_tx) =
			start_server("zc-router-test-uds-bench-reads.sock", Arc::new(PathStubResolver)).await?;
		let client = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-a")).await?;
		let assigned = client.space_id().ok_or("missing assigned space")?;
		let other = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-b")).await?;
		let other_space = other.space_id().ok_or("missing other space")?;
		assert_ne!(assigned, other_space);
		let now = EpochUs::now();
		tokio::spawn(async move {
			let bench_for_space = |space_id: Option<Id>| {
				let space_id = space_id.ok_or_else(|| ModelRpcError::custom("missing assigned space"))?;
				Ok(Bench {
					id: Id::default(),
					space_id,
					ctime: now,
					mtime: now,
					ltime: now,
					name: "default".into(),
					position: Some(-1),
					archived: None,
				})
			};
			while let Ok(cmd) = rpc_rx.recv().await {
				match cmd {
					ModelRpcCmd::BenchGetDefault { space_id, res_tx } => {
						res_tx.send(ModelRpcReply::BenchGetDefault(bench_for_space(space_id)));
					}
					ModelRpcCmd::BenchListActive { space_id, res_tx } => {
						res_tx.send(ModelRpcReply::BenchListActive(
							bench_for_space(space_id).map(|bench| vec![bench]),
						));
					}
					_ => {}
				}
			}
		});
		let wait = Duration::from_secs(1);

		// -- Exec
		let default = tokio::time::timeout(wait, bench_get_default(&client)).await??;
		let active = tokio::time::timeout(wait, bench_list_active(&other)).await??;
		let mut msg = RouterMsg::new(RouterMsgData::ModelRpcReq(ModelRpcReq::BenchListActive));
		msg.space_id = other_space;
		let (res_tx, res_rx) = new_once("test_bench_list_assigned_space");
		client.register_pending(msg.msg_id, res_tx)?;
		client.send(msg).await?;
		let reply = tokio::time::timeout(wait, res_rx.recv()).await??;

		// -- Check
		assert_eq!(default.space_id, assigned);
		assert_eq!(active.len(), 1);
		assert_eq!(active[0].space_id, other_space);
		let ModelRpcReply::BenchListActive(scoped) = reply else {
			return Err("unexpected bench reply".into());
		};
		let scoped = scoped?;
		assert_eq!(scoped.len(), 1);
		assert_eq!(scoped[0].space_id, assigned);
		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_uds_latest_run_uses_assigned_space() -> Result<()> {
		// -- Setup & Fixtures
		use crate::{ModelRpcReq, run_latest_for_bench};
		use zc_core::model::{EpochUs, Run};

		let (socket_path, _watch, mut rpc_rx, _model_tx) =
			start_server("zc-router-test-uds-latest-run.sock", Arc::new(PathStubResolver)).await?;
		let owner = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-a")).await?;
		let other = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-b")).await?;
		let owner_space = owner.space_id().ok_or("missing owner space")?;
		let other_space = other.space_id().ok_or("missing other space")?;
		assert_ne!(owner_space, other_space);
		let bench_id = Id::try_from("00000000-0000-0000-0000-000000000003".to_string())?;
		let run_id = Id::try_from("00000000-0000-0000-0000-000000000004".to_string())?;
		let now = EpochUs::now();
		tokio::spawn(async move {
			while let Ok(ModelRpcCmd::RunLatestForBench {
				space_id,
				bench_id: target,
				res_tx,
			}) = rpc_rx.recv().await
			{
				let run = (space_id == Some(owner_space) && target == bench_id).then(|| Run {
					id: run_id,
					space_id: owner_space,
					bench_id,
					ctime: now,
					mtime: now,
					prompt: Some("Stored prompt".into()),
					answer: Some("Stored answer".into()),
					error: None,
					end: None,
					end_state: None,
					total_cost: None,
					aixc_idx_seq: 0,
				});
				res_tx.send(ModelRpcReply::RunLatestForBench(Ok(run)));
			}
		});

		// -- Exec
		let wait = Duration::from_secs(1);
		let latest = tokio::time::timeout(wait, run_latest_for_bench(&owner, bench_id))
			.await??
			.ok_or("missing latest run for owner")?;
		let mut msg = RouterMsg::new(RouterMsgData::ModelRpcReq(ModelRpcReq::RunLatestForBench { bench_id }));
		msg.space_id = owner_space;
		let (res_tx, res_rx) = new_once("test_latest_run_assigned_space");
		other.register_pending(msg.msg_id, res_tx)?;
		other.send(msg).await?;
		let reply = tokio::time::timeout(wait, res_rx.recv()).await??;

		// -- Check
		assert_eq!(latest.id, run_id);
		assert_eq!(latest.bench_id, bench_id);
		assert_eq!(latest.answer.as_deref(), Some("Stored answer"));
		assert!(matches!(reply, ModelRpcReply::RunLatestForBench(Ok(None))));
		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_run_raw_responses_uses_attached_workspace() -> Result<()> {
		// -- Setup & Fixtures
		use crate::{RunRawResponse, run_raw_responses};

		let (socket_path, _watch, mut rpc_rx, _model_tx) =
			start_server("zc-router-test-uds-raw-responses.sock", Arc::new(PathStubResolver)).await?;
		let owner = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-a")).await?;
		let other = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-b")).await?;
		let owner_space = owner.space_id().ok_or("missing owner space")?;
		assert_ne!(other.space_id(), Some(owner_space));
		let run_id = Id::try_from("00000000-0000-0000-0000-000000000005".to_string())?;
		let expected = vec![RunRawResponse {
			call_number: 2,
			raw_text: "First line\n\n<AIPROG>\nreturn 42\n</AIPROG>\n".into(),
		}];
		let stored = expected.clone();
		tokio::spawn(async move {
			while let Ok(ModelRpcCmd::RunRawResponses {
				space_id,
				run_id: target,
				res_tx,
			}) = rpc_rx.recv().await
			{
				let responses = if space_id == Some(owner_space) && target == run_id {
					stored.clone()
				} else {
					Vec::new()
				};
				res_tx.send(ModelRpcReply::RunRawResponses(Ok(responses)));
			}
		});

		// -- Exec
		let wait = Duration::from_secs(1);
		let responses = tokio::time::timeout(wait, run_raw_responses(&owner, run_id)).await??;
		let mut msg = RouterMsg::new(RouterMsgData::ModelRpcReq(crate::ModelRpcReq::RunRawResponses {
			run_id,
		}));
		msg.space_id = owner_space;
		let (res_tx, res_rx) = new_once("test_raw_responses_attached_workspace");
		other.register_pending(msg.msg_id, res_tx)?;
		other.send(msg).await?;
		let reply = tokio::time::timeout(wait, res_rx.recv()).await??;

		// -- Check
		assert_eq!(responses, expected);
		assert!(matches!(reply, ModelRpcReply::RunRawResponses(Ok(responses)) if responses.is_empty()));
		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_run_ai_prompts_uses_attached_workspace() -> Result<()> {
		// -- Setup & Fixtures
		use crate::{RunAiPrompt, RunAiPromptField, RunAiPromptMessage, run_ai_prompts};

		let (socket_path, _watch, mut rpc_rx, _model_tx) =
			start_server("zc-router-test-uds-ai-prompts.sock", Arc::new(PathStubResolver)).await?;
		let owner = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-a")).await?;
		let other = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-b")).await?;
		let owner_space = owner.space_id().ok_or("Should have owner workspace")?;
		assert_ne!(other.space_id(), Some(owner_space));
		let run_id = Id::try_from("00000000-0000-0000-0000-000000000006".to_string())?;
		let expected = vec![RunAiPrompt {
			call_number: 3,
			messages: vec![RunAiPromptMessage {
				role: "user".into(),
				text: Some("  prompt\n".into()),
				content_json: r#"["  prompt\n", {"kind":"tool"}]"#.into(),
				message_fields: vec![],
			}],
			request_fields: vec![RunAiPromptField {
				name: "system".into(),
				value_json: r#""system instructions""#.into(),
			}],
		}];
		let stored = expected.clone();
		tokio::spawn(async move {
			while let Ok(ModelRpcCmd::RunAiPrompts {
				space_id,
				run_id: target,
				res_tx,
			}) = rpc_rx.recv().await
			{
				let prompts = if space_id == Some(owner_space) && target == run_id {
					stored.clone()
				} else {
					Vec::new()
				};
				res_tx.send(ModelRpcReply::RunAiPrompts(Ok(prompts)));
			}
		});

		// -- Exec
		let wait = Duration::from_secs(1);
		let prompts = tokio::time::timeout(wait, run_ai_prompts(&owner, run_id)).await??;
		let mut msg = RouterMsg::new(RouterMsgData::ModelRpcReq(crate::ModelRpcReq::RunAiPrompts { run_id }));
		msg.space_id = owner_space;
		let (res_tx, res_rx) = new_once("test_ai_prompts_attached_workspace");
		other.register_pending(msg.msg_id, res_tx)?;
		other.send(msg).await?;
		let reply = tokio::time::timeout(wait, res_rx.recv()).await??;

		// -- Check
		assert_eq!(prompts, expected);
		assert!(matches!(reply, ModelRpcReply::RunAiPrompts(Ok(prompts)) if prompts.is_empty()));
		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_uds_agent_operations_use_assigned_space() -> Result<()> {
		// -- Setup & Fixtures
		use crate::{ModelRpcReq, agent_get_visible, agent_list_visible, agent_update_main_tmpl};
		use zc_core::model::{Agent, AgentSummary, EpochUs};

		let (socket_path, _watch, mut rpc_rx, _model_tx) =
			start_server("zc-router-test-uds-agents.sock", Arc::new(PathStubResolver)).await?;
		let owner = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-a")).await?;
		let other = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-b")).await?;
		let owner_space = owner.space_id().ok_or("missing owner workspace")?;
		let other_space = other.space_id().ok_or("missing other workspace")?;
		assert_ne!(owner_space, other_space);
		let agent_id = Id::try_from("00000000-0000-0000-0000-000000000003".to_string())?;
		let now = EpochUs::now();
		tokio::spawn(async move {
			let mut agent = Agent {
				id: agent_id,
				space_id: Some(owner_space),
				ctime: now,
				mtime: now,
				name: "maestro".into(),
				main_tmpl: Some("original".into()),
				main_tmpl_hash_b3: None,
			};
			while let Ok(cmd) = rpc_rx.recv().await {
				match cmd {
					ModelRpcCmd::AgentListVisible { space_id, res_tx } => {
						let entries = if space_id == Some(owner_space) {
							vec![AgentSummary {
								id: agent.id,
								space_id: agent.space_id,
								name: agent.name.clone(),
							}]
						} else {
							Vec::new()
						};
						res_tx.send(ModelRpcReply::AgentListVisible(Ok(entries)));
					}
					ModelRpcCmd::AgentGetVisible {
						space_id,
						agent_id: target,
						res_tx,
					} => {
						let visible = space_id == Some(owner_space) && target == agent_id;
						res_tx.send(ModelRpcReply::AgentGetVisible(Ok(visible.then(|| agent.clone()))));
					}
					ModelRpcCmd::AgentUpdateMainTmpl {
						space_id,
						agent_id: target,
						main_tmpl,
						res_tx,
					} => {
						let saved = if space_id == Some(owner_space) && target == agent_id {
							agent.main_tmpl = Some(main_tmpl.trim().to_owned());
							Some(agent.clone())
						} else {
							None
						};
						res_tx.send(ModelRpcReply::AgentUpdateMainTmpl(Ok(saved)));
					}
					_ => {}
				}
			}
		});
		let wait = Duration::from_secs(1);

		// -- Exec
		let listed = tokio::time::timeout(wait, agent_list_visible(&owner)).await??;
		let original = tokio::time::timeout(wait, agent_get_visible(&owner, agent_id)).await??;
		let saved = tokio::time::timeout(wait, agent_update_main_tmpl(&owner, agent_id, "  updated\n")).await??;
		let other_list = tokio::time::timeout(wait, agent_list_visible(&other)).await??;
		let other_read = tokio::time::timeout(wait, agent_get_visible(&other, agent_id)).await??;
		let mut msg = RouterMsg::new(RouterMsgData::ModelRpcReq(ModelRpcReq::AgentUpdateMainTmpl {
			agent_id,
			main_tmpl: "not visible".into(),
		}));
		msg.space_id = owner_space;
		let (res_tx, res_rx) = new_once("test_agent_update_assigned_space");
		other.register_pending(msg.msg_id, res_tx)?;
		other.send(msg).await?;
		let rejected = tokio::time::timeout(wait, res_rx.recv()).await??;
		let persisted = tokio::time::timeout(wait, agent_get_visible(&owner, agent_id)).await??;

		// -- Check
		let [summary] = listed.as_slice() else {
			return Err("expected one visible agent".into());
		};
		assert_eq!(summary.id, agent_id);
		assert_eq!(summary.space_id, Some(owner_space));
		assert_eq!(
			original.ok_or("missing original agent")?.main_tmpl.as_deref(),
			Some("original")
		);
		assert_eq!(
			saved.ok_or("missing saved agent")?.main_tmpl.as_deref(),
			Some("updated")
		);
		assert!(other_list.is_empty());
		assert!(other_read.is_none());
		assert!(matches!(rejected, ModelRpcReply::AgentUpdateMainTmpl(Ok(None))));
		assert_eq!(
			persisted.ok_or("missing persisted agent")?.main_tmpl.as_deref(),
			Some("updated")
		);
		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_uds_attach_err() -> Result<()> {
		let resolver = Arc::new(StubResolver {
			id: Id::default(),
			fail: true,
		});
		let (socket_path, mut watch, _rpc_rx, _model_tx) =
			start_server("zc-router-test-uds-attach-err.sock", resolver).await?;

		let res = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-err")).await;
		assert!(res.is_err());
		let err_msg = res.unwrap_err().to_string();
		assert!(
			err_msg.contains("stub resolver failure"),
			"expected resolver message, got: {err_msg}"
		);

		watch.wait_for_zero().await;
		assert_eq!(watch.count(), 0);

		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_uds_send_stamps_space_id() -> Result<()> {
		let assigned_id = Id::try_from("00000000-0000-0000-0000-000000000088".to_string())?;
		let resolver = Arc::new(StubResolver {
			id: assigned_id,
			fail: false,
		});
		let (socket_path, _watch, _rpc_rx, _model_tx) = start_server("zc-router-test-uds-stamp.sock", resolver).await?;

		let client = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-stamp")).await?;
		let msg = RouterMsg::new(RouterMsgData::Exec(crate::exec::ExecCmd::RunPrompt("test".to_string())));
		assert_eq!(msg.space_id, Id::default());

		client.send(msg).await?;
		Ok(())
	}

	#[tokio::test]
	async fn test_router_client_uds_scoped_model_change_distribution() -> Result<()> {
		let (socket_path, _watch, _rpc_rx, model_tx) =
			start_server("zc-router-test-uds-scoped.sock", Arc::new(PathStubResolver)).await?;

		let client_a = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-a")).await?;
		let client_b = RouterClient::uds(&socket_path, ClientInfo::from_space_dir("/home/dev/zc-b")).await?;

		let space_a = client_a.space_id().ok_or("missing space_a")?;
		let mut rx_a = client_a.take_model_change_rx().ok_or("missing rx_a")?;
		let mut rx_b = client_b.take_model_change_rx().ok_or("missing rx_b")?;

		let event_data = ModelChangeEvent::new(
			EntityType::Run,
			EntityAction::Created,
			Some(Id::default()),
			RelIds {
				run_id: None,
				space_id: Some(space_a),
			},
		);
		let msg = RouterMsg {
			msg_id: MsgId::new(99),
			space_id: space_a,
			data: RouterMsgData::ModelChange(event_data),
		};
		model_tx.send(msg).await?;

		let recv_a = tokio::time::timeout(Duration::from_secs(1), rx_a.recv()).await??;
		assert_eq!(recv_a.space_id, space_a);

		let recv_b = tokio::time::timeout(Duration::from_millis(50), rx_b.recv()).await;
		assert!(recv_b.is_err());

		Ok(())
	}
}

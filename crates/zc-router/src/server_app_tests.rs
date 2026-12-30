type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use crate::{AppDeadline, AppLaunchContext, RouterClient};
use futures_util::future::BoxFuture;
use std::time::Duration;

#[tokio::test]
async fn test_server_app_control_registration_and_activation() -> Result<()> {
	// -- Setup & Fixtures
	let dir = simple_fs::current_dir()?;
	let socket_path = dir.join(format!("zc-router-app-test-{}.sock", std::process::id()));
	let socket_path: &Path = socket_path.as_ref();
	let (exec_cmd_tx, _exec_cmd_rx) = zc_common::event_base::new_mpsc_bounded("test_app_exec", 8)?;
	let (model_rpc_cmd_tx, _model_rpc_cmd_rx) = crate::new_model_rpc_cmd_channel();
	let (_model_change_tx, model_change_rx) = crate::new_model_change_channel();
	let (_exec_event_tx, exec_event_rx) = crate::new_exec_event_channel();
	let mut server = RouterServer::bind(
		socket_path,
		exec_cmd_tx,
		model_rpc_cmd_tx,
		Arc::new(NoWorkspaceResolver),
		model_change_rx,
		exec_event_rx,
	)
	.await?;
	let (mut open_rx, control) = server.enable_app_open()?;
	let _server_task = tokio::spawn(server.run());

	// -- Exec
	let app_info = ClientInfo::from_space_dir("").with_kind(ClientKind::App);
	let app = RouterClient::uds_with_role(socket_path, app_info.clone(), ClientRole::AppControl).await?;
	let duplicate = RouterClient::uds_with_role(socket_path, app_info, ClientRole::AppControl).await;
	let mut activation_rx = app.take_app_activate_rx().ok_or("missing activation receiver")?;
	let launcher_info = ClientInfo::from_space_dir("").with_kind(ClientKind::Cli);
	let launcher = RouterClient::uds_with_role(socket_path, launcher_info, ClientRole::Launcher).await?;
	let req = AppOpenReq {
		space_dir: "/tmp/zc-workspace".into(),
		new_window: true,
		deadline: AppDeadline::after(Duration::from_secs(5))?,
		launch_context: AppLaunchContext::None,
	};
	let policy = async {
		let call = tokio::time::timeout(Duration::from_secs(5), open_rx.recv()).await?.ok_or("missing app open call")?;
		control.activate(AppActivateReq {
			space_id: Id::default(),
			space_dir: call.req.space_dir.clone(),
			new_window: call.req.new_window,
			deadline: call.req.deadline,
		}).await?;
		call.reply(Ok(AppOpenResult::Activated));
		Ok::<_, Box<dyn std::error::Error>>(())
	};
	let (reply, policy_result) = tokio::join!(launcher.app_open(req), policy);
	policy_result?;
	let activation = tokio::time::timeout(Duration::from_secs(5), activation_rx.recv()).await?.ok_or("missing activation")?;

	// -- Check
	assert!(duplicate.is_err());
	assert_eq!(reply?, AppOpenResult::Activated);
	assert_eq!(activation.space_dir, "/tmp/zc-workspace");
	assert!(activation.new_window);
	assert!(app.space_id().is_none());
	assert!(app.take_model_change_rx().is_none());
	assert!(launcher.take_exec_event_rx().is_none());
	Ok(())
}

// region:    --- Test Support

struct NoWorkspaceResolver;

impl SpaceResolver for NoWorkspaceResolver {
	fn resolve<'a>(&'a self, _info: &'a ClientInfo) -> BoxFuture<'a, crate::Result<Id>> {
		Box::pin(async { Err("non-workspace attach must not resolve a workspace".into()) })
	}
}

// endregion: --- Test Support

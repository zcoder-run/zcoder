use crate::{Error, Result};
use simple_fs::SPath;
use std::fs::{File, OpenOptions, TryLockError};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use zc_gui::ControlEvent;
use zc_router::{
	AppActivateReq, AppControl, AppDeadline, AppLaunchContext, AppOpenCall, AppOpenReq, AppOpenResult, ClientInfo,
	ClientKind, ClientRole, RouterClient, SpaceResolver,
};

/// Enable only when the private entry point retains the inherited claim and registers control.
const APP_RUN_ENABLED: bool = true;
const REGISTRATION_POLL: Duration = Duration::from_millis(50);
const APP_OPEN_WAIT: Duration = Duration::from_secs(15);

pub async fn request_app_open(new_window: bool) -> Result<()> {
	let space_dir = simple_fs::current_dir()?;
	let info = ClientInfo::from_space_dir(space_dir.as_str()).with_kind(ClientKind::Cli);
	let socket_path = zc_router::transport::socket_path();
	let client = crate::base_spawner::connect_role_or_spawn(&socket_path, info, ClientRole::Launcher).await?;
	let req = AppOpenReq {
		space_dir: space_dir.as_str().to_owned(),
		new_window,
		launch_context: launcher_context(&space_dir),
		deadline: AppDeadline::after(APP_OPEN_WAIT)?,
	};

	match client.app_open(req).await? {
		AppOpenResult::Spawned => println!("Desktop app launch accepted."),
		AppOpenResult::Activated => println!("Desktop app activation accepted."),
	}

	Ok(())
}

pub fn run_internal_app(space_dir: String, runtime: &Runtime) -> Result<()> {
	if !std::path::Path::new(&space_dir).is_absolute() {
		return Err("the private GUI entry point requires an absolute workspace directory".into());
	}

	let socket_path = zc_router::transport::socket_path();
	let claim_path = SPath::from(format!("{}.app.lock", socket_path.as_str()));
	let _claim = retain_inherited_claim(&claim_path)?;
	let info = ClientInfo::from_space_dir(&space_dir).with_kind(ClientKind::App);
	let (control, workspace) = runtime.block_on(async {
		let control = RouterClient::uds_with_role(&socket_path, info.clone(), ClientRole::AppControl).await?;
		let workspace = RouterClient::uds(&socket_path, info.clone()).await?;
		Ok::<_, zc_router::Error>((control, workspace))
	})?;

	let (events_tx, events_rx) = mpsc::channel(32);
	let supervisor = runtime.spawn(supervise_control(socket_path.clone(), info, control.clone(), events_tx));
	zc_gui::run_app(
		space_dir,
		workspace,
		control,
		socket_path,
		runtime.handle().clone(),
		events_rx,
	);
	supervisor.abort();
	Ok(())
}

pub async fn run_app_open(
	mut rx: mpsc::Receiver<AppOpenCall>,
	control: AppControl,
	resolver: Arc<dyn SpaceResolver>,
	socket_path: &SPath,
	zbase_dir: &SPath,
) {
	let claim_path = SPath::from(format!("{}.app.lock", socket_path.as_str()));
	let log_path = zbase_dir.join("app.log");

	while let Some(call) = rx.recv().await {
		let reply = open_app(&call.req, &control, resolver.as_ref(), &claim_path, &log_path).await;
		call.reply(reply.map_err(|err| err.reason()));
	}
}

// region:    --- Support

#[cfg(target_os = "macos")]
fn launcher_context(_: &SPath) -> AppLaunchContext {
	AppLaunchContext::MacOs
}

#[cfg(target_os = "linux")]
fn launcher_context(space_dir: &SPath) -> AppLaunchContext {
	use std::env;
	use std::path::Path;
	use zc_router::LinuxLaunchContext;

	let authority = match env::var("XAUTHORITY") {
		Ok(path) => Some(path),
		Err(env::VarError::NotPresent) => env::home_dir().and_then(|home| {
			home.to_str()
				.map(|home| SPath::from(home).join(".Xauthority").as_str().to_owned())
		}),
		Err(env::VarError::NotUnicode(_)) => Some(String::new()),
	};
	let xauthority = authority.map(|path| {
		if path.is_empty() || Path::new(&path).is_absolute() {
			path
		} else {
			space_dir.join(path.as_str()).as_str().to_owned()
		}
	});

	AppLaunchContext::Linux(LinuxLaunchContext {
		display: env::var("DISPLAY").ok(),
		wayland_display: env::var("WAYLAND_DISPLAY").ok(),
		xdg_runtime_dir: env::var("XDG_RUNTIME_DIR").ok(),
		xauthority,
	})
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn launcher_context(_: &SPath) -> AppLaunchContext {
	AppLaunchContext::None
}

fn retain_inherited_claim(path: &SPath) -> Result<File> {
	let fd = rustix::io::dup(std::io::stdin()).map_err(|err| format!("cannot retain inherited GUI claim: {err}"))?;
	let file = File::from(fd);
	let metadata = file.metadata().map_err(Error::custom_from_err)?;
	let expected = std::fs::symlink_metadata(path.as_str()).map_err(Error::custom_from_err)?;
	if !expected.is_file()
		|| metadata.dev() != expected.dev()
		|| metadata.ino() != expected.ino()
		|| metadata.uid() != rustix::process::geteuid().as_raw()
		|| metadata.mode() & 0o077 != 0
		|| metadata.nlink() != 1
	{
		return Err("GUI stdin is not the daemon's private instance claim".into());
	}
	file.try_lock()
		.map_err(|err| format!("cannot retain inherited GUI lock: {err}"))?;
	Ok(file)
}

async fn supervise_control(
	socket_path: SPath,
	info: ClientInfo,
	mut client: RouterClient,
	events: mpsc::Sender<ControlEvent>,
) {
	loop {
		let Some(mut activations) = client.take_app_activate_rx() else {
			tracing::error!("GUI control connection is missing its activation receiver");
			return;
		};
		while let Some(req) = activations.recv().await {
			let Ok(wait) = req.deadline.remaining() else {
				continue;
			};
			if matches!(
				tokio::time::timeout(wait, events.send(ControlEvent::Activate(req))).await,
				Ok(Err(_))
			) {
				return;
			}
		}
		drop(client);
		if events.send(ControlEvent::Disconnected).await.is_err() {
			return;
		}

		let mut delay = Duration::from_millis(100);
		loop {
			match crate::base_spawner::connect_role_or_spawn(&socket_path, info.clone(), ClientRole::AppControl).await {
				Ok(reconnected) => {
					client = reconnected;
					break;
				}
				Err(err) => tracing::warn!("GUI control reconnect failed: {err}"),
			}
			tokio::time::sleep(delay).await;
			delay = (delay * 2).min(Duration::from_secs(2));
		}
		if events.send(ControlEvent::Reconnected(client.clone())).await.is_err() {
			return;
		}
	}
}

async fn open_app(
	req: &AppOpenReq,
	control: &AppControl,
	resolver: &dyn SpaceResolver,
	claim_path: &SPath,
	log_path: &SPath,
) -> zc_router::Result<AppOpenResult> {
	let wait = req.deadline.remaining()?;
	let info = ClientInfo::from_space_dir(&req.space_dir).with_kind(ClientKind::App);
	let space_id = tokio::time::timeout(wait, resolver.resolve(&info))
		.await
		.map_err(|_| "app open expired while resolving the workspace")??;
	let activation = AppActivateReq {
		space_id,
		space_dir: req.space_dir.clone(),
		new_window: req.new_window,
		deadline: req.deadline,
	};

	let mut waiting_for_gui = false;
	loop {
		let wait = req.deadline.remaining().map_err(|err| {
			if waiting_for_gui {
				zc_router::Error::custom("GUI did not register before the app open deadline")
			} else {
				err
			}
		})?;
		if control.is_registered() {
			control.activate(activation).await?;
			return Ok(AppOpenResult::Activated);
		}

		match try_claim(claim_path)? {
			Some(_claim) if control.is_registered() => {
				control.activate(activation).await?;
				return Ok(AppOpenResult::Activated);
			}
			Some(_) if waiting_for_gui => {
				return Err("GUI released its instance claim before registering".into());
			}
			Some(claim) => {
				if !APP_RUN_ENABLED {
					return Err("fresh GUI launches are disabled until the private app entry point is wired".into());
				}
				let wait = req.deadline.remaining()?;
				let cmd = tokio::time::timeout(wait, prepare_launch(req))
					.await
					.map_err(|_| "app open expired while checking the graphical session")??;
				spawn_app(cmd, claim, log_path, req)?;
				return Ok(AppOpenResult::Spawned);
			}
			None => {
				waiting_for_gui = true;
				tokio::time::sleep(wait.min(REGISTRATION_POLL)).await;
			}
		}
	}
}

/// Keeps the lock inode in place so competing processes always lock the same file.
fn try_claim(path: &SPath) -> zc_router::Result<Option<File>> {
	use rustix::fs::{Mode, OFlags, open};

	let fd = open(
		path.as_str(),
		OFlags::RDWR | OFlags::CREATE | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
		Mode::RUSR | Mode::WUSR,
	)
	.map_err(|err| format!("cannot open GUI instance claim at {}: {err}", path.as_str()))?;
	let file = File::from(fd);
	let meta = file.metadata()?;
	if !meta.is_file()
		|| meta.uid() != rustix::process::geteuid().as_raw()
		|| meta.mode() & 0o077 != 0
		|| meta.nlink() != 1
	{
		return Err(format!(
			"GUI instance claim must be a private file owned by the daemon user: {}",
			path.as_str()
		)
		.into());
	}

	match file.try_lock() {
		Ok(()) => Ok(Some(file)),
		Err(TryLockError::WouldBlock) => Ok(None),
		Err(TryLockError::Error(err)) => {
			Err(format!("cannot lock GUI instance claim at {}: {err}", path.as_str()).into())
		}
	}
}

async fn prepare_launch(req: &AppOpenReq) -> zc_router::Result<Command> {
	let exe = std::env::current_exe()?;
	let mut cmd = match &req.launch_context {
		#[cfg(target_os = "macos")]
		AppLaunchContext::MacOs => {
			let uid = rustix::process::geteuid().as_raw();
			let status = Command::new("/bin/launchctl")
				.args(["print", &format!("gui/{uid}")])
				.stdin(Stdio::null())
				.stdout(Stdio::null())
				.stderr(Stdio::null())
				.kill_on_drop(true)
				.status()
				.await?;
			if !status.success() {
				return Err("no macOS graphical login session for the daemon user".into());
			}
			let mut cmd = Command::new("/bin/launchctl");
			cmd.arg("asuser").arg(uid.to_string()).arg(exe);
			cmd
		}
		#[cfg(target_os = "linux")]
		AppLaunchContext::Linux(context) => {
			let session = linux_session(context).await?;
			let mut cmd = Command::new(exe);
			session.apply(&mut cmd);
			cmd
		}
		_ => return Err("fresh GUI launch requires graphical context for this platform".into()),
	};

	cmd.args(["app", "--run"]).arg(&req.space_dir).current_dir(&req.space_dir);
	Ok(cmd)
}

fn spawn_app(mut cmd: Command, claim: File, log_path: &SPath, req: &AppOpenReq) -> zc_router::Result<()> {
	let log = OpenOptions::new()
		.create(true)
		.append(true)
		.open(log_path.as_str())
		.map_err(|err| format!("cannot open GUI log at {}: {err}", log_path.as_str()))?;

	// Stdin inherits the locked open file description. Neither process may explicitly
	// unlock it. The GUI keeps stdin open for its entire lifetime, including reconnects.
	cmd.stdin(Stdio::from(claim))
		.stdout(Stdio::from(log.try_clone()?))
		.stderr(Stdio::from(log));
	cmd.as_std_mut().process_group(0);
	req.deadline.remaining()?;
	let mut child = cmd.spawn().map_err(|err| format!("cannot spawn GUI: {err}"))?;
	drop(cmd);
	tokio::spawn(async move {
		match child.wait().await {
			Ok(status) if !status.success() => tracing::warn!("GUI exited with {status}"),
			Err(err) => tracing::warn!("failed to wait for GUI: {err}"),
			_ => {}
		}
	});
	Ok(())
}

#[cfg(target_os = "linux")]
enum LinuxSession<'a> {
	Wayland {
		display: &'a str,
		runtime_dir: Option<&'a str>,
	},
	X11 {
		display: &'a str,
		authority: &'a str,
	},
}

#[cfg(target_os = "linux")]
/// Applies the same graphical environment to the probe and the GUI child.
impl LinuxSession<'_> {
	fn apply(&self, cmd: &mut Command) {
		for name in [
			"DISPLAY",
			"WAYLAND_DISPLAY",
			"WAYLAND_SOCKET",
			"XDG_RUNTIME_DIR",
			"XAUTHORITY",
			"XDG_SESSION_TYPE",
		] {
			cmd.env_remove(name);
		}

		match self {
			Self::Wayland { display, runtime_dir } => {
				cmd.env("WAYLAND_DISPLAY", display).env("XDG_SESSION_TYPE", "wayland");
				if let Some(runtime_dir) = runtime_dir {
					cmd.env("XDG_RUNTIME_DIR", runtime_dir);
				}
			}
			Self::X11 { display, authority } => {
				cmd.env("DISPLAY", display)
					.env("XAUTHORITY", authority)
					.env("XDG_SESSION_TYPE", "x11");
			}
		}
	}
}

#[cfg(target_os = "linux")]
async fn linux_session(context: &zc_router::LinuxLaunchContext) -> zc_router::Result<LinuxSession<'_>> {
	use std::path::Path;
	use tokio::net::UnixStream;

	if let Some(display) = context.wayland_display.as_deref().filter(|value| !value.is_empty()) {
		let runtime_dir = context.xdg_runtime_dir.as_deref().filter(|dir| Path::new(dir).is_absolute());
		let display_path = Path::new(display);
		let socket = if display_path.is_absolute() {
			Some(SPath::from(display))
		} else if display_path.file_name().and_then(|name| name.to_str()) == Some(display) {
			runtime_dir.map(|dir| SPath::from(dir).join(display))
		} else {
			None
		};
		if let Some(socket) = socket
			&& matches!(
				tokio::time::timeout(Duration::from_millis(500), UnixStream::connect(&socket)).await,
				Ok(Ok(_))
			) {
			return Ok(LinuxSession::Wayland { display, runtime_dir });
		}
	}

	if let Some(display) = context.display.as_deref().filter(|value| !value.is_empty()) {
		let authority = context.xauthority.as_deref().unwrap_or("/dev/null");
		if !Path::new(authority).is_absolute() {
			return Err("XAUTHORITY must be passed as an absolute path".into());
		}
		let session = LinuxSession::X11 { display, authority };
		let mut probe = Command::new("xdpyinfo");
		session.apply(&mut probe);
		let status = probe
			.stdin(Stdio::null())
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.kill_on_drop(true)
			.status()
			.await
			.map_err(|err| format!("cannot check X11 display {display} with xdpyinfo: {err}"))?;
		if status.success() {
			return Ok(session);
		}
		return Err(format!("cannot connect to X11 display {display} with the supplied authorization").into());
	}

	Err("fresh GUI launch requires a reachable Wayland socket or a usable X11 display".into())
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[test]
	fn test_app_launch_try_claim_holds_until_last_handle_closes() -> Result<()> {
		// -- Setup & Fixtures
		let dir = simple_fs::current_dir()?
			.join(".tmp/tests-data")
			.join(".tmp")
			.join("test_app_launch_try_claim_holds_until_last_handle_closes");
		simple_fs::ensure_dir(&dir)?;
		let path = dir.join(format!("{}.lock", std::process::id()));

		// -- Exec
		let parent = try_claim(&path)?.ok_or("should acquire an unheld claim")?;
		let inherited = parent.try_clone()?;
		drop(parent);

		// -- Check
		assert!(try_claim(&path)?.is_none());
		drop(inherited);
		assert!(try_claim(&path)?.is_some());

		Ok(())
	}
}

// endregion: --- Tests

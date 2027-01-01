use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zc_core::model::Id;

/// Version of the role-aware socket handshake. The original workspace attach
/// has no version field and remains a separate wire variant.
pub const ROUTER_ROLE_VERSION: u16 = 3;

const MAX_APP_OPEN_WAIT: Duration = Duration::from_secs(30);

/// Determines which messages a socket connection can send or receive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientRole {
	Workspace,
	AppControl,
	Launcher,
}

/// Absolute Unix epoch deadline in milliseconds, shared by local processes.
///
/// Each process converts the remaining wall-clock duration to a local timer.
/// A daemon holding a queued request must check the absolute deadline again
/// before dispatch, since the wall clock can change during the wait.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AppDeadline(u64);

/// Input for the daemon's app-open policy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppOpenReq {
	pub space_dir: String,
	pub new_window: bool,
	pub deadline: AppDeadline,
	pub launch_context: AppLaunchContext,
}

/// Explicit launch context. The daemon validates it only for a fresh launch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AppLaunchContext {
	None,
	MacOs,
	Linux(LinuxLaunchContext),
}

/// The Linux environment fields the launcher may explicitly forward.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LinuxLaunchContext {
	pub display: Option<String>,
	pub wayland_display: Option<String>,
	pub xdg_runtime_dir: Option<String>,
	pub xauthority: Option<String>,
}

/// Acceptance by the daemon, not confirmation that a window is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppOpenResult {
	Spawned,
	Activated,
}

/// Activation sent to the registered GUI after workspace resolution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppActivateReq {
	pub space_id: Id,
	pub space_dir: String,
	pub new_window: bool,
	pub deadline: AppDeadline,
}

/// Construction and validation of app-control deadlines.
impl AppDeadline {
	pub fn after(wait: Duration) -> Result<Self> {
		if wait < Duration::from_millis(1) || wait > MAX_APP_OPEN_WAIT {
			return Err(Error::custom(
				"app open wait must be between 1 millisecond and 30 seconds",
			));
		}
		let deadline = SystemTime::now().checked_add(wait).ok_or("app open deadline overflow")?;
		let millis = deadline.duration_since(UNIX_EPOCH).map_err(Error::custom_from_err)?.as_millis();
		Ok(Self(u64::try_from(millis).map_err(Error::custom_from_err)?))
	}

	pub fn remaining(self) -> Result<Duration> {
		let deadline = UNIX_EPOCH
			.checked_add(Duration::from_millis(self.0))
			.ok_or("invalid app open deadline")?;
		let remaining = deadline
			.duration_since(SystemTime::now())
			.map_err(|_| Error::custom("app open request expired"))?;
		if remaining.is_zero() {
			return Err(Error::custom("app open request expired"));
		}
		if remaining > MAX_APP_OPEN_WAIT {
			return Err(Error::custom("app open deadline is more than 30 seconds away"));
		}
		Ok(remaining)
	}
}

/// Checks the request independently of the graphical session or filesystem.
impl AppOpenReq {
	pub(crate) fn validate(&self) -> Result<Duration> {
		if !Path::new(&self.space_dir).is_absolute() {
			return Err(Error::custom("app open requires an absolute workspace directory"));
		}
		self.deadline.remaining()
	}
}

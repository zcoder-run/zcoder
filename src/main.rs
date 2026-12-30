mod app_launch;
mod base_cmd;
mod base_spawner;
mod cmd;
mod error;

use crate::cmd::{CliCmd, SubCmd};
use clap::Parser as _;
pub use error::{Error, Result};
use simple_fs::SPath;
use tracing_appender::rolling::never;
use tracing_subscriber::EnvFilter;
use zc_common::dirs::{find_space_dir, space_log_file};
use zc_router::ClientInfo;
use zc_router::transport::socket_path;

const DEBUG_LOG: bool = true;

// -- Main
fn main() -> Result<()> {
	// -- Cmd parsing & Setup
	let cli_cmd = CliCmd::parse();
	let runtime = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.map_err(Error::custom_from_err)?;

	match cli_cmd.command {
		Some(SubCmd::App { run: Some(run), .. }) => app_launch::run_internal_app(run, &runtime),
		Some(SubCmd::App { new_window, .. }) => runtime.block_on(app_launch::request_app_open(new_window)),
		None if !cli_cmd.base && cli_cmd.prompt.is_none() && cli_cmd.dir.is_none() => {
			runtime.block_on(app_launch::request_app_open(false))
		}
		_ => runtime.block_on(run_cli(cli_cmd)),
	}
}

async fn run_cli(cli_cmd: CliCmd) -> Result<()> {

	if cli_cmd.base || matches!(cli_cmd.command, Some(SubCmd::Base)) {
		return base_cmd::run_base_cmd().await;
	}

	let from_dir = if let Some(dir) = cli_cmd.dir.as_deref() {
		SPath::from(dir)
	} else {
		simple_fs::current_dir()?
	};
	let space_dir = find_space_dir(&from_dir).unwrap_or(from_dir);

	// -- Setup debug tracing_subscriber
	// NOTE: need to keep the handle, otherwise dropped, and nothing get added to the file
	let _tracing_guard = if DEBUG_LOG {
		let log_file = space_log_file(&space_dir);
		let log_dir = log_file.parent().unwrap_or_else(|| space_dir.clone());
		let file_name = log_file.file_name().unwrap_or(zc_common::consts::DEBUG_LOG_FILE_NAME);
		let file_appender = never(log_dir.as_str(), file_name);
		let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);

		// Set up the subscriber with the file writer and log level
		tracing_subscriber::fmt()
			.with_writer(non_blocking)
			.with_env_filter(EnvFilter::new(
				"zcoder=debug,zc_tui=debug,zc_core=debug,zc_base=debug,aicost=debug",
			))
			.without_time()
			.with_ansi(false)
			.init();
		Some(_guard)
	} else {
		None
	};

	println!();

	let sock_path = socket_path();
	let client_info = ClientInfo::from_space_dir(space_dir.as_str());
	let client = base_spawner::connect_or_spawn(&sock_path, client_info).await?;

	// -- Running Tui application
	zc_tui::start_tui(client, cli_cmd.prompt).await?;

	Ok(())
}

// region:    --- Support

// endregion: --- Support

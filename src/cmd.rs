use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(version, about = "A simple CLI example")]
pub struct CliCmd {
	#[command(subcommand)]
	pub command: Option<SubCmd>,

	/// Start the base server
	#[arg(long)]
	pub base: bool,

	/// The optional prompt to process (if not provided, enters interactive loop)
	pub prompt: Option<String>,

	/// Optional directory path
	#[arg(short, long)]
	pub dir: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum SubCmd {
	/// Start the base server
	Base,

	/// Open the desktop app for the current directory
	#[command(
		long_about = "Open the desktop app for the current directory. By default, reuse the newest \
		surviving window opened with -n, or the initial window if none remains.\n\n\
		A fresh launch requires a macOS graphical login session or a usable Linux Wayland or X11 \
		session. X11 validation requires xdpyinfo. An already running app can be activated even if \
		the calling terminal has no display.\n\n\
		Success means the daemon accepted the request, not that a window is visible. Detached GUI \
		diagnostics are written to app.log in the base data directory."
	)]
	App {
		/// Open another window in the running app
		#[arg(short = 'n', long, conflicts_with = "run")]
		new_window: bool,

		#[arg(long, value_name = "WORKSPACE", hide = true)]
		run: Option<String>,
	},
}

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[test]
	fn test_cmd_base_subcommand() {
		let cmd = CliCmd::parse_from(["zc", "base"]);
		assert!(matches!(cmd.command, Some(SubCmd::Base)));
		assert!(!cmd.base);
	}

	#[test]
	fn test_cmd_base_flag() {
		let cmd = CliCmd::parse_from(["zc", "--base"]);
		assert!(cmd.base);
	}

	#[test]
	fn test_cmd_public_app() -> Result<()> {
		// -- Setup & Fixtures
		let cases = [(&["zc", "app"][..], false), (&["zc", "app", "-n"][..], true)];

		// -- Exec & Check
		for (args, expected) in cases {
			let cmd = CliCmd::try_parse_from(args.iter().copied())?;
			assert!(matches!(cmd.command, Some(SubCmd::App { new_window, run: None }) if new_window == expected));
		}

		Ok(())
	}

	#[test]
	fn test_cmd_private_app_run() -> Result<()> {
		// -- Setup & Fixtures
		let args = ["zc", "app", "--run", "/tmp/workspace"];

		// -- Exec
		let cmd = CliCmd::try_parse_from(args)?;

		// -- Check
		assert!(matches!(
			cmd.command,
			Some(SubCmd::App { run: Some(run), new_window: false }) if run == "/tmp/workspace"
		));
		assert!(CliCmd::try_parse_from(["zc", "app", "--run"]).is_err());
		assert!(CliCmd::try_parse_from(["zc", "app", "--run", "/tmp/workspace", "-n"]).is_err());
		Ok(())
	}

	#[test]
	fn test_cmd_default_client() {
		let cmd = CliCmd::parse_from(["zc", "hello world", "--dir", "/tmp"]);
		assert!(!cmd.base);
		assert!(cmd.command.is_none());
		assert_eq!(cmd.prompt.as_deref(), Some("hello world"));
		assert_eq!(cmd.dir.as_deref(), Some("/tmp"));
	}
}

// endregion: --- Tests

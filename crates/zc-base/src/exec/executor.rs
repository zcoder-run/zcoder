use crate::agent::resolve_main_template;
use crate::config::ConfigManager;
use crate::exec::{Error, Result, exec_air_chat};
use crate::model::{
	BenchBmc, EpochUs, ModelManager, RunBmc, RunEndState, RunForCreate, RunForUpdate, SpaceBmc, get_model_manager,
};
use crate::prompts;
use genai::chat::{ChatMessage, ChatRequest};
use simple_fs::SPath;
use udiffx::SecurityPolicy;
use value_ext::JsonValueExt;
use zc_common::event_base::new_mpsc_bounded;
use zc_common::hbs::HbsData;
use zc_core::exec::{ExecCmd, ExecCmdRx, ExecCmdTx, ExecEvent, ExecEventRx, ExecEventTx, ExecReq};
use zc_core::model::Id;

pub struct Executor {
	action_rx: ExecCmdRx,
	inner: ExecutorInner,
}

struct ExecutorInner {
	status_tx: ExecEventTx,
	// State needed for execution
	genai_client: genai::Client,
	base_prompt_data: HbsData,
	space_dir: SPath,
	model: Option<String>,
	config_manager: ConfigManager,
	script_engine: aiprog::ScriptEngine,
}

#[derive(Debug, Clone)]
pub struct ExecutorConfig {
	space_dir: SPath,
	zbase_dir: Option<SPath>,
	model: Option<String>,
}

impl Default for ExecutorConfig {
	fn default() -> Self {
		let space_dir = simple_fs::current_dir().unwrap_or_else(|_| SPath::from("."));
		Self {
			space_dir,
			zbase_dir: None,
			model: None,
		}
	}
}

impl ExecutorConfig {
	pub fn with_space_dir(mut self, space_dir: impl Into<SPath>) -> Self {
		self.space_dir = space_dir.into();
		self
	}

	/// Retained for compatibility. Prompt runs use the registered workspace directory.
	pub fn with_base_dir(self, _base_dir: impl Into<SPath>) -> Self {
		self
	}

	/// Overrides the `zc base` directory used to resolve the base config layers
	/// (`config-default.toml` and `config-user.toml`).
	pub fn with_zbase_dir(mut self, zbase_dir: impl Into<SPath>) -> Self {
		self.zbase_dir = Some(zbase_dir.into());
		self
	}

	pub fn with_model(mut self, model: impl Into<String>) -> Self {
		self.model = Some(model.into());
		self
	}
}

impl Executor {
	pub fn new(config: ExecutorConfig) -> Result<(Self, ExecCmdTx, ExecEventRx)> {
		let (action_tx, action_rx) = new_mpsc_bounded::<ExecReq>("executor_channel", 1000)?;
		let (status_tx, status_rx) = new_mpsc_bounded::<ExecEvent>("executor_channel", 1000)?;

		// -- Sync base assets, then load the base config layers
		let zbase_dir = match &config.zbase_dir {
			Some(zbase_dir) => zbase_dir.clone(),
			None => zc_common::dirs::zbase_dir()?,
		};
		zc_asset::update_zbase_assets(&zbase_dir)?;
		let config_manager = ConfigManager::from_zbase_dir(zbase_dir)?;

		let aip_registry = aiprog::AipRegistry::from_aip_modules()?;
		let script_engine = aiprog::ScriptEngine::builder().with_registry(aip_registry).build()?;

		// -- Build the base ai request
		let base_prompt_data = prompts::maestro_entry_data(&script_engine)?;

		Ok((
			Self {
				action_rx,
				inner: ExecutorInner {
					status_tx,
					genai_client: genai::Client::new()?,
					base_prompt_data,
					space_dir: config.space_dir,
					model: config.model,
					config_manager,
					script_engine,
				},
			},
			action_tx,
			status_rx,
		))
	}

	pub async fn start(self) -> Result<()> {
		let Self { mut action_rx, inner } = self;

		let mm = get_model_manager()?;

		while let Ok(action) = action_rx.recv().await {
			let ExecReq {
				space_id: assigned_space_id,
				cmd,
				accepted,
			} = action;
			let run = inner.create_prompt_run(mm, assigned_space_id, cmd).await;
			match run {
				Ok((space_id, run_id, prompt)) => {
					accepted.send(Ok(run_id));
					let _ = inner.handle_run_prompt(mm, space_id, run_id, prompt).await;
				}
				Err(err) => accepted.send(Err(err.to_string())),
			}
		}

		Ok(())
	}
}

impl ExecutorInner {
	async fn create_prompt_run(
		&self,
		mm: &ModelManager,
		assigned_space_id: Id,
		cmd: ExecCmd,
	) -> Result<(Id, Id, String)> {
		// -- Create in the DB
		let (space_id, bench_id, prompt) = match cmd {
			ExecCmd::RunPrompt(prompt) => {
				let space_id = if assigned_space_id == Id::default() {
					SpaceBmc::get_or_create_by_dir(mm, self.space_dir.as_str(), None).await?
				} else {
					assigned_space_id
				};
				let bench_id = BenchBmc::get_default(mm, space_id).await?.id;
				(space_id, bench_id, prompt)
			}
			ExecCmd::RunPromptForBench {
				space_id,
				bench_id,
				prompt,
			} => {
				if space_id != assigned_space_id || assigned_space_id == Id::default() {
					return Err(Error::custom("Prompt target does not match the attached workspace"));
				}
				(space_id, bench_id, prompt)
			}
		};
		let run_c = RunForCreate {
			space_id,
			bench_id,
			prompt: Some(prompt.clone()),
			answer: None,
		};
		let run_id = RunBmc::create(mm, run_c).await?;
		Ok((space_id, run_id, prompt))
	}

	async fn resolve_run_scope(&self, mm: &ModelManager, space_id: Id) -> Result<(SPath, String)> {
		let space = SpaceBmc::get(mm, space_id).await?;
		let base_dir = SPath::from(space.dir);
		let _ = zc_asset::update_space_dir(&base_dir);
		let active_config = self.config_manager.resolve_for_space_dir(space_id, &base_dir)?;
		let model_ref = self.model.as_deref().unwrap_or(active_config.maestro_model());
		let resolved_model = active_config.get_model(model_ref)?;
		Ok((base_dir, resolved_model))
	}

	async fn handle_run_prompt(
		&self,
		mm: &'static ModelManager,
		space_id: Id,
		run_id: Id,
		prompt: String,
	) -> Result<()> {
		// -- Prep clones for the async block to avoid moving `self`
		let status_tx = self.status_tx.clone();
		let base_prompt_data = &self.base_prompt_data;
		let genai_client = self.genai_client.clone(); // Assumes your client is cheaply cloneable (Arc-backed)
		let script_engine = self.script_engine.clone();

		// -- Resolve workspace directory and config dynamically
		let run_scope = self.resolve_run_scope(mm, space_id).await;

		// Use an async block with an explicit type annotation
		let block_result: Result<()> = async move {
			// -- Send RunStart
			let _ = status_tx.send(ExecEvent::RunStart(run_id)).await;
			let (base_dir, resolved_model) = run_scope?;

			// -- TODO: Load previous context from prog

			// -- Build Prompt / Context
			let template = resolve_main_template(mm, "maestro", space_id).await?;
			let system_prompt = prompts::maestro_entry_system(&template, base_prompt_data)?;
			let chat_req = ChatRequest::from_system(system_prompt).append_message(ChatMessage::user(prompt));

			// -- Execute Air Request
			let (res, _air_id) = exec_air_chat(
				mm,
				&genai_client,
				&resolved_model,
				chat_req,
				run_id,
				Some(space_id),
				None,
			)
			.await?;

			if let Some(raw_body) = res.captured_raw_body.as_ref() {
				let content = raw_body.x_pretty().unwrap_or_else(|e| e.to_string());
				let _ = zc_common::cache::save_file_cache("last-ai-02-response-raw.json", &content);
			}

			let ai_response = res
				.content
				.into_joined_texts()
				.ok_or_else(|| Error::custom("Should have response"))?;

			let _ = zc_common::cache::save_file_cache("last-ai-02-response-raw.md", &ai_response);

			// -- Process UDIFFX
			let (file_changes, other_content) = udiffx::extract_file_changes(&ai_response, true)?;
			// TODO: need to give the custom security policy
			let policy = SecurityPolicy::from_writable_dirs([base_dir.clone()]);
			let _change_statuses = udiffx::apply_file_changes(&base_dir, file_changes, policy).inspect_err(|err| {
				tracing::warn!(
					"UDIFFX application failed for run {run_id}, workspace {space_id}, base dir {base_dir}

				 {err}",
				);
			})?;
			let raw_answer = other_content.unwrap_or_default();

			// -- Process AIPROG
			let (aiprog_scripts, mut answer) = extract_aiprog_scripts(&raw_answer);

			for lua_script in aiprog_scripts {
				// -- Creating the RunningContext
				let mut running_context = aiprog::RunningContext::default();
				// DirContext
				running_context.insert(create_dir_context(&base_dir).inspect_err(|err| {
					tracing::warn!(
						"AIPROG directory context failed for run {run_id}, workspace {space_id}, base dir {}: {err}",
						base_dir.as_str()
					);
				})?);
				// AiContext
				running_context.insert(
					aiprog::AiContext::default()
						.with_genai_client(genai_client.clone())
						.with_default_model(resolved_model.clone()),
				);

				let outcome_text =
					run_lua_script(&script_engine, &lua_script, running_context)
						.await
						.inspect_err(|err| {
							tracing::warn!(
								"AIPROG execution failed for run {run_id}, workspace {space_id}, base dir {}: {err}",
								base_dir.as_str()
							);
						})?;

				if !answer.trim().is_empty() {
					answer.push_str("\n\n");
				}
				answer.push_str(&outcome_text);
			}

			// -- Store response
			let end_time = EpochUs::now();
			RunBmc::update(
				mm,
				run_id,
				RunForUpdate {
					answer: Some(answer.clone()),
					end: Some(end_time),
					end_state: Some(RunEndState::Success.to_string()),
					..Default::default()
				},
			)
			.await?;

			// -- send the status event
			let _ = status_tx.send(ExecEvent::RunEnd(run_id)).await;

			Ok(()) // Explicitly return Ok from the async block
		}
		.await;

		// -- Handle error using your TODO pattern
		if let Err(err) = block_result {
			let end_time = EpochUs::now();
			RunBmc::update(
				mm,
				run_id,
				RunForUpdate {
					error: Some(err.to_string()),
					end: Some(end_time),
					end_state: Some(RunEndState::Error.to_string()),
					..Default::default()
				},
			)
			.await?;

			let _ = self.status_tx.send(ExecEvent::RunError(run_id)).await;

			// Optionally return the error or return Ok(()) depending on requirements
			return Err(err);
		}

		Ok(())
	}
}

// region:    --- Support

/// Runs an aiprog Lua script and returns the formatted outcome text.
///
/// The `ScriptEngine::exec` future is `Send` (aiprog enables the `mlua` `send` feature),
/// so it is awaited directly from the calling `tokio::spawn` task, with no blocking call.
/// Engine failures return `Err`, while script errors are formatted into the returned text.
async fn run_lua_script(
	script_engine: &aiprog::ScriptEngine,
	lua_script: &str,
	running_context: aiprog::RunningContext,
) -> Result<String> {
	let outcome = script_engine.exec(lua_script, running_context).await?;
	let text = match outcome.result {
		Ok(val) => format_lua_outcome_value(val),
		Err(err) => format_lua_outcome_error(&err),
	};
	Ok(text)
}

fn create_dir_context(base_dir: &SPath) -> Result<aiprog::DirContext> {
	let _ = simple_fs::ensure_dir(base_dir);
	(|| -> core::result::Result<_, _> {
		let base_dir_str = base_dir.as_str();
		let read_policy = aiprog::PathPolicy::new([base_dir_str], aiprog::AbsolutePathPolicy::Allow)?;
		let write_policy = aiprog::PathPolicy::new([base_dir_str], aiprog::AbsolutePathPolicy::Allow)?;
		aiprog::DirContext::new(base_dir_str, read_policy, write_policy)
	})()
	.map_err(super::Error::custom_from_err)
}

fn extract_aiprog_scripts(content: &str) -> (Vec<String>, String) {
	let parts = markex::tag::extract(content, &["AIPROG"], true);
	let mut scripts = Vec::new();
	let mut text_parts = Vec::new();

	for part in parts.parts() {
		match part {
			markex::tag::Part::TagElem(elem) => {
				let trimmed = elem.content.trim();
				if !trimmed.is_empty() {
					scripts.push(trimmed.to_string());
				}
			}
			markex::tag::Part::Text(txt) => {
				text_parts.push(txt.as_str());
			}
		}
	}

	(scripts, text_parts.join("").trim().to_string())
}

fn format_lua_outcome_value(val: serde_json::Value) -> String {
	match val {
		serde_json::Value::String(s) => s,
		other => zc_common::yaml::json_to_yaml_string(&other).unwrap_or_else(|_| other.to_string()),
	}
}

fn format_lua_outcome_error(err: &aiprog::Error) -> String {
	super::Error::from(err).to_string()
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::*;
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	#[tokio::test]
	async fn test_exec_resolve_run_scope_after_workspace_switch() -> Result<()> {
		// -- Setup & Fixtures
		let root =
			SPath::from_std_path_buf(std::env::temp_dir().join(format!("zc_exec_scope_{}", uuid::Uuid::new_v4())))?;
		let old_space = root.join("old-space");
		let new_space = root.join("new-space");
		simple_fs::ensure_dir(&old_space)?;
		simple_fs::ensure_dir(&new_space)?;
		let mm = get_model_manager()?;
		let old_id = SpaceBmc::get_or_create_by_dir(mm, old_space.as_str(), None).await?;
		let new_id = SpaceBmc::get_or_create_by_dir(mm, new_space.as_str(), None).await?;
		let zbase_dir = root.join("zbase");
		let config = ExecutorConfig::default()
			.with_space_dir(old_space.clone())
			.with_base_dir(old_space)
			.with_zbase_dir(zbase_dir.clone());
		let (executor, _tx, _rx) = Executor::new(config)?;
		std::fs::write(
			zbase_dir.join("config-user.toml"),
			"[workspace]\nworking_dir = \"stale-dir\"\n",
		)?;

		// -- Exec & Check
		let (legacy_id, _, _) = executor
			.inner
			.create_prompt_run(mm, Id::default(), ExecCmd::RunPrompt("first workspace".into()))
			.await?;
		assert_eq!(legacy_id, old_id);
		let (attached_id, _, _) = executor
			.inner
			.create_prompt_run(mm, new_id, ExecCmd::RunPrompt("second workspace".into()))
			.await?;
		assert_eq!(attached_id, new_id);
		for space_id in [legacy_id, attached_id] {
			let (base_dir, _) = executor.inner.resolve_run_scope(mm, space_id).await?;
			assert_eq!(base_dir, SPath::from(SpaceBmc::get(mm, space_id).await?.dir));
		}
		std::fs::remove_dir_all(&root)?;
		Ok(())
	}

	#[test]
	fn test_exec_extract_aiprog_scripts_simple() -> Result<()> {
		// -- Setup & Fixtures
		let content = "Here is the plan:\n<AIPROG>\nlocal x = 1 + 2\nreturn x\n</AIPROG>\nDone.";

		// -- Exec
		let (scripts, text) = extract_aiprog_scripts(content);

		// -- Check
		let first_script = scripts.first().ok_or("Should have one script")?;
		assert_eq!(first_script, "local x = 1 + 2\nreturn x");
		assert_eq!(text, "Here is the plan:\n\nDone.");
		Ok(())
	}

	#[test]
	fn test_exec_extract_aiprog_scripts_none() -> Result<()> {
		// -- Setup & Fixtures
		let content = "No aiprog tag here.";

		// -- Exec
		let (scripts, text) = extract_aiprog_scripts(content);

		// -- Check
		assert!(scripts.is_empty());
		assert_eq!(text, "No aiprog tag here.");
		Ok(())
	}

	#[test]
	fn test_exec_format_lua_outcome_value_string() -> Result<()> {
		// -- Setup & Fixtures
		let val = serde_json::Value::String("hello world\nsecond line".to_string());

		// -- Exec
		let formatted = format_lua_outcome_value(val);

		// -- Check
		assert_eq!(formatted, "hello world\nsecond line");
		Ok(())
	}

	#[test]
	fn test_exec_format_lua_outcome_value_object() -> Result<()> {
		// -- Setup & Fixtures
		let val = serde_json::json!({
			"status": "ok",
			"code": 200
		});

		// -- Exec
		let formatted = format_lua_outcome_value(val);

		// -- Check
		assert!(formatted.contains("status: ok"));
		assert!(formatted.contains("code: 200"));
		Ok(())
	}

	#[test]
	fn test_exec_format_lua_outcome_error_with_surround() -> Result<()> {
		// -- Setup & Fixtures
		let script = "local x = 1\nlocal y = undefined_function()\nreturn y";
		let details = aiprog::LuaErrorDetails::new(
			std::sync::Arc::from(script),
			Some(2),
			"attempt to call a nil value (global 'undefined_function')",
			None,
		);
		let err = aiprog::Error::LuaScript(details);

		// -- Exec
		let formatted = format_lua_outcome_error(&err);

		// -- Check
		assert!(formatted.contains("Lua Error (line 2): attempt to call a nil value"));
		assert!(formatted.contains("```lua"));
		Ok(())
	}

	#[test]
	fn test_exec_format_lua_outcome_error_simple() -> Result<()> {
		// -- Setup & Fixtures
		let details =
			aiprog::LuaErrorDetails::new(std::sync::Arc::from("test"), None, "global variable not found", None);
		let err = aiprog::Error::LuaScript(details);

		// -- Exec
		let formatted = format_lua_outcome_error(&err);

		// -- Check
		assert_eq!(formatted, "Lua Error: global variable not found");
		Ok(())
	}

	#[test]
	fn test_exec_format_lua_outcome_error_engine_custom() -> Result<()> {
		// -- Setup & Fixtures
		let raw_msg = "runtime error: script:5: attempt to index a number value\nstack traceback:\n\tscript:5: in main";
		let err = aiprog::Error::Engine(aiprog::EngineError::Custom(raw_msg.to_string()));

		// -- Exec
		let formatted = format_lua_outcome_error(&err);

		// -- Check
		assert_eq!(formatted, raw_msg);
		Ok(())
	}

	#[test]
	fn test_exec_new_initializes_base_config() -> Result<()> {
		// -- Setup & Fixtures
		let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
		let temp_dir = std::env::temp_dir().join(format!("zc_exec_test_{nanos}"));
		std::fs::create_dir_all(&temp_dir)?;
		let temp_spath = SPath::from_std_path_buf(temp_dir.clone())?;

		// -- Exec
		let config = ExecutorConfig::default()
			.with_space_dir(temp_spath.clone())
			.with_base_dir(temp_spath.join("demo"))
			.with_zbase_dir(temp_spath.join("zbase"));
		let (executor, _tx, _rx) = Executor::new(config)?;

		// -- Check
		let active_config = executor.inner.config_manager.get_config();
		assert_eq!(active_config.maestro_model(), "$small");
		let resolved_model = active_config.get_model(active_config.maestro_model())?;
		assert_eq!(resolved_model, "gpt-6-luna");

		// -- Clean
		let _ = std::fs::remove_dir_all(&temp_dir);
		Ok(())
	}

	#[test]
	fn test_exec_config_recovery_on_deletion() -> Result<()> {
		// -- Setup & Fixtures
		let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
		let temp_dir = std::env::temp_dir().join(format!("zc_exec_recovery_test_{nanos}"));
		std::fs::create_dir_all(&temp_dir)?;
		let temp_spath = SPath::from_std_path_buf(temp_dir.clone())?;
		let zbase_dir = temp_spath.join("zbase");

		let config = ExecutorConfig::default()
			.with_space_dir(temp_spath.clone())
			.with_zbase_dir(zbase_dir.clone());
		let (executor, _tx, _rx) = Executor::new(config)?;

		let config_path = zbase_dir.join("config-user.toml");
		assert!(config_path.exists());

		// Modify config
		let custom_toml = r#"
[maestro]
model = "$big"

[model_sizes]
big = "custom-model"
"#;
		std::fs::write(&config_path, custom_toml)?;
		assert!(executor.inner.config_manager.refresh_if_modified()?);
		assert_eq!(
			executor.inner.config_manager.get_config().get_model("$big")?,
			"custom-model"
		);

		// Delete config file to simulate manual deletion
		let _ = std::fs::remove_file(&config_path);
		assert!(!config_path.exists());

		// Simulate base asset sync and refresh as done at base startup and per run
		let _ = zc_asset::update_zbase_assets(&zbase_dir);
		let reloaded = executor.inner.config_manager.refresh_if_modified()?;
		assert!(reloaded);
		assert!(config_path.exists());

		// Check defaults are restored
		let restored_config = executor.inner.config_manager.get_config();
		assert_eq!(restored_config.maestro_model(), "$small");
		assert_eq!(restored_config.get_model("$small")?, "gpt-6-luna");

		// -- Clean
		let _ = std::fs::remove_dir_all(&temp_dir);
		Ok(())
	}

	#[test]
	fn test_exec_new_does_not_create_space_dir_under_zbase() -> Result<()> {
		// -- Setup & Fixtures
		let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
		let temp_dir = std::env::temp_dir().join(format!("zc_exec_no_space_under_zbase_{nanos}"));
		std::fs::create_dir_all(&temp_dir)?;
		let temp_spath = SPath::from_std_path_buf(temp_dir.clone())?;
		let zbase_dir = temp_spath.join("zbase");

		// -- Exec
		let config = ExecutorConfig::default()
			.with_space_dir(zbase_dir.clone())
			.with_zbase_dir(zbase_dir.clone());
		let (_executor, _tx, _rx) = Executor::new(config)?;

		// -- Check
		assert!(
			!zbase_dir.join(".zcoder").exists(),
			".zcoder must not be created under zbase_dir"
		);
		assert!(zbase_dir.join("config-default.toml").exists());
		assert!(zbase_dir.join("config-user.toml").exists());

		// -- Clean
		let _ = std::fs::remove_dir_all(&temp_dir);
		Ok(())
	}
}

// endregion: --- Tests

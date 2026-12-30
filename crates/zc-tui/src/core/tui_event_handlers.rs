use crate::Result;
use crate::core::TuiState;
use crate::core::event::{AppActionEvent, TuiEvent, TuiTx};
use crate::core::prompter_keys::{PrompterAction, is_send_key, map_prompter_key};
use crate::core::tui_state::{PromptSubmit, StateProcessor};
use crate::core::types::ScrollIden;
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::layout::Position;
use zc_core::exec::{ExecCmd, ExecEvent};
use zc_core::model::{Aixc, EntityAction, EntityType, ModelChangeEvent};
use zc_router::{RouterClient, aixc_get, bench_get_default, run_latest_for_bench, submit_prompt};

/// return `true` if needs quit
pub async fn handle_tui_event(
	state: &mut TuiState,
	tui_tx: &TuiTx,
	client: &RouterClient,
	app_event: TuiEvent,
) -> Result<bool> {
	let should_quit = match app_event {
		TuiEvent::Term(term_event) => {
			handle_term_event(state, tui_tx, term_event).await;
			false
		}

		TuiEvent::Action(action) => {
			if handle_app_action(state, client, action).await? {
				return Ok(true);
			}
			false
		}

		TuiEvent::Exec(status) => {
			handle_exec_status(state, client, status).await;
			false
		}

		TuiEvent::Model(model_event) => {
			handle_model_event(state, client, model_event).await?;
			false
		}

		TuiEvent::Tick(ts) => {
			StateProcessor::apply_tick(state, ts);
			false
		}

		TuiEvent::DoRedraw => false,
	};

	StateProcessor::process_sys_metrics(state, client).await;

	Ok(should_quit)
}

pub async fn handle_term_event(state: &mut TuiState, tui_tx: &TuiTx, term_event: Event) {
	match term_event {
		Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
			KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
				let _ = tui_tx.send(TuiEvent::Action(AppActionEvent::Quit)).await;
			}
			KeyCode::F(2) => {
				state.toggle_show_sys_states();
				let _ = tui_tx.send(TuiEvent::DoRedraw).await;
			}
			KeyCode::Home if key.modifiers.contains(KeyModifiers::CONTROL) => {
				state.set_scroll(ScrollIden::AnswerContent, 0);
			}
			KeyCode::End if key.modifiers.contains(KeyModifiers::CONTROL) => {
				state.set_scroll(ScrollIden::AnswerContent, u16::MAX);
			}
			_ if is_send_key(&key) => match StateProcessor::submit_prompt(state) {
				PromptSubmit::Quit => {
					let _ = tui_tx.send(TuiEvent::Action(AppActionEvent::Quit)).await;
				}
				PromptSubmit::Run(text) => {
					let _ = tui_tx.send(TuiEvent::Action(AppActionEvent::RunPrompt(text))).await;
				}
				PromptSubmit::Newline | PromptSubmit::Ignored => {}
			},
			KeyCode::PageUp => {
				state.dec_scroll(ScrollIden::AnswerContent, 5);
			}
			KeyCode::PageDown => {
				state.inc_scroll(ScrollIden::AnswerContent, 5);
			}
			_ => {
				if let Some(action) = map_prompter_key(&key) {
					match action {
						PrompterAction::Copy => StateProcessor::copy_prompt(state),
						PrompterAction::Paste => StateProcessor::paste_from_clipboard(state),
						other => state.prompter_mut().apply(&other),
					}
				}
			}
		},
		Event::Mouse(mouse_event) => {
			let pos = Position::new(mouse_event.column, mouse_event.row);
			if let Some(iden) = state.scroll_zones().find_zone_for_pos(pos) {
				match mouse_event.kind {
					MouseEventKind::ScrollUp => {
						state.dec_scroll(iden, 2);
					}
					MouseEventKind::ScrollDown => {
						state.inc_scroll(iden, 2);
					}
					_ => {}
				}
			}
		}
		Event::Paste(text) => state.prompter_mut().insert_str(&text),
		_ => {}
	}
}

pub async fn handle_app_action(state: &mut TuiState, client: &RouterClient, action: AppActionEvent) -> Result<bool> {
	match action {
		AppActionEvent::Quit => Ok(true),
		AppActionEvent::RunPrompt(prompt) => {
			let result = match bench_get_default(client).await {
				Ok(bench) => {
					if state.default_bench_id() != Some(bench.id) {
						StateProcessor::select_default_bench(state, bench.id);
						refresh_latest_result(state, client).await;
					}
					submit_prompt(
						client,
						ExecCmd::RunPromptForBench {
							space_id: bench.space_id,
							bench_id: bench.id,
							prompt: prompt.clone(),
						},
					)
					.await
				}
				Err(err) => Err(err),
			};
			match result {
				Ok(run_id) => state.set_submitted_run_id(Some(run_id)),
				Err(err) => {
					tracing::warn!("Failed to send prompt: {err}");
					StateProcessor::apply_prompt_send_error(state, prompt, err.to_string());
				}
			}
			Ok(false)
		}
	}
}

pub async fn handle_exec_status(state: &mut TuiState, client: &RouterClient, status: ExecEvent) {
	let run_id = match status {
		ExecEvent::RunStart(id) | ExecEvent::RunEnd(id) | ExecEvent::RunError(id) => id,
	};
	if state.submitted_run_id() != Some(run_id) {
		return;
	}

	if matches!(status, ExecEvent::RunStart(_)) {
		if state.latest_run_id() != Some(run_id) {
			refresh_latest_result(state, client).await;
		}
		if state.latest_run_id() == Some(run_id) && !state.latest_run_ended() {
			if state.ai_work_info().is_none() {
				StateProcessor::apply_run_start(state);
			}
			state.set_status(format!("Sending to AI (run: {run_id})..."));
		}
		return;
	}

	state.set_submitted_run_id(None);
	refresh_latest_result(state, client).await;
	if state.latest_run_id() == Some(run_id) {
		if matches!(status, ExecEvent::RunError(_)) {
			let error = state.last_error().unwrap_or("Error").to_string();
			StateProcessor::apply_run_error(state, error);
		} else {
			StateProcessor::apply_run_end(state);
		}
	} else {
		state.set_waiting(false);
		state.set_status("Idle".to_string());
	}
}

pub async fn refresh_default_result(state: &mut TuiState, client: &RouterClient) {
	match bench_get_default(client).await {
		Ok(bench) => {
			StateProcessor::select_default_bench(state, bench.id);
			refresh_latest_result(state, client).await;
		}
		Err(err) => tracing::warn!("Failed to read the active default bench: {err}"),
	}
}

pub async fn handle_model_event(
	state: &mut TuiState,
	client: &RouterClient,
	model_event: ModelChangeEvent,
) -> Result<()> {
	if model_event.entity == EntityType::Space
		&& model_event.action == EntityAction::Updated
		&& client.space_id().is_some_and(|id| model_event.rel_ids.space_id == Some(id))
	{
		refresh_default_result(state, client).await;
		return Ok(());
	}

	let Some(bench_id) = state.default_bench_id() else {
		return Ok(());
	};
	if model_event.bench_id != Some(bench_id) {
		return Ok(());
	}

	match model_event.entity {
		EntityType::Run => refresh_latest_result(state, client).await,
		EntityType::Aixc => {
			if let Some(run_id) = state.latest_run_id()
				&& model_event.rel_ids.run_id == Some(run_id)
				&& model_event.action != EntityAction::Deleted
				&& let Some(air_id) = model_event.id
			{
				match aixc_get(client, air_id).await {
					Ok(Some(air)) if air.run_id == run_id => apply_aixc_state(state, &air),
					Ok(_) => (),
					Err(err) => tracing::warn!("Failed to refresh AI work: {err}"),
				}
			}
		}
		_ => (),
	}
	Ok(())
}

// region:    --- Support

async fn refresh_latest_result(state: &mut TuiState, client: &RouterClient) {
	let Some(bench_id) = state.default_bench_id() else {
		return;
	};
	match run_latest_for_bench(client, bench_id).await {
		Ok(run) => StateProcessor::apply_latest_run(state, run),
		Err(err) => tracing::warn!("Failed to read the latest run for bench {bench_id}: {err}"),
	}
}

/// Applies an Air row change to the TUI state by projecting it into the AI work
/// started or done phase.
fn apply_aixc_state(state: &mut TuiState, air: &Aixc) {
	let model = air.model_ov.clone().or(air.model_upstream.clone());
	let start_us = air.ai_start.or(air.start).unwrap_or(air.ctime).as_i64();

	if air.end.is_some() || air.ai_end.is_some() || air.end_state.is_some() {
		let duration_us = air.ai_end.or(air.end).map(|end| (end.as_i64() - start_us).max(0));
		let token_in = air.token_in.map(|v| v as u32);
		let token_out = air.token_out.map(|v| v as u32);
		let token_reason = air.token_reason.map(|v| v as u32);
		StateProcessor::apply_ai_done(state, model, duration_us, air.cost, (token_in, token_out, token_reason));
	} else if !state.latest_run_ended() {
		StateProcessor::apply_ai_start(state, model, start_us);
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;
	use crate::core::_test_support::{start_router_with_scoped_stub, start_router_with_stub};
	use crossterm::event::{KeyEvent, KeyEventState};
	use zc_base::model::{AixcBmc, BenchBmc, ModelManager, RunBmc, SpaceBmc, get_model_manager};
	use zc_common::event_base::new_mpsc_bounded;

	#[tokio::test]
	async fn test_core_tui_event_handlers_f2_toggle() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(None);
		let (tui_tx, mut rx) = new_mpsc_bounded("test_tui", 10)?;
		let client = start_router_with_stub()?;

		let f2_event = TuiEvent::Term(Event::Key(KeyEvent {
			code: KeyCode::F(2),
			modifiers: KeyModifiers::empty(),
			kind: KeyEventKind::Press,
			state: KeyEventState::empty(),
		}));

		// -- Exec
		assert!(!state.show_sys_states());
		let quit = handle_tui_event(&mut state, &tui_tx, &client, f2_event.clone()).await?;

		// -- Check
		assert!(!quit);
		assert!(state.show_sys_states());
		assert!(state.memory() > 0);
		assert!(state.db_memory() > 0);
		let received = rx.recv().await?;
		assert!(matches!(received, TuiEvent::DoRedraw));

		// -- Exec (Toggle back)
		let quit = handle_tui_event(&mut state, &tui_tx, &client, f2_event).await?;

		// -- Check
		assert!(!quit);
		assert!(!state.show_sys_states());
		let received = rx.recv().await?;
		assert!(matches!(received, TuiEvent::DoRedraw));

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_model_event_refreshes_sys_metrics() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(None);
		state.set_show_sys_states(true);
		let (tui_tx, _) = new_mpsc_bounded("test_tui", 10)?;
		let client = start_router_with_stub()?;

		let model_event = TuiEvent::Model(zc_core::model::ModelChangeEvent::new(
			zc_core::model::EntityType::Run,
			zc_core::model::EntityAction::Created,
			None,
			zc_core::model::RelIds::default(),
		));

		// -- Exec
		let quit = handle_tui_event(&mut state, &tui_tx, &client, model_event).await?;

		// -- Check
		assert!(!quit);
		assert!(state.memory() > 0);
		assert!(state.db_memory() > 0);

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_exec_run_error() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(None);
		state.set_waiting(true);
		state.set_status("Sending to AI...".to_string());

		let mm = get_model_manager()?;
		let fixture = run_fixture(mm, "/tmp/zc-test-tui-exec-run-error").await?;
		let client = start_router_with_scoped_stub(fixture.space_id)?;
		StateProcessor::select_default_bench(&mut state, fixture.bench_id);
		let run_id = RunBmc::create(
			mm,
			zc_core::model::RunForCreate {
				prompt: Some("Run error test".to_string()),
				answer: None,
				..fixture
			},
		)
		.await?;
		RunBmc::update(
			mm,
			run_id,
			zc_core::model::RunForUpdate {
				error: Some("Script runtime failure".to_string()),
				..Default::default()
			},
		)
		.await?;
		state.set_submitted_run_id(Some(run_id));

		// -- Exec
		handle_exec_status(&mut state, &client, ExecEvent::RunError(run_id)).await;

		// -- Check
		assert!(!state.is_waiting());
		assert_eq!(state.status(), "Error");
		assert_eq!(state.last_error(), Some("Script runtime failure"));

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_model_event_with_run_error() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(None);
		let (tui_tx, _) = new_mpsc_bounded("test_tui", 10)?;

		let mm = get_model_manager()?;
		let fixture = run_fixture(mm, "/tmp/zc-test-tui-model-event-run-error").await?;
		let client = start_router_with_scoped_stub(fixture.space_id)?;
		StateProcessor::select_default_bench(&mut state, fixture.bench_id);
		let bench_id = fixture.bench_id;
		let run_id = RunBmc::create(
			mm,
			zc_core::model::RunForCreate {
				prompt: Some("Run error model event test".to_string()),
				answer: None,
				..fixture
			},
		)
		.await?;
		RunBmc::update(
			mm,
			run_id,
			zc_core::model::RunForUpdate {
				error: Some("Syntax error in script".to_string()),
				..Default::default()
			},
		)
		.await?;

		let model_event = TuiEvent::Model(zc_core::model::ModelChangeEvent::new_with_bench(
			zc_core::model::EntityType::Run,
			zc_core::model::EntityAction::Updated,
			Some(run_id),
			zc_core::model::RelIds::default(),
			Some(bench_id),
		));

		// -- Exec
		let quit = handle_tui_event(&mut state, &tui_tx, &client, model_event).await?;

		// -- Check
		assert!(!quit);
		assert_eq!(state.last_error(), Some("Syntax error in script"));

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_model_event_aixc_lifecycle() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(None);
		let (tui_tx, _) = new_mpsc_bounded("test_tui", 10)?;
		let client = start_router_with_stub()?;

		let mm = get_model_manager()?;

		let fixture = run_fixture(mm, "/tmp/zc-test-tui-aixc-lifecycle").await?;
		let bench_id = fixture.bench_id;
		let run_id = RunBmc::create(
			mm,
			zc_core::model::RunForCreate {
				prompt: Some("AI request test".to_string()),
				answer: None,
				..fixture
			},
		)
		.await?;
		StateProcessor::select_default_bench(&mut state, bench_id);
		StateProcessor::apply_latest_run(&mut state, Some(RunBmc::get(mm, run_id).await?));

		let air_c = zc_core::model::AirForCreate {
			run_id,
			space_id: None,
			label: Some("test_call".to_string()),
			model_ov: Some("gemini-2.5-flash".to_string()),
			model_upstream: None,
			prompt_json: None,
			answer_json: None,
			usage_json: None,
			token_in: None,
			token_out: None,
			token_reason: None,
			token_cache_hit: None,
			token_cache_write: None,
			cost: None,
			error: None,
			end_state: None,
			start: Some(1_000_000.into()),
			ai_start: Some(1_000_000.into()),
			ai_end: None,
			end: None,
		};
		let air_id = AixcBmc::create_next(mm, run_id, air_c).await?;

		// -- Exec: Aixc model change (In Progress)
		let model_event = TuiEvent::Model(zc_core::model::ModelChangeEvent::new_with_bench(
			zc_core::model::EntityType::Aixc,
			zc_core::model::EntityAction::Created,
			Some(air_id),
			zc_core::model::RelIds {
				run_id: Some(run_id),
				space_id: None,
			},
			Some(bench_id),
		));
		handle_tui_event(&mut state, &tui_tx, &client, model_event).await?;

		// -- Check: AI work info running
		let info = state.ai_work_info().ok_or("should have ai work info")?;
		assert!(info.is_running);
		assert_eq!(info.model.as_deref(), Some("gemini-2.5-flash"));

		// -- Exec: Tick
		handle_tui_event(&mut state, &tui_tx, &client, TuiEvent::Tick(2_500_000)).await?;

		// -- Setup: Update Aixc to Done with tokens
		AixcBmc::update(
			mm,
			air_id,
			zc_core::model::AirForUpdate {
				ai_end: Some(3_500_000.into()),
				end: Some(3_500_000.into()),
				cost: Some(0.0125),
				token_in: Some(512),
				token_out: Some(128),
				token_reason: Some(64),
				end_state: Some("success".to_string()),
				..Default::default()
			},
		)
		.await?;

		// -- Exec: Aixc model change (Done)
		let model_event = TuiEvent::Model(zc_core::model::ModelChangeEvent::new_with_bench(
			zc_core::model::EntityType::Aixc,
			zc_core::model::EntityAction::Updated,
			Some(air_id),
			zc_core::model::RelIds {
				run_id: Some(run_id),
				space_id: None,
			},
			Some(bench_id),
		));
		handle_tui_event(&mut state, &tui_tx, &client, model_event).await?;

		// -- Check: AI work info completed with token counts, duration, and cost
		let info = state.ai_work_info().ok_or("should have ai work info")?;
		assert!(!info.is_running);
		assert_eq!(info.model.as_deref(), Some("gemini-2.5-flash"));
		assert_eq!(info.duration.as_deref(), Some("2s 500ms"));
		assert_eq!(info.cost, Some(0.0125));
		assert_eq!(info.input_tokens, Some(512));
		assert_eq!(info.output_tokens, Some(128));
		assert_eq!(info.reasoning_tokens, Some(64));

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_paste_inserts_text() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(None);
		let (tui_tx, _) = new_mpsc_bounded("test_tui", 10)?;

		// -- Exec
		handle_term_event(&mut state, &tui_tx, Event::Paste("a\r\nb\tc".to_string())).await;

		// -- Check
		assert_eq!(state.prompter().text(), "a\nb    c");

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_enter_queues_run_prompt() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(Some("  hello world  ".to_string()));
		let (tui_tx, mut rx) = new_mpsc_bounded("test_tui", 10)?;
		let enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

		// -- Exec
		handle_term_event(&mut state, &tui_tx, enter).await;

		// -- Check
		let received = rx.recv().await?;
		assert!(matches!(
			received,
			TuiEvent::Action(AppActionEvent::RunPrompt(ref prompt)) if prompt == "hello world"
		));
		assert_eq!(state.prompter().text(), "");

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_shift_enter_inserts_newline() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(Some("ab".to_string()));
		let (tui_tx, _) = new_mpsc_bounded("test_tui", 10)?;
		let shift_enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));

		// -- Exec
		handle_term_event(&mut state, &tui_tx, shift_enter).await;

		// -- Check
		assert_eq!(state.prompter().text(), "ab\n");

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_backslash_enter_inserts_newline() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(Some("ab\\".to_string()));
		let (tui_tx, _) = new_mpsc_bounded("test_tui", 10)?;
		let enter = Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

		// -- Exec
		handle_term_event(&mut state, &tui_tx, enter).await;

		// -- Check
		assert_eq!(state.prompter().text(), "ab\n");
		assert!(!state.is_waiting());

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_ctrl_home_end_scroll_answer() -> Result<()> {
		// -- Setup & Fixtures
		let mut state = TuiState::new(None);
		let (tui_tx, _) = new_mpsc_bounded("test_tui", 10)?;
		state.set_scroll(ScrollIden::AnswerContent, 10);
		let ctrl_home = Event::Key(KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL));
		let ctrl_end = Event::Key(KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL));

		// -- Exec & Check
		handle_term_event(&mut state, &tui_tx, ctrl_home).await;
		assert_eq!(state.get_scroll(ScrollIden::AnswerContent), 0);

		handle_term_event(&mut state, &tui_tx, ctrl_end).await;
		assert_eq!(state.get_scroll(ScrollIden::AnswerContent), u16::MAX);

		Ok(())
	}

	#[tokio::test]
	async fn test_core_tui_event_handlers_default_replacement_ignores_old_run() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let space_id = SpaceBmc::get_or_create_by_dir(mm, "/tmp/zc-test-tui-default-replacement", None).await?;
		let old_bench_id = BenchBmc::get_default(mm, space_id).await?.id;
		let old_run_id = RunBmc::create(
			mm,
			zc_core::model::RunForCreate {
				space_id,
				bench_id: old_bench_id,
				prompt: Some("Old prompt".to_string()),
				answer: Some("Old answer".to_string()),
			},
		)
		.await?;
		let client = start_router_with_scoped_stub(space_id)?;
		let mut state = TuiState::new(Some("draft".to_string()));

		// -- Exec & Check
		refresh_default_result(&mut state, &client).await;
		assert_eq!(state.latest_run_id(), Some(old_run_id));
		assert_eq!(state.last_answer(), Some("Old answer"));
		state.set_waiting(true);
		state.set_submitted_run_id(Some(old_run_id));

		let new_bench_id = SpaceBmc::archive_default_bench(mm, space_id).await?.new_default_bench_id;
		refresh_default_result(&mut state, &client).await;
		assert_eq!(state.default_bench_id(), Some(new_bench_id));
		assert_eq!(state.last_answer(), None);
		assert!(!state.is_waiting());

		let new_run_id = RunBmc::create(
			mm,
			zc_core::model::RunForCreate {
				space_id,
				bench_id: new_bench_id,
				prompt: Some("New prompt".to_string()),
				answer: Some("New answer".to_string()),
			},
		)
		.await?;
		refresh_default_result(&mut state, &client).await;
		state.set_waiting(true);
		state.set_submitted_run_id(Some(new_run_id));

		let old_update = ModelChangeEvent::new_with_bench(
			EntityType::Run,
			EntityAction::Updated,
			Some(old_run_id),
			zc_core::model::RelIds {
				run_id: Some(old_run_id),
				space_id: Some(space_id),
			},
			Some(old_bench_id),
		);
		handle_model_event(&mut state, &client, old_update).await?;
		handle_exec_status(&mut state, &client, ExecEvent::RunError(old_run_id)).await;

		assert_eq!(state.latest_run_id(), Some(new_run_id));
		assert_eq!(state.last_answer(), Some("New answer"));
		assert_eq!(state.last_error(), None);
		assert_eq!(state.prompter().text(), "draft");
		assert!(state.is_waiting());

		Ok(())
	}

	// -- Test Support

	/// Each test must pass its own `space_dir`, since the model manager is shared by parallel tests
	/// and the latest run is resolved per bench.
	async fn run_fixture(mm: &ModelManager, space_dir: &str) -> Result<zc_core::model::RunForCreate> {
		let space_id = SpaceBmc::get_or_create_by_dir(mm, space_dir, None).await?;
		let bench = BenchBmc::get_default(mm, space_id).await?;
		Ok(zc_core::model::RunForCreate {
			space_id,
			bench_id: bench.id,
			prompt: None,
			answer: None,
		})
	}
}

// endregion: --- Tests

type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use crate::model::{RunBmc, RunForCreate, run_create_fixture};
use tokio::sync::broadcast::error::TryRecvError;

#[tokio::test]
async fn test_model_air_bmc_create_reuses_payloads_and_hydrates_reads() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let text = " \n{\"text\":\"café\"}\t";
	let fixture = run_create_fixture(&mm).await?;
	let space_id = fixture.space_id;
	let run_id = RunBmc::create(
		&mm,
		RunForCreate {
			prompt: Some(text.into()),
			..fixture
		},
	)
	.await?;
	let mut input = air_for_create(run_id);
	input.prompt_json = Some(text.into());
	input.answer_json = Some(text.into());
	input.usage_json = Some(String::new());
	input.error = Some(text.into());
	let mut events = get_model_bus().subscribe();

	// -- Exec
	let id = AixcBmc::create(&mm, input).await?;
	let air = AixcBmc::get(&mm, id).await?;
	let all = AixcBmc::list(&mm, Some(ListOptions::from_limit(1))).await?;
	let scoped = AixcBmc::list_for_run(&mm, run_id).await?;
	let reused_refs = mm
		.db()
		.exec_returning_num(
			"SELECT COUNT(*) FROM aixc AS x JOIN run AS r ON r.id = x.run_id
			 JOIN ucontent AS p ON p.id = x.prompt_uc_id
			 JOIN ucontent AS e ON e.id = x.error_uc_id
			 WHERE x.id = ?1 AND x.prompt_uc_id = x.answer_uc_id AND x.error_uc_id = r.prompt_uc_id
			   AND p.is_json = 1 AND e.is_json = 0 AND p.id != e.id",
			[id],
		)
		.await?;
	let prompt_id: Id = mm
		.db()
		.exec_returning_as("SELECT prompt_uc_id FROM aixc WHERE id = ?1", [id])
		.await?;
	let usage_id: Id = mm
		.db()
		.exec_returning_as("SELECT usage_uc_id FROM aixc WHERE id = ?1", [id])
		.await?;
	let error_id: Id = mm
		.db()
		.exec_returning_as("SELECT error_uc_id FROM aixc WHERE id = ?1", [id])
		.await?;

	// -- Check
	assert_eq!(reused_refs, 1);
	assert_eq!(air.ctime, air.mtime);
	assert_eq!(all.len(), 1);
	assert_eq!(scoped.len(), 1);
	for read in [&air, &all[0], &scoped[0]] {
		assert_eq!(read.id, id);
		assert_eq!(read.prompt_json.as_deref(), Some(text));
		assert_eq!(read.answer_json.as_deref(), Some(text));
		assert_eq!(read.usage_json.as_deref(), Some(""));
		assert_eq!(read.error.as_deref(), Some(text));
	}
	assert_eq!(
		take_events(&mut events, &[id, prompt_id, usage_id, error_id])?,
		[(
			EntityType::Aixc,
			EntityAction::Created,
			id,
			RelIds {
				run_id: Some(run_id),
				space_id: Some(space_id),
			},
		)]
	);
	Ok(())
}

#[tokio::test]
async fn test_model_air_bmc_update_preserves_omissions_and_skips_noops() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let fixture = run_create_fixture(&mm).await?;
	let space_id = fixture.space_id;
	let run_id = RunBmc::create(&mm, fixture).await?;
	let mut input = air_for_create(run_id);
	input.prompt_json = Some("original prompt".into());
	let id = AixcBmc::create(&mm, input).await?;
	let original = AixcBmc::get(&mm, id).await?;
	mm.db().exec("UPDATE aixc SET mtime = 0 WHERE id = ?1", [id]).await?;
	let mut events = get_model_bus().subscribe();

	// -- Exec
	let empty = AixcBmc::update(&mm, id, AirForUpdate::default()).await?;
	let missing = AixcBmc::update(
		&mm,
		Id::default(),
		AirForUpdate {
			error: Some("must not persist".into()),
			..Default::default()
		},
	)
	.await?;
	let mtime: i64 = mm.db().exec_returning_as("SELECT mtime FROM aixc WHERE id = ?1", [id]).await?;
	let updated = AixcBmc::update(
		&mm,
		id,
		AirForUpdate {
			answer_json: Some("not validated as JSON".into()),
			label: Some("updated label".into()),
			space_id: Some(space_id),
			..Default::default()
		},
	)
	.await?;
	let air = AixcBmc::get(&mm, id).await?;
	let answer_id: Id = mm
		.db()
		.exec_returning_as("SELECT answer_uc_id FROM aixc WHERE id = ?1", [id])
		.await?;

	// -- Check
	assert_eq!(empty, 0);
	assert_eq!(missing, 0);
	assert_eq!(mtime, 0);
	assert_eq!(updated, 1);
	assert_eq!(air.ctime, original.ctime);
	assert_eq!(air.prompt_json, original.prompt_json);
	assert_eq!(air.answer_json.as_deref(), Some("not validated as JSON"));
	assert_eq!(air.label.as_deref(), Some("updated label"));
	assert_eq!(air.space_id, Some(space_id));
	assert!(air.usage_json.is_none());
	assert!(air.error.is_none());
	assert_eq!(
		mm.db().exec_returning_num("SELECT COUNT(*) FROM ucontent", []).await?,
		2
	);
	assert_eq!(
		take_events(&mut events, &[id, answer_id])?,
		[(
			EntityType::Aixc,
			EntityAction::Updated,
			id,
			RelIds {
				run_id: Some(run_id),
				space_id: Some(space_id),
			},
		)]
	);
	Ok(())
}

#[tokio::test]
async fn test_model_air_bmc_create_and_update_roll_back_rejected_writes() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let run_id = RunBmc::create(&mm, run_create_fixture(&mm).await?).await?;
	let id = AixcBmc::create(&mm, air_for_create(run_id)).await?;
	for (name, operation) in [("reject_aixc_insert", "INSERT"), ("reject_aixc_update", "UPDATE")] {
		let sql = format!(
			"CREATE TEMP TRIGGER {name} BEFORE {operation} ON aixc
			 WHEN NEW.error_uc_id IS NOT NULL
			 BEGIN
				SELECT RAISE(ABORT, 'AIXC write rejected');
			 END"
		);
		mm.db().exec(&sql, []).await?;
	}
	let mut input = air_for_create(run_id);
	input.error = Some("uncommitted create".into());
	let mut events = get_model_bus().subscribe();

	// -- Exec
	let create = AixcBmc::create(&mm, input).await;
	let update = AixcBmc::update(
		&mm,
		id,
		AirForUpdate {
			error: Some("uncommitted update".into()),
			..Default::default()
		},
	)
	.await;

	// -- Check
	assert!(create.is_err());
	assert!(update.is_err());
	assert_eq!(RunBmc::get(&mm, run_id).await?.aixc_idx_seq, 1);
	assert_eq!(AixcBmc::list_for_run(&mm, run_id).await?.len(), 1);
	assert_eq!(AixcBmc::get(&mm, id).await?.error, None);
	assert_eq!(
		mm.db().exec_returning_num("SELECT COUNT(*) FROM ucontent", []).await?,
		0
	);
	assert!(take_events(&mut events, &[id])?.is_empty());
	Ok(())
}

#[tokio::test]
async fn test_model_air_bmc_run_and_air_writes_touch_bench_without_editing_it() -> Result<()> {
	// -- Setup & Fixtures
	use crate::model::RunForUpdate;

	let mm = ModelManager::new()?;
	let fixture = run_create_fixture(&mm).await?;
	let bench_id = fixture.bench_id;
	let db = mm.db();
	db.exec("UPDATE bench SET mtime = 0, ltime = 0 WHERE id = ?1", [bench_id])
		.await?;

	// -- Exec & Check
	let run_id = RunBmc::create(&mm, fixture).await?;
	assert_bench_activity(&mm, bench_id, true).await?;

	db.exec("UPDATE bench SET ltime = 0 WHERE id = ?1", [bench_id]).await?;
	RunBmc::update(
		&mm,
		run_id,
		RunForUpdate {
			answer: Some("done".into()),
			..Default::default()
		},
	)
	.await?;
	assert_bench_activity(&mm, bench_id, true).await?;

	db.exec("UPDATE bench SET ltime = 0 WHERE id = ?1", [bench_id]).await?;
	let air_id = AixcBmc::create(&mm, air_for_create(run_id)).await?;
	assert_bench_activity(&mm, bench_id, true).await?;

	db.exec("UPDATE bench SET ltime = 0 WHERE id = ?1", [bench_id]).await?;
	assert_eq!(AixcBmc::update(&mm, air_id, AirForUpdate::default()).await?, 0);
	assert_bench_activity(&mm, bench_id, false).await?;
	AixcBmc::update(
		&mm,
		air_id,
		AirForUpdate {
			label: Some("updated".into()),
			..Default::default()
		},
	)
	.await?;
	assert_bench_activity(&mm, bench_id, true).await?;
	Ok(())
}

#[tokio::test]
async fn test_model_run_bmc_ai_prompt_payloads_keep_call_gaps() -> Result<()> {
	// -- Setup & Fixtures
	use genai::chat::{ChatMessage, ChatRequest};

	let mm = ModelManager::new()?;
	let fixture = run_create_fixture(&mm).await?;
	let space_id = fixture.space_id;
	let run_id = RunBmc::create(&mm, fixture).await?;
	let first = serde_json::to_string(&ChatRequest::from_messages(vec![ChatMessage::user("first")]))?;
	let third = serde_json::to_string(&ChatRequest::from_messages(vec![ChatMessage::user("third")]))?;
	for (prompt_json, answer_json) in [
		(Some(first.clone()), None),
		(None, Some("not decoded".into())),
		(Some(third.clone()), None),
	] {
		let mut input = air_for_create(run_id);
		input.prompt_json = prompt_json;
		input.answer_json = answer_json;
		AixcBmc::create(&mm, input).await?;
	}

	// -- Exec
	let prompts = RunBmc::ai_prompt_payloads(&mm, space_id, run_id).await?;
	let tabs = RunBmc::tab_availability(&mm, space_id, run_id)
		.await?
		.ok_or("Should find run metadata")?;

	// -- Check
	assert_eq!(prompts, [(1, first), (3, third)]);
	assert!(tabs.ai_prompt && tabs.ai_raw_response);
	assert!(!tabs.user_prompt && !tabs.ai_user_response);
	assert!(RunBmc::ai_prompt_payloads(&mm, Id::default(), run_id).await?.is_empty());
	Ok(())
}

// region:    --- Test Support

async fn assert_bench_activity(mm: &ModelManager, bench_id: Id, touched: bool) -> Result<()> {
	let mtime: i64 = mm
		.db()
		.exec_returning_as("SELECT mtime FROM bench WHERE id = ?1", [bench_id])
		.await?;
	let ltime: i64 = mm
		.db()
		.exec_returning_as("SELECT ltime FROM bench WHERE id = ?1", [bench_id])
		.await?;
	assert_eq!(mtime, 0);
	if touched {
		assert!(ltime > 0);
	} else {
		assert_eq!(ltime, 0);
	}
	Ok(())
}

type EventDetails = (EntityType, EntityAction, Id, RelIds);

fn take_events(
	receiver: &mut tokio::sync::broadcast::Receiver<ModelChangeEvent>,
	ids: &[Id],
) -> Result<Vec<EventDetails>> {
	let mut matching = Vec::new();
	loop {
		match receiver.try_recv() {
			Ok(event) => {
				if let Some(id) = event.id
					&& ids.contains(&id)
				{
					matching.push((event.entity, event.action, id, event.rel_ids));
				}
			}
			Err(TryRecvError::Empty) => return Ok(matching),
			Err(err) => return Err(err.into()),
		}
	}
}

fn air_for_create(run_id: Id) -> AirForCreate {
	AirForCreate {
		run_id,
		space_id: None,
		label: None,
		model_ov: None,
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
		start: None,
		ai_start: None,
		ai_end: None,
		end: None,
	}
}

// endregion: --- Test Support

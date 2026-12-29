type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use crate::model::{RunBmc, RunForCreate};
use tokio::sync::broadcast::error::TryRecvError;

#[tokio::test]
async fn test_model_air_bmc_create_reuses_payloads_and_hydrates_reads() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let text = " \n{\"text\":\"café\"}\t";
	let run_id = RunBmc::create(
		&mm,
		RunForCreate {
			prompt: Some(text.into()),
			..Default::default()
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
	let id = AirBmc::create(&mm, input).await?;
	let air = AirBmc::get(&mm, id).await?;
	let all = AirBmc::list(&mm, Some(ListOptions::from_limit(1))).await?;
	let scoped = AirBmc::list_for_run(&mm, run_id).await?;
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
		[
			(
				EntityType::Ucontent,
				EntityAction::Created,
				prompt_id,
				RelIds::default()
			),
			(EntityType::Ucontent, EntityAction::Created, usage_id, RelIds::default()),
			(
				EntityType::Aixc,
				EntityAction::Created,
				id,
				RelIds {
					run_id: Some(run_id),
					space_id: None
				}
			),
		]
	);
	Ok(())
}

#[tokio::test]
async fn test_model_air_bmc_update_preserves_omissions_and_skips_noops() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let run_id = RunBmc::create(&mm, RunForCreate::default()).await?;
	let mut input = air_for_create(run_id);
	input.prompt_json = Some("original prompt".into());
	let id = AirBmc::create(&mm, input).await?;
	let original = AirBmc::get(&mm, id).await?;
	mm.db().exec("UPDATE aixc SET mtime = 0 WHERE id = ?1", [id]).await?;
	let mut events = get_model_bus().subscribe();
	let space_id = Id::default();

	// -- Exec
	let empty = AirBmc::update(&mm, id, AirForUpdate::default()).await?;
	let missing = AirBmc::update(
		&mm,
		Id::default(),
		AirForUpdate {
			error: Some("must not persist".into()),
			..Default::default()
		},
	)
	.await?;
	let mtime: i64 = mm.db().exec_returning_as("SELECT mtime FROM aixc WHERE id = ?1", [id]).await?;
	let updated = AirBmc::update(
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
	let air = AirBmc::get(&mm, id).await?;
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
		[
			(
				EntityType::Ucontent,
				EntityAction::Created,
				answer_id,
				RelIds::default()
			),
			(
				EntityType::Aixc,
				EntityAction::Updated,
				id,
				RelIds {
					run_id: Some(run_id),
					space_id: Some(space_id)
				}
			),
		]
	);
	Ok(())
}

#[tokio::test]
async fn test_model_air_bmc_create_and_update_roll_back_rejected_writes() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let run_id = RunBmc::create(&mm, RunForCreate::default()).await?;
	let id = AirBmc::create(&mm, air_for_create(run_id)).await?;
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
	let create = AirBmc::create(&mm, input).await;
	let update = AirBmc::update(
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
	assert_eq!(AirBmc::list_for_run(&mm, run_id).await?.len(), 1);
	assert_eq!(AirBmc::get(&mm, id).await?.error, None);
	assert_eq!(
		mm.db().exec_returning_num("SELECT COUNT(*) FROM ucontent", []).await?,
		0
	);
	assert!(take_events(&mut events, &[id])?.is_empty());
	Ok(())
}

// region:    --- Test Support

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

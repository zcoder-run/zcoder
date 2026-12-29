type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::TryRecvError;

#[tokio::test]
async fn test_model_run_bmc_create_preserves_plain_text_and_empty_values() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let text = " \n{\"text\":\"café\"} \t";
	let input = RunForCreate {
		prompt: Some(text.into()),
		answer: Some(String::new()),
		..Default::default()
	};

	// -- Exec
	let id = RunBmc::create(&mm, input).await?;
	let run = RunBmc::get(&mm, id).await?;

	// -- Check
	assert_eq!(run.prompt.as_deref(), Some(text));
	assert_eq!(run.answer.as_deref(), Some(""));
	assert_eq!(run.error, None);
	assert_eq!(run.ctime, run.mtime);
	let plain_count = mm
		.db()
		.exec_returning_num("SELECT COUNT(*) FROM ucontent WHERE is_json = 0", [])
		.await?;
	assert_eq!(plain_count, 2);
	let error_uc_id: Option<Id> = mm
		.db()
		.exec_returning_as("SELECT error_uc_id FROM run WHERE id = ?1", [id])
		.await?;
	assert_eq!(error_uc_id, None);
	Ok(())
}

#[tokio::test]
async fn test_model_run_bmc_update_preserves_omitted_payloads_and_publishes_scoped_events() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let mut events = get_model_bus().subscribe();
	let space_id = Id::from(&Uuid::now_v7());
	let id = RunBmc::create(
		&mm,
		RunForCreate {
			space_id: Some(space_id),
			prompt: Some("Original prompt".into()),
			..Default::default()
		},
	)
	.await?;
	let original = RunBmc::get(&mm, id).await?;
	let prompt_uc_id: Id = mm
		.db()
		.exec_returning_as("SELECT prompt_uc_id FROM run WHERE id = ?1", [id])
		.await?;

	// -- Exec
	assert_eq!(
		RunBmc::update(
			&mm,
			id,
			RunForUpdate { answer: Some("Final answer".into()), ..Default::default() },
		)
		.await?,
		1
	);
	assert_eq!(
		RunBmc::update(&mm, id, RunForUpdate { error: Some("Run error".into()), ..Default::default() }).await?,
		1
	);
	let answer_uc_id: Id = mm
		.db()
		.exec_returning_as("SELECT answer_uc_id FROM run WHERE id = ?1", [id])
		.await?;
	let error_uc_id: Id = mm
		.db()
		.exec_returning_as("SELECT error_uc_id FROM run WHERE id = ?1", [id])
		.await?;
	RunBmc::update(&mm, id, RunForUpdate { total_cost: Some(1.0), ..Default::default() }).await?;
	let run = RunBmc::get(&mm, id).await?;

	// -- Check
	assert_eq!(run.ctime, original.ctime);
	assert_eq!(run.prompt, original.prompt);
	assert_eq!(run.answer.as_deref(), Some("Final answer"));
	assert_eq!(run.error.as_deref(), Some("Run error"));
	assert_eq!(run.total_cost, Some(1.0));
	let matching = take_events(&mut events, &[id, prompt_uc_id, answer_uc_id, error_uc_id])?;
	let actual: Vec<_> = matching.iter().map(|event| (event.entity, event.action, event.id)).collect();
	assert_eq!(
		actual,
		[
			(EntityType::Ucontent, EntityAction::Created, Some(prompt_uc_id)),
			(EntityType::Run, EntityAction::Created, Some(id)),
			(EntityType::Ucontent, EntityAction::Created, Some(answer_uc_id)),
			(EntityType::Run, EntityAction::Updated, Some(id)),
			(EntityType::Ucontent, EntityAction::Created, Some(error_uc_id)),
			(EntityType::Run, EntityAction::Updated, Some(id)),
			(EntityType::Run, EntityAction::Updated, Some(id)),
		]
	);
	for event in matching {
		let expected_space = (event.entity == EntityType::Run).then_some(space_id);
		assert_eq!(event.rel_ids, RelIds { run_id: None, space_id: expected_space });
	}
	Ok(())
}

#[tokio::test]
async fn test_model_run_bmc_shares_payloads_across_runs_and_retains_them_on_delete() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let text = "Shared run payload";
	let first = RunBmc::create(
		&mm,
		RunForCreate { prompt: Some(text.into()), answer: Some(text.into()), ..Default::default() },
	)
	.await?;
	let second = RunBmc::create(
		&mm,
		RunForCreate { prompt: Some(text.into()), ..Default::default() },
	)
	.await?;

	// -- Exec
	let shared_count = mm
		.db()
		.exec_returning_num(
			"SELECT COUNT(*) FROM run AS a JOIN run AS b ON a.prompt_uc_id = b.prompt_uc_id
			 WHERE a.id = ?1 AND b.id = ?2 AND a.answer_uc_id = b.prompt_uc_id",
			[first, second],
		)
		.await?;
	mm.db().exec("DELETE FROM run WHERE id = ?1", [first]).await?;
	let delete_payload = mm
		.db()
		.exec("DELETE FROM ucontent WHERE id = (SELECT prompt_uc_id FROM run WHERE id = ?1)", [second])
		.await;

	// -- Check
	assert_eq!(shared_count, 1);
	assert!(delete_payload.is_err());
	assert!(RunBmc::get(&mm, first).await.is_err());
	assert_eq!(RunBmc::get(&mm, second).await?.prompt.as_deref(), Some(text));
	assert_eq!(mm.db().exec_returning_num("SELECT COUNT(*) FROM ucontent", []).await?, 1);
	Ok(())
}

#[tokio::test]
async fn test_model_run_bmc_update_empty_and_missing_do_not_write_or_publish() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let id = RunBmc::create(&mm, RunForCreate::default()).await?;
	let missing_id = Id::default();
	mm.db().exec("UPDATE run SET mtime = 0 WHERE id = ?1", [id]).await?;
	let mut events = get_model_bus().subscribe();

	// -- Exec
	let empty_count = RunBmc::update(&mm, id, RunForUpdate::default()).await?;
	let missing_count = RunBmc::update(
		&mm,
		missing_id,
		RunForUpdate { error: Some("Must not persist".into()), ..Default::default() },
	)
	.await?;

	// -- Check
	assert_eq!(empty_count, 0);
	assert_eq!(missing_count, 0);
	let mtime: i64 = mm.db().exec_returning_as("SELECT mtime FROM run WHERE id = ?1", [id]).await?;
	assert_eq!(mtime, 0);
	assert_eq!(mm.db().exec_returning_num("SELECT COUNT(*) FROM ucontent", []).await?, 0);
	assert!(take_events(&mut events, &[id, missing_id])?.is_empty());
	Ok(())
}

#[tokio::test]
async fn test_model_run_bmc_update_rolls_back_payload_when_run_write_fails() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let id = RunBmc::create(&mm, RunForCreate::default()).await?;
	let mut events = get_model_bus().subscribe();
	mm.db()
		.exec(
			"CREATE TEMP TRIGGER reject_run_error BEFORE UPDATE ON run
			 WHEN NEW.error_uc_id IS NOT NULL
			 BEGIN
				SELECT RAISE(ABORT, 'run write rejected');
			 END",
			[],
		)
		.await?;

	// -- Exec
	let result = RunBmc::update(&mm, id, RunForUpdate { error: Some("Uncommitted error".into()), ..Default::default() })
		.await;

	// -- Check
	assert!(result.is_err());
	assert_eq!(RunBmc::get(&mm, id).await?.error, None);
	assert_eq!(mm.db().exec_returning_num("SELECT COUNT(*) FROM ucontent", []).await?, 0);
	assert!(take_events(&mut events, &[id])?.is_empty());
	Ok(())
}

#[tokio::test]
async fn test_model_run_bmc_list_orders_and_limits_hydrated_runs() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let text_id = RunBmc::create(
		&mm,
		RunForCreate { prompt: Some("List payload".into()), ..Default::default() },
	)
	.await?;
	let empty_id = RunBmc::create(&mm, RunForCreate::default()).await?;
	let (first, second) = if text_id.as_uuid() < empty_id.as_uuid() {
		(text_id, empty_id)
	} else {
		(empty_id, text_id)
	};

	// -- Exec
	let all = RunBmc::list(&mm, None).await?;
	let limited = RunBmc::list(&mm, Some(ListOptions::from_limit(1))).await?;
	let zero = RunBmc::list(&mm, Some(ListOptions::from_limit(0))).await?;

	// -- Check
	assert_eq!(all.iter().map(|run| run.id).collect::<Vec<_>>(), [first, second]);
	assert_eq!(limited.iter().map(|run| run.id).collect::<Vec<_>>(), [first]);
	assert!(zero.is_empty());
	let text_run = all.iter().find(|run| run.id == text_id).ok_or("Should list the run with text")?;
	let empty_run = all.iter().find(|run| run.id == empty_id).ok_or("Should list the run without text")?;
	assert_eq!(text_run.prompt.as_deref(), Some("List payload"));
	assert_eq!(empty_run.prompt, None);
	Ok(())
}

// region:    --- Test Support

fn take_events(receiver: &mut Receiver<ModelChangeEvent>, ids: &[Id]) -> Result<Vec<ModelChangeEvent>> {
	let mut matching = Vec::new();
	loop {
		match receiver.try_recv() {
			Ok(event) if event.id.is_some_and(|id| ids.contains(&id)) => matching.push(event),
			Ok(_) => {}
			Err(TryRecvError::Empty) => return Ok(matching),
			Err(err) => return Err(err.into()),
		}
	}
}

// endregion: --- Test Support

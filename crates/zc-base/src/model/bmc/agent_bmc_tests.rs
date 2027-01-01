type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use crate::model::SpaceBmc;
use rusqlite::ffi::{SQLITE_CONSTRAINT_FOREIGNKEY, SQLITE_CONSTRAINT_UNIQUE};

#[tokio::test]
async fn test_model_agent_bmc_get_by_name_exact_scope() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let first_space = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-first", None).await?;
	let second_space = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-second", None).await?;
	let other_space = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-other", None).await?;
	let first_id = insert_agent(&mm, "maestro", Some(first_space)).await?;
	let second_id = insert_agent(&mm, "maestro", Some(second_space)).await?;
	let global_id = AgentBmc::create_global_if_missing(&mm, "maestro", Some("global"))
		.await?
		.ok_or("Expected a new global agent")?;

	// -- Exec
	let global = AgentBmc::get_by_name(&mm, "maestro", None)
		.await?
		.ok_or("Expected global agent")?;
	let first = AgentBmc::get_by_name(&mm, "maestro", Some(first_space))
		.await?
		.ok_or("Expected first scoped agent")?;
	let second = AgentBmc::get_by_name(&mm, "maestro", Some(second_space))
		.await?
		.ok_or("Expected second scoped agent")?;
	let other = AgentBmc::get_by_name(&mm, "maestro", Some(other_space)).await?;
	let wrong_case = AgentBmc::get_by_name(&mm, "Maestro", None).await?;

	// -- Check
	assert_eq!(global.id, global_id);
	assert!(global.is_global());
	assert_eq!(first.id, first_id);
	assert_eq!(first.space_id, Some(first_space));
	assert!(!first.is_global());
	assert_eq!(second.id, second_id);
	assert!(other.is_none());
	assert!(wrong_case.is_none());
	Ok(())
}

#[tokio::test]
async fn test_model_agent_bmc_storage_enforces_scope_constraints() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-constraints", None).await?;
	insert_agent(&mm, "maestro", None).await?;
	insert_agent(&mm, "maestro", Some(space_id)).await?;

	// -- Exec
	let duplicate_global = insert_agent(&mm, "maestro", None).await;
	let duplicate_scoped = insert_agent(&mm, "maestro", Some(space_id)).await;
	let missing_space = insert_agent(&mm, "maestro", Some(Id::from(Uuid::now_v7()))).await;

	// -- Check
	for duplicate in [duplicate_global, duplicate_scoped] {
		assert!(matches!(
			duplicate,
			Err(Error::Rusqlite(rusqlite::Error::SqliteFailure(err, _)))
				if err.extended_code == SQLITE_CONSTRAINT_UNIQUE
		));
	}
	assert!(matches!(
		missing_space,
		Err(Error::Rusqlite(rusqlite::Error::SqliteFailure(err, _)))
			if err.extended_code == SQLITE_CONSTRAINT_FOREIGNKEY
	));
	Ok(())
}

#[tokio::test]
async fn test_model_agent_bmc_create_global_if_missing_hashes_trimmed_template() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let expected = b3_hash_string("café")?;

	// -- Exec
	let id = AgentBmc::create_global_if_missing(&mm, "maestro", Some(" \tcafé\n"))
		.await?
		.ok_or("Expected a new global agent")?;
	let agent = AgentBmc::get_by_name(&mm, "maestro", None)
		.await?
		.ok_or("Expected global agent")?;

	// -- Check
	assert_eq!(agent.id, id);
	assert_eq!(agent.ctime, agent.mtime);
	assert_eq!(agent.main_tmpl.as_deref(), Some("café"));
	assert_eq!(agent.main_tmpl_hash_b3.as_deref(), Some(expected.as_bytes().as_slice()));
	Ok(())
}

#[tokio::test]
async fn test_model_agent_bmc_create_global_if_missing_preserves_existing_rows() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;

	// -- Exec & Check
	for (name, template, expected) in [
		("blank", Some(" \n\t"), None),
		("absent", None, None),
		("present", Some("original"), Some("original")),
	] {
		let id = AgentBmc::create_global_if_missing(&mm, name, template)
			.await?
			.ok_or("Expected a new global agent")?;
		let before = AgentBmc::get_by_name(&mm, name, None).await?.ok_or("Expected global agent")?;
		let duplicate = AgentBmc::create_global_if_missing(&mm, name, Some("replacement")).await?;
		let after = AgentBmc::get_by_name(&mm, name, None).await?.ok_or("Expected global agent")?;

		assert_eq!(duplicate, None);
		assert_eq!(after.id, id);
		assert_eq!(after.ctime, before.ctime);
		assert_eq!(after.mtime, before.mtime);
		assert_eq!(after.main_tmpl.as_deref(), expected);
		assert_eq!(after.main_tmpl_hash_b3.is_some(), expected.is_some());
		assert_eq!(after.main_tmpl_hash_b3, before.main_tmpl_hash_b3);
	}
	Ok(())
}

#[tokio::test]
async fn test_model_agent_bmc_list_visible_shared_names() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-list", None).await?;
	let other_space = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-list-other", None).await?;
	let scoped_id = insert_agent(&mm, "maestro", Some(space_id)).await?;
	let global_id = insert_agent(&mm, "maestro", None).await?;
	let first_id = insert_agent(&mm, "assistant", Some(space_id)).await?;
	insert_agent(&mm, "hidden", Some(other_space)).await?;

	// -- Exec
	let agents = AgentBmc::list_visible(&mm, space_id).await?;

	// -- Check
	let entries: Vec<_> = agents
		.iter()
		.map(|agent| (agent.name.as_str(), agent.space_id, agent.id))
		.collect();
	assert_eq!(
		entries,
		[
			("assistant", Some(space_id), first_id),
			("maestro", None, global_id),
			("maestro", Some(space_id), scoped_id),
		]
	);
	Ok(())
}

#[tokio::test]
async fn test_model_agent_bmc_update_main_tmpl_respects_visibility() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-edit", None).await?;
	let other_space = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-edit-other", None).await?;
	let scoped_id = insert_agent(&mm, "maestro", Some(space_id)).await?;
	let missing_id = Id::from(Uuid::now_v7());

	// -- Exec & Check
	for id in [scoped_id, missing_id] {
		assert!(AgentBmc::get_visible(&mm, other_space, id).await?.is_none());
		assert!(
			AgentBmc::update_main_tmpl(&mm, other_space, id, "not allowed".into())
				.await?
				.is_none()
		);
	}
	let scoped = AgentBmc::get_visible(&mm, space_id, scoped_id)
		.await?
		.ok_or("Expected visible scoped agent")?;
	assert!(scoped.main_tmpl.is_none());
	let updated = AgentBmc::update_main_tmpl(&mm, space_id, scoped_id, "scoped template".into())
		.await?
		.ok_or("Expected updated scoped agent")?;
	assert_eq!(updated.main_tmpl.as_deref(), Some("scoped template"));
	Ok(())
}

#[tokio::test]
async fn test_model_agent_bmc_update_main_tmpl_global_save_and_clear() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-edit-global", None).await?;
	let id = AgentBmc::create_global_if_missing(&mm, "maestro", Some("bundled"))
		.await?
		.ok_or("Expected a new global agent")?;
	mm.db().exec("UPDATE agent SET mtime = 0 WHERE id = ?1", [id]).await?;
	let before = AgentBmc::get_visible(&mm, space_id, id).await?.ok_or("Expected global agent")?;
	let expected_hash = b3_hash_string("café\nsecond line")?;

	// -- Exec
	let saved = AgentBmc::update_main_tmpl(&mm, space_id, id, " \tcafé\nsecond line\n ".into())
		.await?
		.ok_or("Expected saved global agent")?;
	let reseeded = AgentBmc::create_global_if_missing(&mm, "maestro", Some("bundled")).await?;
	let stored = AgentBmc::get_visible(&mm, space_id, id)
		.await?
		.ok_or("Expected saved template")?;
	let cleared = AgentBmc::update_main_tmpl(&mm, space_id, id, " \n\t".into())
		.await?
		.ok_or("Expected cleared global agent")?;

	// -- Check
	assert_eq!(saved.id, before.id);
	assert!(saved.is_global());
	assert_eq!(saved.ctime, before.ctime);
	assert!(saved.mtime.as_i64() > before.mtime.as_i64());
	assert_eq!(saved.main_tmpl.as_deref(), Some("café\nsecond line"));
	assert_eq!(
		saved.main_tmpl_hash_b3.as_deref(),
		Some(expected_hash.as_bytes().as_slice())
	);
	assert_eq!(reseeded, None);
	assert_eq!(stored.main_tmpl, saved.main_tmpl);
	assert_eq!(stored.main_tmpl_hash_b3, saved.main_tmpl_hash_b3);
	assert_eq!(stored.mtime, saved.mtime);
	assert!(cleared.main_tmpl.is_none());
	assert!(cleared.main_tmpl_hash_b3.is_none());
	Ok(())
}

// region:    --- Test Support

async fn insert_agent(mm: &ModelManager, name: &str, space_id: Option<Id>) -> crate::model::Result<Id> {
	let id = Id::from(Uuid::now_v7());
	let now = EpochUs::now();
	mm.db()
		.exec(
			"INSERT INTO agent (id, space_id, ctime, mtime, name) VALUES (?1, ?2, ?3, ?3, ?4)",
			params![id, space_id, now, name],
		)
		.await?;
	Ok(id)
}

// endregion: --- Test Support

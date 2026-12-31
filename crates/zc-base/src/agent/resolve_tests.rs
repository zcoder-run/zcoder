type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use crate::model::{EpochUs, SpaceBmc};
use rusqlite::params;
use uuid::Uuid;

#[tokio::test]
async fn test_agent_resolve_main_template_prefers_workspace() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new_for_test()?;
	let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-resolve-scoped", None).await?;
	insert_agent(&mm, None, Some("global")).await?;
	insert_agent(&mm, Some(space_id), Some("workspace")).await?;

	// -- Exec
	let template = resolve_main_template(&mm, "maestro", space_id).await?;

	// -- Check
	assert_eq!(template, "workspace");
	Ok(())
}

#[tokio::test]
async fn test_agent_resolve_main_template_falls_back_to_global() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new_for_test()?;
	let missing = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-resolve-missing", None).await?;
	let null = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-resolve-null", None).await?;
	let blank = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-resolve-blank", None).await?;
	insert_agent(&mm, None, Some("global")).await?;
	insert_agent(&mm, Some(null), None).await?;
	insert_agent(&mm, Some(blank), Some(" \t\n")).await?;

	// -- Exec & Check
	for space_id in [missing, null, blank] {
		assert_eq!(resolve_main_template(&mm, "maestro", space_id).await?, "global");
	}
	Ok(())
}

#[tokio::test]
async fn test_agent_resolve_main_template_requires_usable_template() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new_for_test()?;
	let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-agent-resolve-unusable", None).await?;
	insert_agent(&mm, Some(space_id), None).await?;

	// -- Exec & Check
	for global in [None, Some(None), Some(Some(" \t\n"))] {
		if let Some(template) = global {
			insert_agent(&mm, None, template).await?;
		}

		let result = resolve_main_template(&mm, "maestro", space_id).await;
		assert!(matches!(
			result,
			Err(crate::model::Error::Custom(message))
				if message.contains("Agent 'maestro' has no usable main template")
					&& message.contains(&space_id.to_string())
					&& message.contains("global scope")
		));

		if global.is_some() {
			mm.db().exec("DELETE FROM agent WHERE space_id IS NULL", []).await?;
		}
	}
	Ok(())
}

// region:    --- Test Support

// -- Test Support

async fn insert_agent(mm: &ModelManager, space_id: Option<Id>, template: Option<&str>) -> Result<()> {
	let id = Id::from(Uuid::now_v7());
	let now = EpochUs::now();
	mm.db()
		.exec(
			"INSERT INTO agent (id, space_id, ctime, mtime, name, main_tmpl)
			 VALUES (?1, ?2, ?3, ?3, 'maestro', ?4)",
			params![id, space_id, now, template],
		)
		.await?;
	Ok(())
}

// endregion: --- Test Support

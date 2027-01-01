type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;

#[test]
fn test_agent_seed_agent_name_from_path_exact_layout() -> Result<()> {
	// -- Setup & Fixtures
	let cases = [
		("agents/maestro/main.tmpl", Some("maestro")),
		("agents/custom-agent/main.tmpl", Some("custom-agent")),
		("agents//main.tmpl", None),
		("agents/main.tmpl", None),
		("agents/maestro/nested/main.tmpl", None),
		("agents/maestro/main.tmpl.bak", None),
		("space/maestro/main.tmpl", None),
	];

	// -- Exec & Check
	for (path, expected) in cases {
		assert_eq!(agent_name_from_path(path), expected, "{path}");
	}
	Ok(())
}

#[tokio::test]
async fn test_agent_seed_agents_bundled_maestro_repeat() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new_for_test()?;
	let paths = zc_asset::list_asset_paths("agents/")?;
	let template = zc_asset::extract_asset_str("agents/maestro/main.tmpl")?;

	// -- Exec
	seed_agents(&mm, &paths, zc_asset::extract_asset_str)?;
	let before = AgentBmc::get_by_name(&mm, "maestro", None)
		.await?
		.ok_or("Expected seeded Maestro")?;
	seed_agents(&mm, &paths, zc_asset::extract_asset_str)?;
	let after = AgentBmc::get_by_name(&mm, "maestro", None)
		.await?
		.ok_or("Expected preserved Maestro")?;

	// -- Check
	assert_eq!(before.main_tmpl.as_deref(), Some(template.trim()));
	assert_eq!(after.id, before.id);
	assert_eq!(after.mtime, before.mtime);
	assert_eq!(after.main_tmpl, before.main_tmpl);
	assert_eq!(after.main_tmpl_hash_b3, before.main_tmpl_hash_b3);
	Ok(())
}

#[tokio::test]
async fn test_agent_seed_agents_blank_asset_and_existing_null_template() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new_for_test()?;
	let existing_id = AgentBmc::create_global_if_missing(&mm, "existing", None)
		.await?
		.ok_or("Expected a new global agent")?;
	let paths = ["agents/blank/main.tmpl".to_string(), "agents/existing/main.tmpl".to_string()];

	// -- Exec
	seed_agents(&mm, &paths, |path| match path {
		"agents/blank/main.tmpl" => Ok(" \n\t".to_string()),
		"agents/existing/main.tmpl" => Ok("bundled replacement".to_string()),
		_ => Err(zc_asset::Error::AssetNotFound { path: path.to_string() }),
	})?;
	let blank = AgentBmc::get_by_name(&mm, "blank", None).await?.ok_or("Expected blank agent")?;
	let existing = AgentBmc::get_by_name(&mm, "existing", None)
		.await?
		.ok_or("Expected existing agent")?;

	// -- Check
	assert!(blank.main_tmpl.is_none());
	assert!(blank.main_tmpl_hash_b3.is_none());
	assert_eq!(existing.id, existing_id);
	assert!(existing.main_tmpl.is_none());
	assert!(existing.main_tmpl_hash_b3.is_none());
	Ok(())
}

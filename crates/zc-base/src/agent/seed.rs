use crate::exec::Result;
use crate::model::{AgentBmc, ModelManager, get_model_manager};

pub(crate) fn seed_bundled_agents() -> Result<()> {
	let mm = get_model_manager().map_err(|err| format!("Cannot initialize the model for bundled agents: {err}"))?;
	let paths =
		zc_asset::list_asset_paths("agents/").map_err(|err| format!("Cannot list bundled agent assets: {err}"))?;
	seed_agents(mm, &paths, zc_asset::extract_asset_str)
}

// region:    --- Support

fn seed_agents(
	mm: &ModelManager,
	paths: &[String],
	read_template: impl Fn(&str) -> zc_asset::Result<String>,
) -> Result<()> {
	for path in paths {
		let Some(name) = agent_name_from_path(path) else {
			continue;
		};

		let template = read_template(path).map_err(|err| format!("Cannot read bundled agent asset '{path}': {err}"))?;
		AgentBmc::create_global_if_missing_sync(mm, name, Some(&template))
			.map_err(|err| format!("Cannot seed global agent '{name}' from '{path}': {err}"))?;
	}

	Ok(())
}

fn agent_name_from_path(path: &str) -> Option<&str> {
	let (name, filename) = path.strip_prefix("agents/")?.split_once('/')?;
	(!name.is_empty() && filename == "main.tmpl").then_some(name)
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "seed_tests.rs"]
mod tests;

// endregion: --- Tests

use crate::model::{AgentBmc, Id, ModelManager, Result};

pub(crate) async fn resolve_main_template(mm: &ModelManager, name: &str, space_id: Id) -> Result<String> {
	for scope in [Some(space_id), None] {
		if let Some(agent) = AgentBmc::get_by_name(mm, name, scope).await?
			&& let Some(template) = agent.main_tmpl
			&& !template.trim().is_empty()
		{
			return Ok(template);
		}
	}

	Err(format!("Agent '{name}' has no usable main template in workspace {space_id} or the global scope").into())
}

// region:    --- Tests

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;

// endregion: --- Tests

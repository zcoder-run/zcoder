use crate::prompts::Result;
use aiprog::ScriptEngine;
use serde_json::json;
use zc_common::hbs::{self, HbsData};

pub fn maestro_entry_data(script_engine: &ScriptEngine) -> Result<HbsData> {
	let aiprog_doc = script_engine.generate_doc()?;
	let udiffx_instructions = udiffx::prompt_file_changes();

	Ok(HbsData::from_serializable(json!({
		"udiffx_instructions": udiffx_instructions,
		"aiprog_doc": aiprog_doc,
	}))?)
}

pub fn maestro_entry_system(template: &str, data: &HbsData) -> Result<String> {
	let prompt = hbs::render(template, data.clone())?;

	let _ = zc_common::cache::save_file_cache("last-ai-01-request-system-prompt.md", &prompt);

	Ok(prompt)
}

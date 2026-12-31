use crate::prompts::Result;
use aiprog::ScriptEngine;
use serde_json::json;
use zc_common::hbs::{self, HbsData};

pub fn maestro_entry_system(script_engine: &ScriptEngine) -> Result<String> {
	let aiprog_doc = script_engine.generate_doc()?;
	let udiffx_instructions = udiffx::prompt_file_changes();

	let template = zc_asset::extract_asset_str("agents/maestro/main.tmpl")?;
	let data = HbsData::from_serializable(json!({
		"udiffx_instructions": udiffx_instructions,
		"aiprog_doc": aiprog_doc,
	}))?;
	let prompt = hbs::render(&template, data)?;

	let _ = zc_common::cache::save_file_cache("last-ai-01-request-system-prompt.md", &prompt);

	Ok(prompt)
}

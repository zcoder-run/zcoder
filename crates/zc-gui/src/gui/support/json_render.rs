use serde_json::Value;
use zc_common::{Result, yaml};

#[derive(Debug, Default)]
pub(in crate::gui) enum JsonRenderMode {
	#[default]
	Yaml,
}

pub(in crate::gui) fn json_render(content: &Value, mode: impl Into<JsonRenderMode>) -> Result<String> {
	match mode.into() {
		JsonRenderMode::Yaml => yaml::json_to_yaml_string(content),
	}
}

// region:    --- Froms

/// Accepts an explicit render mode or uses the default.
impl From<Option<JsonRenderMode>> for JsonRenderMode {
	fn from(mode: Option<JsonRenderMode>) -> Self {
		mode.unwrap_or_default()
	}
}

// endregion: --- Froms

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;
	use serde_json::json;

	#[test]
	fn test_gui_support_json_render_default_multiline() -> Result<()> {
		// -- Setup & Fixtures
		let content = json!({ "text": "first line\nsecond line\n" });

		// -- Exec
		let rendered = json_render(&content, None)?;
		let explicit = json_render(&content, JsonRenderMode::Yaml)?;

		// -- Check
		assert_eq!(rendered, explicit);
		assert!(!rendered.contains("\\n"));
		assert!(rendered.lines().any(|line| line.trim_start() == "first line"));
		assert!(rendered.lines().any(|line| line.trim_start() == "second line"));
		assert_eq!(yaml::from_yaml_str::<Value>(&rendered)?, content);

		Ok(())
	}
}

// endregion: --- Tests

use crate::gui::support::json_render::json_render;
use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

/// Prepared text displayed literally, with scrolling owned by the caller.
#[derive(IntoElement)]
pub(in crate::gui) struct ZcContentView {
	text: SharedString,
}

/// Constructor.
impl ZcContentView {
	pub(in crate::gui) fn new(text: impl Into<SharedString>) -> Self {
		Self { text: text.into() }
	}

	/// Formats JSON for display, preserving the input if it cannot be formatted.
	pub(in crate::gui) fn from_json(content: &str) -> Self {
		Self::new(display_json(content))
	}
}

/// Rendering.
impl RenderOnce for ZcContentView {
	fn render(self, _win: &mut Window, _app: &mut App) -> impl IntoElement {
		div()
			// -- Layout
			.min_w_0()
			// -- Content
			.child(self.text)
	}
}

// region:    --- Support

fn display_json(content: &str) -> String {
	match serde_json::from_str(content) {
		Ok(serde_json::Value::String(text)) => text,
		Ok(value) => json_render(&value, None).unwrap_or_else(|_| content.to_owned()),
		Err(_) => content.to_owned(),
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[test]
	fn test_gui_comp_zc_content_display_json_string() -> Result<()> {
		// -- Setup & Fixtures
		let text = "Be concise.\n\n# Instructions\n\n  Keep indentation and literal \\n.\n";
		let content = serde_json::to_string(text)?;

		// -- Exec
		let displayed = display_json(&content);

		// -- Check
		assert_eq!(displayed, text);

		Ok(())
	}

	#[test]
	fn test_gui_comp_zc_content_display_json_invalid() -> Result<()> {
		// -- Setup & Fixtures
		let content = r#"{"system":"incomplete"#;

		// -- Exec
		let displayed = display_json(content);

		// -- Check
		assert_eq!(displayed, content);

		Ok(())
	}
}

// endregion: --- Tests

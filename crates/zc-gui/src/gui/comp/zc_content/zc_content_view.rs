use super::ai_prompt_view::AiPromptView;
use crate::gui::support::json_render::json_render;
use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use gpui_component::Theme;
use gpui_component::text::TextView;
use std::collections::HashSet;
use std::rc::Rc;
use zc_router::RunAiPrompt;

/// Prepared text displayed literally, with scrolling owned by the caller.
/// Use `ZcContentRenderMode::Mono` for literal display; Markdown is the default.
#[derive(IntoElement)]
pub(in crate::gui) struct ZcContentView {
	id: ElementId,
	content: Content,
}

#[derive(Clone, Copy)]
pub(in crate::gui) enum ZcContentRenderMode {
	Mono,
	Md,
}

/// Constructor.
impl ZcContentView {
	pub(in crate::gui) fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
		Self {
			id: id.into(),
			content: Content::Text {
				content: DisplayContent::Text(text.into()),
				mode: ZcContentRenderMode::Md,
			},
		}
	}

	/// Formats JSON for display, preserving the input if it cannot be formatted.
	#[allow(unused)]
	pub(in crate::gui) fn from_json(id: impl Into<ElementId>, content: &str) -> Self {
		Self {
			id: id.into(),
			content: Content::Text {
				content: display_json(content),
				mode: ZcContentRenderMode::Md,
			},
		}
	}

	pub(in crate::gui) fn from_ai_prompts(
		id: impl Into<ElementId>,
		calls: Rc<[RunAiPrompt]>,
		toggled_messages: Rc<HashSet<[usize; 2]>>,
		focused_message: Option<[usize; 2]>,
		toggle: impl Fn([usize; 2], &mut Window, &mut App) + 'static,
	) -> Self {
		Self {
			id: id.into(),
			content: Content::AiPrompts(AiPromptView::new(calls, toggled_messages, focused_message, toggle)),
		}
	}
}

/// Builder.
impl ZcContentView {
	pub(in crate::gui) fn with_render_mode(mut self, mode: ZcContentRenderMode) -> Self {
		if let Content::Text { mode: current, .. } = &mut self.content {
			*current = mode;
		}
		self
	}
}

/// Rendering.
impl RenderOnce for ZcContentView {
	fn render(self, _win: &mut Window, app: &mut App) -> impl IntoElement {
		let (content, mode) = match self.content {
			Content::Text { content, mode } => (content, mode),
			Content::AiPrompts(view) => return view.into_any_element(),
		};
		let text = content.into_text(mode);
		div()
			// -- Layout
			.min_w_0()
			// -- Content
			.child(match (mode, app.try_global::<Theme>()) {
				(ZcContentRenderMode::Mono, Some(theme)) => div()
					.font_family(theme.mono_font_family.clone())
					.text_sm()
					.child(text)
					.into_any_element(),
				(ZcContentRenderMode::Md, Some(_)) => TextView::markdown(self.id, text).into_any_element(),
				(_, None) => div().text_sm().child(text).into_any_element(),
			})
			.into_any_element()
	}
}

// region:    --- Support

enum Content {
	Text {
		content: DisplayContent,
		mode: ZcContentRenderMode,
	},
	AiPrompts(AiPromptView),
}

#[allow(unused)]
enum DisplayContent {
	Text(SharedString),
	Yaml(String),
}

/// Render input.
impl DisplayContent {
	fn into_text(self, mode: ZcContentRenderMode) -> SharedString {
		match self {
			Self::Text(text) => text,
			Self::Yaml(yaml) => match mode {
				ZcContentRenderMode::Mono => yaml.into(),
				ZcContentRenderMode::Md => fence_yaml(&yaml).into(),
			},
		}
	}
}

#[allow(unused)]
fn display_json(content: &str) -> DisplayContent {
	match serde_json::from_str(content) {
		Ok(serde_json::Value::String(text)) => DisplayContent::Text(text.into()),
		Ok(value) => match json_render(&value, None) {
			Ok(yaml) => DisplayContent::Yaml(yaml),
			Err(_) => DisplayContent::Text(content.to_owned().into()),
		},
		Err(_) => DisplayContent::Text(content.to_owned().into()),
	}
}

fn fence_yaml(yaml: &str) -> String {
	let longest_run = yaml.split(|ch| ch != '`').map(str::len).max().unwrap_or_default();
	let fence = "`".repeat((longest_run + 1).max(3));
	let newline = if yaml.ends_with('\n') { "" } else { "\n" };
	format!("{fence}yaml\n{yaml}{newline}{fence}\n")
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
		let mono = display_json(&content).into_text(ZcContentRenderMode::Mono);
		let markdown = display_json(&content).into_text(ZcContentRenderMode::Md);

		// -- Check
		assert_eq!(mono.as_ref(), text);
		assert_eq!(markdown.as_ref(), text);

		Ok(())
	}

	#[test]
	fn test_gui_comp_zc_content_display_json_invalid() -> Result<()> {
		// -- Setup & Fixtures
		let content = r#"{"system":"incomplete"#;

		// -- Exec
		let mono = display_json(content).into_text(ZcContentRenderMode::Mono);
		let markdown = display_json(content).into_text(ZcContentRenderMode::Md);

		// -- Check
		assert_eq!(mono.as_ref(), content);
		assert_eq!(markdown.as_ref(), content);

		Ok(())
	}

	#[test]
	fn test_gui_comp_zc_content_display_json_multiline_yaml() -> Result<()> {
		// -- Setup & Fixtures
		let content = serde_json::json!({ "text": "first line\nsecond line\n" });
		let json = serde_json::to_string(&content)?;

		// -- Exec
		let mono = display_json(&json).into_text(ZcContentRenderMode::Mono);
		let displayed = display_json(&json).into_text(ZcContentRenderMode::Md);

		// -- Check
		let yaml = displayed
			.strip_prefix("```yaml\n")
			.and_then(|body| body.strip_suffix("```\n"))
			.ok_or("Should be a fenced YAML block")?;
		assert!(yaml.lines().any(|line| line.trim_start() == "first line"));
		assert!(yaml.lines().any(|line| line.trim_start() == "second line"));
		assert_eq!(
			mono.as_ref().strip_suffix('\n').unwrap_or(mono.as_ref()),
			yaml.strip_suffix('\n').unwrap_or(yaml)
		);
		assert_eq!(zc_common::yaml::from_yaml_str::<serde_json::Value>(yaml)?, content);

		Ok(())
	}

	#[test]
	fn test_gui_comp_zc_content_display_json_yaml_with_backticks() -> Result<()> {
		// -- Setup & Fixtures
		let content = serde_json::json!({ "text": "before\n````\nafter\n" });

		// -- Exec
		let displayed = display_json(&serde_json::to_string(&content)?).into_text(ZcContentRenderMode::Md);

		// -- Check
		let yaml = displayed
			.strip_prefix("`````yaml\n")
			.and_then(|body| body.strip_suffix("`````\n"))
			.ok_or("Should use a fence longer than the backtick run in the payload")?;
		assert_eq!(zc_common::yaml::from_yaml_str::<serde_json::Value>(yaml)?, content);

		Ok(())
	}
}

// endregion: --- Tests

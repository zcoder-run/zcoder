use crate::gui::comp::{ZcContentRenderMode, ZcContentView};
use gpui::{App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Styled, Window, div};
use std::rc::Rc;
use zc_router::{RunAiPrompt, RunAiPromptField, RunAiPromptMessage};

#[derive(IntoElement)]
pub(super) struct AiPromptView {
	calls: Rc<[RunAiPrompt]>,
}

/// Constructor.
impl AiPromptView {
	pub(super) fn new(calls: Rc<[RunAiPrompt]>) -> Self {
		Self { calls }
	}
}

/// Rendering.
impl RenderOnce for AiPromptView {
	fn render(self, _win: &mut Window, _app: &mut App) -> impl IntoElement {
		let multiple = self.calls.len() > 1;
		div()
			// -- Layout
			.flex()
			.flex_col()
			.gap_4()
			.min_w_0()
			// -- Content
			.children(self.calls.iter().map(|call| self.div_call(call, multiple)))
	}
}

/// Sub Divs
impl AiPromptView {
	fn div_call(&self, call: &RunAiPrompt, multiple: bool) -> impl IntoElement + use<> {
		div()
			.id(format!("ai-prompt-call-{}", call.call_number))
			// -- Layout
			.flex()
			.flex_col()
			.gap_2()
			.min_w_0()
			// -- Content
			.children(multiple.then(|| format!("Call {}", call.call_number)))
			.children(call.messages.iter().enumerate().map(|(index, message)| self.div_message(index, message)))
			.children(
				(!call.request_fields.is_empty())
					.then(|| self.div_fields("request-fields", "Request fields", &call.request_fields)),
			)
	}

	fn div_message(&self, index: usize, message: &RunAiPromptMessage) -> impl IntoElement + use<> {
		let json = message.content_json.as_str();
		let is_json_string = json.starts_with('"');
		let fallback = message.text.is_none() || !is_json_string;
		div()
			.id(format!("ai-prompt-message-{index}"))
			// -- Layout
			.flex()
			.flex_col()
			.gap_1()
			.min_w_0()
			// -- Content
			.child(message.role.clone())
			.children(message.text.as_ref().map(|text| {
				ZcContentView::new("message-text", text.clone()).with_render_mode(ZcContentRenderMode::Mono)
			}))
			.children(fallback.then(|| {
				div()
					// -- Layout
					.flex()
					.flex_col()
					.gap_1()
					.min_w_0()
					// -- Content
					.child("Stored message content")
					.child(
						ZcContentView::from_json("stored-message-content", json)
							.with_render_mode(ZcContentRenderMode::Mono),
					)
			}))
			.children(
				(!message.message_fields.is_empty())
					.then(|| self.div_fields("message-fields", "Message fields", &message.message_fields)),
			)
	}

	fn div_fields(&self, id: &'static str, label: &'static str, fields: &[RunAiPromptField]) -> impl IntoElement + use<> {
		div()
			.id(id)
			// -- Layout
			.flex()
			.flex_col()
			.gap_2()
			.min_w_0()
			// -- Content
			.child(label)
			.children(fields.iter().enumerate().map(|(index, field)| {
				div()
					.flex()
					.flex_col()
					.gap_1()
					.min_w_0()
					.child(format!("{}:", field.name))
					.child(
						ZcContentView::from_json(format!("field-value-{index}"), &field.value_json)
							.with_render_mode(ZcContentRenderMode::Mono),
					)
			}))
	}
}

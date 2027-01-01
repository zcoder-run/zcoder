use crate::gui::comp::ZcContentView;
use gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window, div};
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
			// -- Layout
			.flex()
			.flex_col()
			.gap_2()
			.min_w_0()
			// -- Content
			.children(multiple.then(|| format!("Call {}", call.call_number)))
			.children(call.messages.iter().map(|message| self.div_message(message)))
			.children((!call.request_fields.is_empty()).then(|| self.div_fields("Request fields", &call.request_fields)))
	}

	fn div_message(&self, message: &RunAiPromptMessage) -> impl IntoElement + use<> {
		let json = message.content_json.as_str();
		let is_json_string = json.starts_with('"');
		let fallback = message.text.is_none() || !is_json_string;
		div()
			// -- Layout
			.flex()
			.flex_col()
			.gap_1()
			.min_w_0()
			// -- Content
			.child(message.role.clone())
			.children(message.text.as_ref().map(|text| ZcContentView::new(text.clone())))
			.children(fallback.then(|| {
				div()
					// -- Layout
					.min_w_0()
					// -- Content
					.child("Stored message content")
					.child(ZcContentView::new(json.to_owned()))
			}))
			.children((!message.message_fields.is_empty()).then(|| self.div_fields("Message fields", &message.message_fields)))
	}

	fn div_fields(&self, label: &'static str, fields: &[RunAiPromptField]) -> impl IntoElement + use<> {
		div()
			// -- Layout
			.flex()
			.flex_col()
			.min_w_0()
			// -- Content
			.child(label)
			.children(fields.iter().map(|field| ZcContentView::new(format!("{}: {}", field.name, field.value_json))))
	}
}

use crate::gui::assets::AppIcon;
use crate::gui::comp::{Bico, Ico, ZcContentRenderMode, ZcContentView};
use crate::gui::theme::ThemeColors;
use gpui::{
	App, InteractiveElement, IntoElement, ParentElement, Rems, RenderOnce, StatefulInteractiveElement, Styled,
	Transformation, Window, div, percentage, px, relative, rems, transparent_black,
};
use gpui_component::StyledExt as _;
use std::collections::HashSet;
use std::rc::Rc;
use zc_router::{RunAiPrompt, RunAiPromptField, RunAiPromptMessage};

#[derive(IntoElement)]
pub(super) struct AiPromptView {
	calls: Rc<[RunAiPrompt]>,
	toggled_messages: Rc<HashSet<[usize; 2]>>,
	focused_message: Option<[usize; 2]>,
	toggle: ToggleMessage,
}

type ToggleMessage = Rc<dyn Fn([usize; 2], &mut Window, &mut App)>;

/// Constructor.
impl AiPromptView {
	pub(super) fn new(
		calls: Rc<[RunAiPrompt]>,
		toggled_messages: Rc<HashSet<[usize; 2]>>,
		focused_message: Option<[usize; 2]>,
		toggle: impl Fn([usize; 2], &mut Window, &mut App) + 'static,
	) -> Self {
		Self {
			calls,
			toggled_messages,
			focused_message,
			toggle: Rc::new(toggle),
		}
	}
}

/// Rendering.
impl RenderOnce for AiPromptView {
	fn render(self, _win: &mut Window, app: &mut App) -> impl IntoElement {
		let multiple = self.calls.len() > 1;
		let Some(theme) = app.try_global::<ThemeColors>() else {
			return div().child("AI prompt display is unavailable.");
		};
		let role_width = rems(
			self.calls
				.iter()
				.flat_map(|call| &call.messages)
				.map(|message| role_label(&message.role).chars().count())
				.max()
				.unwrap_or_default() as f32
				* 0.75
				+ 0.25,
		);
		div()
			// -- Layout
			.flex()
			.flex_col()
			.gap_4()
			.min_w_0()
			// -- Content
			.children(
				self.calls
					.iter()
					.enumerate()
					.map(|(index, call)| self.div_call(index, call, multiple, theme, role_width, app)),
			)
	}
}

/// Sub Divs
impl AiPromptView {
	fn div_call(
		&self,
		index: usize,
		call: &RunAiPrompt,
		multiple: bool,
		theme: &ThemeColors,
		role_width: Rems,
		app: &App,
	) -> impl IntoElement + use<> {
		div()
			.id(format!("ai-prompt-call-{}", call.call_number))
			// -- Layout
			.flex()
			.flex_col()
			.gap_2()
			.min_w_0()
			// -- Content
			.children(multiple.then(|| format!("Call {}", call.call_number)))
			.children(call.messages.iter().enumerate().map(|(message_index, message)| {
				let request_fields = if message_index == 0 {
					call.request_fields.as_slice()
				} else {
					&[]
				};
				self.div_message([index, message_index], message, request_fields, theme, role_width, app)
			}))
			.children(
				(call.messages.is_empty() && !call.request_fields.is_empty())
					.then(|| self.div_request_header(&call.request_fields, theme)),
			)
	}

	fn div_message(
		&self,
		key: [usize; 2],
		message: &RunAiPromptMessage,
		request_fields: &[RunAiPromptField],
		theme: &ThemeColors,
		role_width: Rems,
		app: &App,
	) -> impl IntoElement + use<> {
		let [_, index] = key;
		let expanded = message.role.eq_ignore_ascii_case("user") ^ self.toggled_messages.contains(&key);
		let copy_text = message.text.as_deref().unwrap_or(&message.content_json);
		div()
			// -- Identity
			.id(format!("ai-prompt-message-{index}"))
			// -- Layout
			.flex()
			.flex_col()
			.gap_1()
			.min_w_0()
			// -- Content
			.child(
				div()
					// -- Layout
					.flex()
					.items_center()
					.gap_2()
					.min_w_0()
					// -- Content
					.child(self.div_message_header(key, message, request_fields, expanded, theme, role_width))
					.child(Bico::copy("copy-message", copy_text.to_owned(), "Copy message", app)),
			)
			.children(expanded.then(|| self.div_message_body(message)))
	}

	fn div_message_header(
		&self,
		key: [usize; 2],
		message: &RunAiPromptMessage,
		request_fields: &[RunAiPromptField],
		expanded: bool,
		theme: &ThemeColors,
		role_width: Rems,
	) -> impl IntoElement + use<> {
		let toggle = self.toggle.clone();
		let base = &theme.base;
		let role = role_label(&message.role);
		let role_color = match role {
			"User" => theme.chat.txt_prompt_user,
			"System" => theme.chat.txt_prompt_system,
			_ => base.txt_emphasis,
		};
		let role_icon = match role {
			"User" => Some(AppIcon::user()),
			"System" => Some(AppIcon::system()),
			"Assistant" => Some(AppIcon::robot()),
			_ => None,
		};
		let chevron = AppIcon::chevron_down();
		let chevron = if expanded {
			chevron
		} else {
			chevron.with_transformation(Transformation::rotate(percentage(0.75)))
		};
		let border = if self.focused_message == Some(key) {
			base.txt_emphasis
		} else {
			transparent_black()
		};
		div()
			// -- Identity
			.id("message-header")
			// -- Layout
			.flex()
			.items_center()
			.flex_1()
			.gap_2()
			.px_2()
			.py_1()
			.min_w_0()
			// -- Style
			.rounded_md()
			.text_color(base.txt_emphasis)
			.text_sm()
			.border_1()
			.border_color(border)
			.cursor_pointer()
			// -- Content
			.child(Ico::new(chevron, base.txt_emphasis))
			.child(
				div()
					.flex()
					.items_center()
					.w(rems(Ico::SIZE_REM))
					.flex_none()
					.children(role_icon.map(|icon| Ico::new(icon, role_color))),
			)
			.child(
				div()
					// -- Layout
					.w(role_width)
					.max_w(relative(0.45))
					.flex_none()
					// -- Style
					.font_semibold()
					.text_color(role_color)
					.truncate()
					// -- Content
					.child(role.to_owned()),
			)
			.children(message.message_fields.iter().map(|field| self.div_header_field("", field)))
			.children(request_fields.iter().map(|field| self.div_header_field("request.", field)))
			.children(
				(message.message_fields.is_empty() && request_fields.is_empty())
					.then(|| div().h(px(1.)).flex_1().bg(base.bkg_surface_raised)),
			)
			// -- Behavior
			.on_click(move |_, win, app| toggle(key, win, app))
	}

	fn div_header_field(&self, prefix: &str, field: &RunAiPromptField) -> impl IntoElement + use<> {
		let value = header_value(&field.value_json);
		div()
			// -- Layout
			.flex()
			.flex_1()
			.min_w_0()
			.items_center()
			.gap_1()
			.overflow_hidden()
			// -- Content
			.child(
				div()
					// -- Layout
					.flex_none()
					// -- Content
					.child("·"),
			)
			.child(
				div()
					// -- Layout
					.min_w_0()
					// -- Style
					.truncate()
					// -- Content
					.child(format!("{prefix}{}: {value}", field.name)),
			)
	}

	fn div_message_body(&self, message: &RunAiPromptMessage) -> impl IntoElement + use<> {
		div()
			// -- Layout
			.flex()
			.flex_col()
			.gap_1()
			.min_w_0()
			.px_2()
			// -- Content
			.children(message.text.as_ref().map(|text| {
				div()
					// -- Layout
					.flex()
					.flex_col()
					.gap_1()
					.min_w_0()
					// -- Content
					.child(ZcContentView::new("message-text", text.clone()).with_render_mode(ZcContentRenderMode::Mono))
			}))
	}

	fn div_request_header(&self, fields: &[RunAiPromptField], theme: &ThemeColors) -> impl IntoElement + use<> {
		div()
			.id("request-header")
			// -- Layout
			.flex()
			.items_center()
			.w_full()
			.gap_2()
			.min_w_0()
			.px_2()
			.py_1()
			// -- Style
			.rounded_md()
			.bg(theme.base.bkg_surface_raised)
			.text_color(theme.base.txt_emphasis)
			.text_sm()
			// -- Content
			.child("Request")
			.children(fields.iter().map(|field| self.div_header_field("", field)))
	}
}

// region:    --- Support

fn role_label(role: &str) -> &str {
	["User", "System", "Assistant", "Tool"]
		.into_iter()
		.find(|label| role.eq_ignore_ascii_case(label))
		.unwrap_or(role)
}

fn header_value(json: &str) -> String {
	use serde_json::Value;

	match serde_json::from_str::<Value>(json) {
		Ok(Value::String(text)) => text.split_whitespace().collect::<Vec<_>>().join(" "),
		Ok(value) => value.to_string(),
		Err(_) => json.split_whitespace().collect::<Vec<_>>().join(" "),
	}
}

// endregion: --- Support

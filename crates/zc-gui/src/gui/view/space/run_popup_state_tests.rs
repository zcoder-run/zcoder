type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use zc_router::RunAiPromptField;

#[test]
fn test_gui_view_run_popup_promotes_system_without_reordering_messages() -> Result<()> {
	// -- Setup & Fixtures
	let system_json = r#"[{"type":"text","text":"First"},{"type":"text","text":"Second"}]"#;
	let mut call = RunAiPrompt {
		call_number: 2,
		messages: ["user", "assistant", "tool"]
			.into_iter()
			.map(|role| RunAiPromptMessage {
				role: role.into(),
				text: None,
				content_json: "null".into(),
				message_fields: Vec::new(),
			})
			.collect(),
		request_fields: vec![
			RunAiPromptField {
				name: "system".into(),
				value_json: system_json.into(),
			},
			RunAiPromptField {
				name: "temperature".into(),
				value_json: "0.5".into(),
			},
		],
	};

	// -- Exec
	promote_system_message(&mut call);

	// -- Check
	let roles: Vec<_> = call.messages.iter().map(|message| message.role.as_str()).collect();
	assert_eq!(roles, ["user", "assistant", "tool", "system"]);
	let system = call.messages.last().ok_or("Missing system message")?;
	assert_eq!(system.text.as_deref(), Some("First\n\nSecond"));
	assert_eq!(system.content_json, system_json);
	assert_eq!(call.request_fields.len(), 1);
	assert_eq!(call.request_fields[0].name, "temperature");
	assert_eq!(system_message_text(r#""Be concise.""#).as_deref(), Some("Be concise."));
	assert_eq!(system_message_text(r#"[{"type":"image"}]"#), None);
	Ok(())
}

#[test]
fn test_gui_view_run_popup_tab_order_and_opening_fallback() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::*;
	let mut popup = open_popup();

	// -- Exec & Check
	assert_eq!(RunPopupTab::ORDER, [UserPrompt, AiPrompt, AiRawResponse, AiUserResponse]);
	assert_eq!(AiRawResponse.label(), "AI Raw Response");
	assert_eq!(AiUserResponse.label(), "AI User Response");
	for tab in [AiRawResponse, UserPrompt, AiUserResponse, AiPrompt] {
		assert_eq!(popup.wanted_tab(), Some(tab));
		popup.apply_body(tab, Ok(None));
	}
	assert_eq!(popup.wanted_tab(), None);
	assert_eq!(popup.active(), None);
	Ok(())
}

#[test]
fn test_gui_view_run_popup_read_failure_does_not_choose_another_opening_body() -> Result<()> {
	// -- Setup & Fixtures
	let mut popup = open_popup();

	// -- Exec
	popup.apply_body(RunPopupTab::AiRawResponse, Err("read failed".into()));

	// -- Check
	assert_eq!(popup.wanted_tab(), Some(RunPopupTab::AiRawResponse));
	assert!(matches!(
		popup.feedback(),
		Some((RunPopupTab::AiRawResponse, RunPopupFeedback::Error(_)))
	));
	assert_eq!(popup.active(), None);
	Ok(())
}

#[test]
fn test_gui_view_run_popup_unavailable_activation_hides_previous_content() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::*;
	let mut popup = open_popup();
	let raw = "  <AIPROG>\nreturn {}\n</AIPROG>\n";
	popup.apply_body(AiRawResponse, Ok(Some(RunPopupContent::Text(raw.into()))));
	popup.manual = true;
	popup.pending = Some(AiUserResponse);

	// -- Exec
	popup.apply_body(AiUserResponse, Ok(None));

	// -- Check
	assert_eq!(popup.active(), Some(AiUserResponse));
	assert!(popup.content().is_none());
	assert!(matches!(
		popup.entry(AiRawResponse).content.as_ref(),
		Some(RunPopupContent::Text(text)) if text.as_str() == raw
	));
	assert!(popup.is_unavailable(AiUserResponse));
	assert!(matches!(
		popup.feedback(),
		Some((AiUserResponse, RunPopupFeedback::Missing))
	));
	Ok(())
}

#[test]
fn test_gui_view_run_popup_empty_refresh_clears_cached_content() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::AiRawResponse;
	let mut popup = open_popup();
	popup.apply_body(AiRawResponse, Ok(Some(RunPopupContent::Text("raw".into()))));
	popup.entry_mut(AiRawResponse).stale = true;

	// -- Exec
	popup.apply_body(AiRawResponse, Ok(None));

	// -- Check
	assert_eq!(popup.active(), Some(AiRawResponse));
	assert!(popup.content().is_none());
	assert!(popup.is_unavailable(AiRawResponse));
	assert!(matches!(
		popup.feedback(),
		Some((AiRawResponse, RunPopupFeedback::Missing))
	));
	Ok(())
}

#[test]
fn test_gui_view_run_popup_refresh_and_reopen_retain_cached_content() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::*;
	let mut popup = open_popup();
	popup.apply_body(AiRawResponse, Ok(Some(RunPopupContent::Text("raw".into()))));
	popup.entry_mut(AiRawResponse).stale = true;

	// -- Exec & Check
	assert_eq!(popup.wanted_tab(), Some(AiRawResponse));
	popup.apply_body(AiRawResponse, Err("refresh failed".into()));
	assert!(popup.content().is_some());
	popup.close();
	assert_eq!(popup.wanted_tab(), None);
	assert!(popup.entry(AiRawResponse).content.is_some());

	popup.open = true;
	popup.apply_availability(Ok(Some(all_tabs())));
	assert_eq!(popup.wanted_tab(), Some(AiRawResponse));
	assert!(popup.entry(AiRawResponse).stale);
	assert!(popup.entry(AiRawResponse).content.is_some());
	Ok(())
}

#[test]
fn test_gui_view_run_popup_rejects_obsolete_body_replies() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::*;
	let mut popup = open_popup();
	let revision = popup.revision;

	// -- Exec & Check
	assert!(popup.accepts_body(AiRawResponse, revision));
	popup.pending = Some(AiPrompt);
	assert!(!popup.accepts_body(AiRawResponse, revision));
	assert!(popup.accepts_body(AiPrompt, revision));
	popup.revision += 1;
	assert!(!popup.accepts_body(AiPrompt, revision));
	popup.close();
	assert!(!popup.accepts_body(AiPrompt, popup.revision));
	Ok(())
}

// region:    --- Test Support

fn open_popup() -> RunPopupState {
	let mut popup = RunPopupState {
		open: true,
		..Default::default()
	};
	popup.apply_availability(Ok(Some(all_tabs())));
	popup
}

fn all_tabs() -> RunTabAvailability {
	RunTabAvailability {
		user_prompt: true,
		ai_prompt: true,
		ai_raw_response: true,
		ai_user_response: true,
		finished: true,
	}
}

// endregion: --- Test Support

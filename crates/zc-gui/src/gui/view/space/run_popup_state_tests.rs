type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;

#[test]
fn test_gui_view_run_popup_tab_order_and_opening_fallback() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::*;
	let mut popup = open_popup();

	// -- Exec & Check
	assert_eq!(RunPopupTab::ORDER, [UserPrompt, AiPrompt, AiResponse, UserResponse]);
	for tab in [AiResponse, UserPrompt, UserResponse, AiPrompt] {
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
	popup.apply_body(RunPopupTab::AiResponse, Err("read failed".into()));

	// -- Check
	assert_eq!(popup.wanted_tab(), Some(RunPopupTab::AiResponse));
	assert!(matches!(popup.feedback(), Some((RunPopupTab::AiResponse, RunPopupFeedback::Error(_)))));
	assert_eq!(popup.active(), None);
	Ok(())
}

#[test]
fn test_gui_view_run_popup_unavailable_activation_hides_previous_content() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::*;
	let mut popup = open_popup();
	let raw = "  <AIPROG>\nreturn {}\n</AIPROG>\n";
	popup.apply_body(AiResponse, Ok(Some(RunPopupContent::Text(raw.into()))));
	popup.manual = true;
	popup.pending = Some(UserResponse);

	// -- Exec
	popup.apply_body(UserResponse, Ok(None));

	// -- Check
	assert_eq!(popup.active(), Some(UserResponse));
	assert!(popup.content().is_none());
	assert!(matches!(
		popup.entry(AiResponse).content.as_ref(),
		Some(RunPopupContent::Text(text)) if text.as_str() == raw
	));
	assert!(popup.is_unavailable(UserResponse));
	assert!(matches!(popup.feedback(), Some((UserResponse, RunPopupFeedback::Missing))));
	Ok(())
}

#[test]
fn test_gui_view_run_popup_empty_refresh_clears_cached_content() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::AiResponse;
	let mut popup = open_popup();
	popup.apply_body(AiResponse, Ok(Some(RunPopupContent::Text("raw".into()))));
	popup.entry_mut(AiResponse).stale = true;

	// -- Exec
	popup.apply_body(AiResponse, Ok(None));

	// -- Check
	assert_eq!(popup.active(), Some(AiResponse));
	assert!(popup.content().is_none());
	assert!(popup.is_unavailable(AiResponse));
	assert!(matches!(popup.feedback(), Some((AiResponse, RunPopupFeedback::Missing))));
	Ok(())
}

#[test]
fn test_gui_view_run_popup_refresh_and_reopen_retain_cached_content() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::*;
	let mut popup = open_popup();
	popup.apply_body(AiResponse, Ok(Some(RunPopupContent::Text("raw".into()))));
	popup.entry_mut(AiResponse).stale = true;

	// -- Exec & Check
	assert_eq!(popup.wanted_tab(), Some(AiResponse));
	popup.apply_body(AiResponse, Err("refresh failed".into()));
	assert!(popup.content().is_some());
	popup.close();
	assert_eq!(popup.wanted_tab(), None);
	assert!(popup.entry(AiResponse).content.is_some());

	popup.open = true;
	popup.apply_availability(Ok(Some(all_tabs())));
	assert_eq!(popup.wanted_tab(), Some(AiResponse));
	assert!(popup.entry(AiResponse).stale);
	assert!(popup.entry(AiResponse).content.is_some());
	Ok(())
}

#[test]
fn test_gui_view_run_popup_rejects_obsolete_body_replies() -> Result<()> {
	// -- Setup & Fixtures
	use RunPopupTab::*;
	let mut popup = open_popup();
	let revision = popup.revision;

	// -- Exec & Check
	assert!(popup.accepts_body(AiResponse, revision));
	popup.pending = Some(AiPrompt);
	assert!(!popup.accepts_body(AiResponse, revision));
	assert!(popup.accepts_body(AiPrompt, revision));
	popup.revision += 1;
	assert!(!popup.accepts_body(AiPrompt, revision));
	popup.close();
	assert!(!popup.accepts_body(AiPrompt, popup.revision));
	Ok(())
}

// region:    --- Test Support

fn open_popup() -> RunPopupState {
	let mut popup = RunPopupState { open: true, ..Default::default() };
	popup.apply_availability(Ok(Some(all_tabs())));
	popup
}

fn all_tabs() -> RunTabAvailability {
	RunTabAvailability {
		user_prompt: true,
		ai_prompt: true,
		ai_response: true,
		user_response: true,
		finished: true,
	}
}

// endregion: --- Test Support

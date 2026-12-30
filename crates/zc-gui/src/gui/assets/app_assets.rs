use super::AppIcon;
use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

pub(in crate::gui) struct AppAssets;

/// Embedded asset lookup.
impl AssetSource for AppAssets {
	fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
		Ok(ICONS.iter().find(|(name, _)| *name == path).map(|(_, bytes)| Cow::Borrowed(*bytes)))
	}

	fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
		Ok(ICONS.iter().map(|&(name, _)| name).filter(|name| name.starts_with(path)).map(SharedString::from).collect())
	}
}

// region:    --- Support

const ICONS: &[(&str, &[u8])] = &[
	(AppIcon::CHEVRON_DOWN, include_bytes!("icons/chevron-down.svg")),
	(AppIcon::RUN_PROMPT, include_bytes!("icons/run-prompt.svg")),
	(AppIcon::RUN_RESPONSE, include_bytes!("icons/run-response.svg")),
	(AppIcon::THEME_DARK, include_bytes!("icons/theme-dark.svg")),
	(AppIcon::THEME_LIGHT, include_bytes!("icons/theme-light.svg")),
];

// endregion: --- Support

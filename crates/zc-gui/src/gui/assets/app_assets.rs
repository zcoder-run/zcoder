use gpui::{AssetSource, SharedString};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use zc_asset::{Error, extract_asset, list_asset_paths};

const GUI_ASSET_PREFIX: &str = "gui/";

pub(in crate::gui) struct AppAssets {
	assets: Assets,
	keys_by_path: BTreeMap<String, String>,
}

type Assets = HashMap<String, Vec<u8>>;

/// Archive initialization.
impl AppAssets {
	pub(in crate::gui) fn from_archive() -> zc_asset::Result<Self> {
		let mut assets = Assets::new();
		let mut keys_by_path = BTreeMap::new();

		for archive_path in list_asset_paths(GUI_ASSET_PREFIX)? {
			let path = archive_path
				.strip_prefix(GUI_ASSET_PREFIX)
				.ok_or_else(|| Error::custom(format!("Invalid GUI asset path: {archive_path}")))?;
			let key = Path::new(path)
				.file_stem()
				.and_then(|stem| stem.to_str())
				.ok_or_else(|| Error::custom(format!("Missing filename stem for GUI asset: {archive_path}")))?;
			if assets.contains_key(key) {
				return Err(Error::custom(format!("Duplicate GUI asset key {key}: {archive_path}")));
			}

			assets.insert(key.to_owned(), extract_asset(&archive_path)?);
			keys_by_path.insert(path.to_owned(), key.to_owned());
		}

		Ok(Self { assets, keys_by_path })
	}
}

/// Embedded asset lookup.
impl AssetSource for AppAssets {
	fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
		Ok(self
			.keys_by_path
			.get(path)
			.and_then(|key| self.assets.get(key))
			.cloned()
			.map(Cow::Owned))
	}

	fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
		Ok(self
			.keys_by_path
			.keys()
			.map(String::as_str)
			.filter(|name| name.starts_with(path))
			.map(SharedString::from)
			.collect())
	}
}

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::*;
	use crate::gui::assets::AppIcon;

	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	#[test]
	fn test_app_assets_load_archive() -> Result<()> {
		let source = AppAssets::from_archive()?;
		let archive_paths = list_asset_paths(GUI_ASSET_PREFIX)?;

		assert_eq!(source.assets.len(), archive_paths.len());
		for path in archive_paths {
			let relative_path = path.strip_prefix(GUI_ASSET_PREFIX).ok_or("missing GUI asset prefix")?;
			let bytes = source.load(relative_path)?.ok_or("GUI asset did not load")?;
			assert_eq!(bytes.as_ref(), extract_asset(&path)?.as_slice());
		}

		for path in [
			AppIcon::CB_COPY,
			AppIcon::CHEVRON_DOWN,
			AppIcon::GLOBAL,
			AppIcon::ROBOT,
			AppIcon::RUN_PROMPT,
			AppIcon::RUN_RESPONSE,
			AppIcon::SPACE,
			AppIcon::SYSTEM,
			AppIcon::THEME_DARK,
			AppIcon::THEME_LIGHT,
			AppIcon::USER,
		] {
			let bytes = source.load(path)?.ok_or("icon did not load")?;
			assert!(bytes.starts_with(b"<svg"));
		}

		assert_eq!(
			source.list(AppIcon::CHEVRON_DOWN)?,
			vec![SharedString::from(AppIcon::CHEVRON_DOWN)]
		);
		Ok(())
	}

	#[test]
	fn test_app_assets_missing_path() -> Result<()> {
		let source = AppAssets::from_archive()?;

		assert!(source.load("missing.svg")?.is_none());
		assert!(source.list("missing.svg")?.is_empty());
		Ok(())
	}
}

// endregion: --- Tests

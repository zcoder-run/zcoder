use gpui::{App, Bounds, Context, Pixels, Size, Window, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};
use simple_fs::{SPath, ensure_file_dir};
use std::fs;
use zc_common::dirs::zbase_dir;

const LAST_WINDOWS_FILE: &str = "last_windows.toml";
const LAST_WINDOWS_TEMP_FILE: &str = "last_windows.toml.tmp";

pub(in crate::gui) struct WindowBoundsStore {
	cache_dir: SPath,
	saved: Option<SavedBounds>,
}

pub(in crate::gui) fn restore_window_bounds(
	app: &App,
	default_size: Size<Pixels>,
) -> (Bounds<Pixels>, Option<WindowBoundsStore>) {
	let store = match zbase_dir() {
		Ok(base_dir) => Some(WindowBoundsStore::load(base_dir.join(".cache"))),
		Err(error) => {
			eprintln!("Could not resolve the zcoder window bounds cache: {error}");
			None
		}
	};
	let bounds = store
		.as_ref()
		.and_then(|store| store.saved)
		.map(|saved| Bounds {
			origin: point(px(saved.x), px(saved.y)),
			size: size(px(saved.width), px(saved.height)),
		})
		.unwrap_or_else(|| Bounds::centered(None, default_size, app));
	(bounds, store)
}

/// Window tracking
impl WindowBoundsStore {
	pub(in crate::gui) fn track<T: 'static>(
		mut self,
		initial_bounds: Bounds<Pixels>,
		win: &mut Window,
		cx: &mut Context<T>,
	) {
		self.save(initial_bounds);
		cx.observe_window_bounds(win, move |_, win, _| {
			if let WindowBounds::Windowed(bounds) = win.window_bounds() {
				self.save(bounds);
			}
		})
		.detach();
	}
}

// region:    --- Support

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
struct SavedBounds {
	x: f32,
	y: f32,
	width: f32,
	height: f32,
}

/// Validation
impl SavedBounds {
	fn is_valid(&self) -> bool {
		self.x.is_finite()
			&& self.y.is_finite()
			&& self.width.is_finite()
			&& self.height.is_finite()
			&& self.width > 0.
			&& self.height > 0.
	}
}

/// Cache I/O
impl WindowBoundsStore {
	fn load(cache_dir: SPath) -> Self {
		let path = cache_dir.join(LAST_WINDOWS_FILE);
		let saved = fs::read_to_string(path.as_std_path())
			.ok()
			.and_then(|source| parse_saved_bounds(&source));
		Self { cache_dir, saved }
	}

	fn save(&mut self, bounds: Bounds<Pixels>) {
		let saved = SavedBounds {
			x: f32::from(bounds.origin.x),
			y: f32::from(bounds.origin.y),
			width: f32::from(bounds.size.width),
			height: f32::from(bounds.size.height),
		};
		if !saved.is_valid() || self.saved == Some(saved) {
			return;
		}

		match self.write(saved) {
			Ok(()) => self.saved = Some(saved),
			Err(error) => eprintln!("Could not save the zcoder window bounds: {error}"),
		}
	}

	fn write(&self, saved: SavedBounds) -> Result<(), Box<dyn std::error::Error>> {
		let path = self.cache_dir.join(LAST_WINDOWS_FILE);
		let temp_path = self.cache_dir.join(LAST_WINDOWS_TEMP_FILE);
		let content = toml::to_string(&saved)?;
		ensure_file_dir(&path)?;
		fs::write(temp_path.as_std_path(), content)?;
		fs::rename(temp_path.as_std_path(), path.as_std_path())?;
		Ok(())
	}
}

fn parse_saved_bounds(source: &str) -> Option<SavedBounds> {
	toml::from_str::<SavedBounds>(source).ok().filter(SavedBounds::is_valid)
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::*;

	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	#[test]
	fn test_window_bounds_toml_round_trip() -> Result<()> {
		let bounds = SavedBounds {
			x: -1200.,
			y: 32.,
			width: 1600.,
			height: 800.,
		};

		let encoded = toml::to_string(&bounds)?;

		assert_eq!(parse_saved_bounds(&encoded), Some(bounds));
		Ok(())
	}

	#[test]
	fn test_window_bounds_rejects_invalid_toml() {
		for source in [
			"",
			"width = [",
			"x = 0.0\ny = 0.0\nwidth = 0.0\nheight = 800.0",
			"x = 0.0\ny = 0.0\nwidth = 1600.0\nheight = -1.0",
			"x = inf\ny = 0.0\nwidth = 1600.0\nheight = 800.0",
		] {
			assert_eq!(parse_saved_bounds(source), None, "source: {source:?}");
		}
	}
}

// endregion: --- Tests

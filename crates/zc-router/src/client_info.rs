use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

// region:    --- Types

/// Identity a client announces when it attaches to the base.
///
/// `space_dir` is the workspace root and the sole identity key. `label` is display
/// metadata for server logs and listings; it is derived from `space_dir` when not
/// set explicitly and never participates in the get-or-create lookup.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientInfo {
	pub space_dir: String,
	pub label: Option<String>,
	#[serde(default)]
	pub kind: ClientKind,
}

/// Identifies the frontend independently of the role of a particular connection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientKind {
	#[default]
	Tui,
	App,
	Cli,
}

// endregion: --- Types

// region:    --- ClientInfo Constructors

impl ClientInfo {
	/// Builds client info from a workspace directory, deriving the label from the
	/// last two path components (for example `dev/zcoder`).
	pub fn from_space_dir(space_dir: impl Into<String>) -> Self {
		let space_dir = space_dir.into();
		let label = label_from_dir(&space_dir);
		Self {
			space_dir,
			label,
			kind: ClientKind::default(),
		}
	}

	/// Sets an explicit label, replacing the derived one.
	pub fn with_label(mut self, label: impl Into<String>) -> Self {
		self.label = Some(label.into());
		self
	}

	pub fn with_kind(mut self, kind: ClientKind) -> Self {
		self.kind = kind;
		self
	}
}

// endregion: --- ClientInfo Constructors

// region:    --- Support

pub(crate) mod legacy_attach_serde {
	use super::{ClientInfo, ClientKind};
	use serde::{Deserialize, Deserializer, Serialize, Serializer};

	// Postcard structs are positional. The original attach must retain exactly two fields.
	#[derive(Serialize, Deserialize)]
	struct LegacyAttach<'a> {
		space_dir: std::borrow::Cow<'a, str>,
		label: Option<std::borrow::Cow<'a, str>>,
	}

	pub fn serialize<S: Serializer>(info: &ClientInfo, serializer: S) -> Result<S::Ok, S::Error> {
		LegacyAttach {
			space_dir: info.space_dir.as_str().into(),
			label: info.label.as_deref().map(Into::into),
		}
		.serialize(serializer)
	}

	pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ClientInfo, D::Error> {
		let legacy = LegacyAttach::deserialize(deserializer)?;
		Ok(ClientInfo {
			space_dir: legacy.space_dir.into_owned(),
			label: legacy.label.map(std::borrow::Cow::into_owned),
			kind: ClientKind::Tui,
		})
	}
}

/// Derives the display label from the last two path components of a directory.
fn label_from_dir(space_dir: &str) -> Option<String> {
	let parts: Vec<String> = Path::new(space_dir)
		.components()
		.filter_map(|component| match component {
			Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
			_ => None,
		})
		.collect();

	match parts.len() {
		0 => None,
		1 => Some(parts[0].clone()),
		_ => {
			let last = parts.len() - 1;
			Some(format!("{}/{}", parts[last - 1], parts[last]))
		}
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[test]
	fn test_client_info_serde_roundtrip() -> Result<()> {
		// -- Setup & Fixtures
		let info = ClientInfo::from_space_dir("/home/dev/zcoder");

		// -- Exec
		let json = serde_json::to_string(&info)?;
		let back: ClientInfo = serde_json::from_str(&json)?;

		// -- Check
		assert_eq!(back.space_dir, "/home/dev/zcoder");
		assert_eq!(back.label.as_deref(), Some("dev/zcoder"));

		Ok(())
	}

	#[test]
	fn test_client_info_label_derivation() -> Result<()> {
		// -- Deep path
		let info = ClientInfo::from_space_dir("/home/dev/zcoder");
		assert_eq!(info.label.as_deref(), Some("dev/zcoder"));

		// -- Single component
		let info = ClientInfo::from_space_dir("zcoder");
		assert_eq!(info.label.as_deref(), Some("zcoder"));

		// -- Root path
		let info = ClientInfo::from_space_dir("/");
		assert_eq!(info.label, None);

		Ok(())
	}

	#[test]
	fn test_client_info_with_label_override() -> Result<()> {
		// -- Exec
		let info = ClientInfo::from_space_dir("/home/dev/zcoder").with_label("custom");

		// -- Check
		assert_eq!(info.space_dir, "/home/dev/zcoder");
		assert_eq!(info.label.as_deref(), Some("custom"));

		Ok(())
	}
}

// endregion: --- Tests

use crate::Result;
use serde::Serialize;
use serde_json::Value;

/// Handlebars render data, a thin wrapper around a `serde_json::Value`.
///
/// Use `HbsData::from_serializable` to build `HbsData` from any `Serialize` value.
/// A blanket `TryFrom` is not possible here: it would conflict with the reflexive
/// `TryFrom<T> for T` implementation in core, which overlaps through `Into`.
#[derive(Debug, Clone, Default)]
pub struct HbsData(Value);

/// Constructors
impl HbsData {
	/// Creates `HbsData` from any `Serialize` value, owned or by reference.
	pub fn from_serializable(value: impl Serialize) -> Result<Self> {
		let value = serde_json::to_value(value)?;
		Ok(Self(value))
	}
}

/// Accessors
impl HbsData {
	/// Returns the underlying JSON value.
	pub(super) fn as_value(&self) -> &Value {
		&self.0
	}
}

// region:    --- Froms

/// Uses a JSON null context when no data is supplied.
impl From<Option<HbsData>> for HbsData {
	fn from(value: Option<HbsData>) -> Self {
		value.unwrap_or_default()
	}
}

// endregion: --- Froms

// region:    --- Tests

#[cfg(test)]
#[path = "hbs_data_tests.rs"]
mod tests;

// endregion: --- Tests

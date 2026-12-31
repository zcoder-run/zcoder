use derive_more::{Display, From};
use std::convert::Infallible;

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Debug, Display, From)]
#[display("{self:?}")]
pub enum Error {
	#[from(String, &String, &str)]
	Custom(String),

	// -- Externals
	#[from]
	Io(std::io::Error),
	#[from]
	Json(serde_json::Error),
	#[from]
	Handlebars(handlebars::RenderError),
	#[from]
	SimpleFs(simple_fs::Error),
	#[from]
	YamlSerde(yaml_serde::Error),
	#[from]
	Clipboard(arboard::Error),

	// -- External
	Tx(String),
	Rx(String),
}

// region:    --- Custom

impl Error {
	pub fn custom(val: impl Into<String>) -> Self {
		Self::Custom(val.into())
	}

	pub fn custom_from_err(err: impl std::error::Error) -> Self {
		Self::Custom(err.to_string())
	}
}

// endregion: --- Custom

// region:    --- Froms

/// Allows infallible conversions to use the crate's error type.
impl From<Infallible> for Error {
	fn from(value: Infallible) -> Self {
		match value {}
	}
}

// endregion: --- Froms

// region:    --- Error Boilerplate

impl std::error::Error for Error {}

// endregion: --- Error Boilerplate

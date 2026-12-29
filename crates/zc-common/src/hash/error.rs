use derive_more::Display;

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Debug, Display)]
pub enum Error {
	#[display("Cannot open file for hashing: {source}")]
	FileOpen { source: std::io::Error },

	#[display("Cannot hash stream: {source}")]
	StreamRead { source: std::io::Error },
}

impl std::error::Error for Error {
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Self::FileOpen { source } | Self::StreamRead { source } => Some(source),
		}
	}
}

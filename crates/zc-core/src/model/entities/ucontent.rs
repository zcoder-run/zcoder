use crate::model::{EpochUs, Id};
use modql::SqliteFromRow;
use modql::field::Fields;
use serde::{Deserialize, Serialize};

// region:    --- Types

/// A stored text payload that multiple records can reference.
#[derive(Debug, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct Ucontent {
	// -- Keys
	pub id: Id,

	// -- Timestamps
	pub ctime: EpochUs,
	pub mtime: EpochUs,

	// -- Props
	/// Raw 32-byte BLAKE3 digest of the type flag, byte length, and payload.
	pub hash: Vec<u8>,

	/// Identifies JSON text without implying that it has been validated.
	pub is_json: bool,
	pub content: Option<String>,
}

#[derive(Debug, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct UcontentForCreate {
	pub hash: Vec<u8>,
	pub is_json: bool,
	pub content: Option<String>,
}

// endregion: --- Types

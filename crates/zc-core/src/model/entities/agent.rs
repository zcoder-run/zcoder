use crate::model::{EpochUs, Id};
use modql::SqliteFromRow;
use modql::field::Fields;
use serde::{Deserialize, Serialize};

// region:    --- Types

#[derive(Debug, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct Agent {
	// -- Keys
	pub id: Id,

	/// `None` identifies an agent available in every space.
	pub space_id: Option<Id>,

	// -- Timestamps
	pub ctime: EpochUs,
	pub mtime: EpochUs,

	// -- Props
	pub name: String,
	pub main_tmpl: Option<String>,

	/// Raw BLAKE3 digest of the stored template, absent when there is no template.
	pub main_tmpl_hash_b3: Option<Vec<u8>>,
}

/// A visible agent's identity and scope, without its template.
#[derive(Debug, Clone, SqliteFromRow, Serialize, Deserialize)]
pub struct AgentSummary {
	pub id: Id,
	pub space_id: Option<Id>,
	pub name: String,
}

// endregion: --- Types

/// Scope
impl Agent {
	pub fn is_global(&self) -> bool {
		self.space_id.is_none()
	}
}

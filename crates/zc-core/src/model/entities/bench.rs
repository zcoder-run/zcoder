use crate::model::{EpochUs, Id};
use modql::SqliteFromRow;
use modql::field::Fields;
use serde::{Deserialize, Serialize};

// region:    --- Types

#[derive(Debug, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct Bench {
	// -- Keys
	pub id: Id,
	pub space_id: Id,

	// -- Timestamps
	pub ctime: EpochUs,
	pub mtime: EpochUs,

	/// Last activity, at least as recent as `mtime`.
	pub ltime: EpochUs,

	// -- Props
	pub name: String,

	/// Position `-1` is reserved for the active default.
	pub position: Option<i64>,

	/// Only `Some(true)` means archived.
	pub archived: Option<bool>,
}

#[derive(Debug, Clone, Copy)]
pub struct ArchiveDefault {
	pub new_default_bench_id: Id,
}

// endregion: --- Types

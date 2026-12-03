use crate::model::{EpochUs, Id};
use modql::SqliteFromRow;
use modql::field::Fields;
use modql::filter::ListOptions;
use serde::{Deserialize, Serialize};

// region:    --- Types

#[derive(Debug, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct Space {
	pub id: Id,

	pub ctime: EpochUs,
	pub mtime: EpochUs,

	pub dir: String,
	pub label: Option<String>,
}

#[derive(Debug, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct SpaceForCreate {
	pub dir: String,
	pub label: Option<String>,
}

/// List options for querying workspaces.
pub type ListSpaceOptions = ListOptions;

// endregion: --- Types

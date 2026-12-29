use crate::model::{EpochUs, Id};
use modql::SqliteFromRow;
use modql::field::Fields;
use modql::filter::ListOptions;
use serde::{Deserialize, Serialize};

// region:    --- Types

#[derive(Debug, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct Run {
	// -- Keys
	pub id: Id,
	pub space_id: Option<Id>,

	// -- Timestamps
	pub ctime: EpochUs,
	pub mtime: EpochUs,

	// -- Props
	pub prompt: Option<String>,
	pub answer: Option<String>,
	pub error: Option<String>,
	pub end: Option<EpochUs>,
	pub end_state: Option<String>,
	pub total_cost: Option<f64>,

	#[serde(rename = "air_idx_seq")]
	pub aixc_idx_seq: i64,
}

#[derive(Debug, Default, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct RunForCreate {
	pub space_id: Option<Id>,
	pub prompt: Option<String>,
	pub answer: Option<String>,
}

#[derive(Debug, Default, Clone, Fields, SqliteFromRow, Serialize, Deserialize)]
pub struct RunForUpdate {
	pub space_id: Option<Id>,
	pub prompt: Option<String>,
	pub answer: Option<String>,
	pub error: Option<String>,
	pub end: Option<EpochUs>,
	pub end_state: Option<String>,
	pub total_cost: Option<f64>,
}

/// End state for a Run execution.
#[derive(Debug, Clone, PartialEq, Eq, derive_more::Display, Serialize, Deserialize)]
pub enum RunEndState {
	#[display("success")]
	Success,
	#[display("error")]
	Error,
	#[display("cancelled")]
	Cancelled,
}

/// List options for querying runs.
pub type ListRunOptions = ListOptions;

// endregion: --- Types

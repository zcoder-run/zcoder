use crate::model::db::DbTx;
use crate::model::{Agent, EpochUs, Error, Id, ModelManager, Result};
use rusqlite::params;
use uuid::Uuid;
use zc_common::hash::b3_hash_string;

pub struct AgentBmc;

/// Lookups
impl AgentBmc {
	/// Looks up an exact name in one scope. `None` selects the global scope without fallback.
	pub async fn get_by_name(mm: &ModelManager, name: &str, space_id: Option<Id>) -> Result<Option<Agent>> {
		let name = name.to_owned();
		match space_id {
			Some(space_id) => {
				mm.db()
					.fetch_first_in_blocking(
						"SELECT id, space_id, ctime, mtime, name, main_tmpl, main_tmpl_hash_b3
						 FROM agent WHERE space_id = ?1 AND name = ?2 LIMIT 1",
						(space_id, name),
					)
					.await
			}
			None => {
				mm.db()
					.fetch_first_in_blocking(
						"SELECT id, space_id, ctime, mtime, name, main_tmpl, main_tmpl_hash_b3
						 FROM agent WHERE space_id IS NULL AND name = ?1 LIMIT 1",
						[name],
					)
					.await
			}
		}
	}
}

/// Writes
impl AgentBmc {
	/// Returns the inserted ID, or `None` if the global name already exists.
	pub async fn create_global_if_missing(
		mm: &ModelManager,
		name: &str,
		main_tmpl: Option<&str>,
	) -> Result<Option<Id>> {
		let name = name.to_owned();
		let main_tmpl = main_tmpl.map(str::to_owned);

		mm.db()
			.exec_in_blocking_tx(move |tx| insert_global_if_missing(tx, &name, main_tmpl.as_deref()))
			.await
	}

	pub(crate) fn create_global_if_missing_sync(
		mm: &ModelManager,
		name: &str,
		main_tmpl: Option<&str>,
	) -> Result<Option<Id>> {
		mm.db().exec_in_tx_sync(|tx| insert_global_if_missing(tx, name, main_tmpl))
	}
}

// region:    --- Support

fn insert_global_if_missing(tx: &DbTx<'_>, name: &str, main_tmpl: Option<&str>) -> Result<Option<Id>> {
	let main_tmpl = main_tmpl.map(str::trim).filter(|tmpl| !tmpl.is_empty());
	let main_tmpl_hash_b3 = main_tmpl
		.map(b3_hash_string)
		.transpose()
		.map_err(|err| Error::cc(format!("Cannot hash template for agent '{name}'"), err))?
		.map(|hash| hash.as_bytes().to_vec());

	let id = Id::from(Uuid::now_v7());
	let now = EpochUs::now();
	tx.exec_returning_as_optional(
		"INSERT INTO agent (id, ctime, mtime, name, main_tmpl, main_tmpl_hash_b3)
		 VALUES (?1, ?2, ?2, ?3, ?4, ?5)
		 ON CONFLICT(name) WHERE space_id IS NULL DO NOTHING RETURNING id",
		params![id, now, name, main_tmpl, main_tmpl_hash_b3],
	)
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "agent_bmc_tests.rs"]
mod tests;

// endregion: --- Tests

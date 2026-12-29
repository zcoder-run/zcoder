use crate::model::db::DbTx;
use crate::model::support::DbBmc;
use crate::model::support::prep_fields::prep_fields_for_create;
use crate::model::{EntityAction, EntityType, Id, ModelChangeEvent, ModelManager, RelIds, Result, UcontentForCreate, get_model_bus};
use modql::field::HasSqliteFields;
use rusqlite::params_from_iter;
use zc_common::hash::B3Hasher;

pub struct UcontentBmc;

/// Text storage
impl UcontentBmc {
	/// Stores text if its digest is not already present and returns the payload ID.
	/// The JSON flag is included in the digest but does not validate the text.
	pub async fn get_or_create_for_text(mm: &ModelManager, content: &str, is_json: bool) -> Result<Id> {
		let (id, inserted) = mm
			.db()
			.exec_in_tx(|tx| Self::get_or_create_for_text_in_tx(tx, content, is_json))
			.await?;

		if inserted {
			get_model_bus().publish(ModelChangeEvent::new(
				Self::ENTITY_TYPE,
				EntityAction::Created,
				Some(id),
				RelIds::default(),
			));
		}

		Ok(id)
	}
}

/// Controller metadata
impl DbBmc for UcontentBmc {
	const TABLE: &'static str = "ucontent";
	const ENTITY_TYPE: EntityType = EntityType::Ucontent;
}

// region:    --- Support

/// Persistence helpers
impl UcontentBmc {
	/// Returns the payload ID and whether it was inserted. The caller owns event publication after commit.
	pub(in crate::model) fn get_or_create_for_text_in_tx(
		tx: &DbTx<'_>,
		content: &str,
		is_json: bool,
	) -> Result<(Id, bool)> {
		let mut hasher = B3Hasher::new();
		hasher.update(format!("is_json={is_json}"));
		hasher.update(format!("length={}", content.len()));
		hasher.update(content);
		let hash = hasher.finalize();

		if let Some(id) = tx.exec_returning_as_optional(
			"SELECT id FROM ucontent WHERE hash = ? LIMIT 1",
			[hash.as_bytes().as_slice()],
		)? {
			return Ok((id, false));
		}

		let input = UcontentForCreate {
			hash: hash.as_bytes().to_vec(),
			is_json,
			content: Some(content.to_string()),
		};
		let mut fields = input.sqlite_not_none_fields();
		prep_fields_for_create::<Self>(&mut fields);

		let sql = format!(
			"INSERT INTO {} ({}) VALUES ({}) RETURNING id",
			Self::table_ref(),
			fields.sql_columns(),
			fields.sql_placeholders()
		);
		let id = tx.exec_returning_as(&sql, params_from_iter(fields.values_as_dyn_to_sql_vec()))?;
		Ok((id, true))
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "ucontent_bmc_tests.rs"]
mod tests;

// endregion: --- Tests

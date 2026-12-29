use crate::model::support::{self, DbBmc};
use crate::model::{EntityType, Id, ModelManager, Result, UcontentForCreate};
use modql::field::HasSqliteFields;
use zc_common::hash::{B3Hasher, Hash};

pub struct UcontentBmc;

/// Text storage
impl UcontentBmc {
	/// Stores text if its digest is not already present and returns the payload ID.
	/// The JSON flag is included in the digest but does not validate the text.
	pub async fn get_or_create_for_text(mm: &ModelManager, content: &str, is_json: bool) -> Result<Id> {
		let mut hasher = B3Hasher::new();
		hasher.update(format!("is_json={is_json}"));
		hasher.update(format!("length={}", content.len()));
		hasher.update(content);
		let hash = hasher.finalize();

		if let Some(id) = Self::get_id_by_hash(mm, &hash).await? {
			return Ok(id);
		}

		let input = UcontentForCreate {
			hash: hash.as_bytes().to_vec(),
			is_json,
			content: Some(content.to_string()),
		};
		Self::create(mm, input).await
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
	async fn get_id_by_hash(mm: &ModelManager, hash: &Hash) -> Result<Option<Id>> {
		mm.db()
			.exec_returning_as_optional("SELECT id FROM ucontent WHERE hash = ? LIMIT 1", [hash.as_bytes().as_slice()])
			.await
	}

	async fn create(mm: &ModelManager, input: UcontentForCreate) -> Result<Id> {
		support::create::<Self>(mm, input.sqlite_not_none_fields()).await
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "ucontent_bmc_tests.rs"]
mod tests;

// endregion: --- Tests

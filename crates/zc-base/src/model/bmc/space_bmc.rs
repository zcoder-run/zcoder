use crate::model::db::DbTx;
use crate::model::support::{self, DbBmc};
use crate::model::{
	ArchiveDefault, EntityAction, EntityType, EpochUs, Id, ListSpaceOptions, ModelChangeEvent, ModelManager, RelIds,
	Result, Space, SpaceForCreate, get_model_bus,
};
use modql::field::{Fields, HasSqliteFields};
use rusqlite::params;
use std::path::Path;
use std::sync::LazyLock;
use tokio::sync::watch;
use uuid::Uuid;

// region:    --- Bmc

pub struct SpaceBmc;

impl DbBmc for SpaceBmc {
	const TABLE: &'static str = "space";
	const ENTITY_TYPE: EntityType = EntityType::Space;
}

/// Basic CRUD
impl SpaceBmc {
	#[allow(unused)]
	pub async fn create(mm: &ModelManager, space_c: SpaceForCreate) -> Result<Id> {
		let id = insert_space_with_default(mm, space_c, false)
			.await?
			.ok_or("Space insert did not return an ID")?;
		Ok(id)
	}

	pub async fn get(mm: &ModelManager, id: Id) -> Result<Space> {
		support::get::<Self, _>(mm, id).await
	}

	#[allow(unused)]
	pub async fn list(mm: &ModelManager, list_options: Option<ListSpaceOptions>) -> Result<Vec<Space>> {
		support::list::<Self, _>(mm, list_options, None).await
	}

	/// Returns the workspace row for the given directory, if any.
	pub async fn get_by_dir(mm: &ModelManager, dir: impl Into<String>) -> Result<Option<Space>> {
		let dir = normalize_dir(dir.into())?;
		let filter_fields = SpaceDirFilter { dir: Some(dir) }.sqlite_not_none_fields();
		support::first::<Self, Space>(mm, None, Some(filter_fields)).await
	}

	/// Resolves a workspace directory to its `space_id`, creating the row when missing.
	///
	/// The directory is normalized to an absolute path first, so two clients
	/// spelling the same workspace differently resolve to one row.
	pub async fn get_or_create_by_dir(mm: &ModelManager, dir: impl Into<String>, label: Option<String>) -> Result<Id> {
		let dir = normalize_dir(dir.into())?;

		// -- Fast path: the directory is already known
		if let Some(space) = Self::get_by_dir(mm, &dir).await? {
			return Ok(space.id);
		}

		// -- Insert only when still missing, so two clients racing on the same dir cannot both insert
		let space_c = SpaceForCreate {
			dir: dir.clone(),
			label,
		};
		if let Some(id) = insert_space_with_default(mm, space_c, true).await? {
			return Ok(id);
		}

		// -- The row appeared between the check and the insert, so read it back
		let space = Self::get_by_dir(mm, &dir)
			.await?
			.ok_or_else(|| format!("Cannot resolve space for dir: {dir}"))?;
		Ok(space.id)
	}

	/// Archives the current default and returns its replacement after both writes commit.
	pub async fn archive_default_bench(mm: &ModelManager, space_id: Id) -> Result<ArchiveDefault> {
		let new_default_bench_id = mm
			.db()
			.exec_in_blocking_tx(move |tx| {
				let old_id: Id = tx
					.exec_returning_as_optional(
						"SELECT id FROM bench WHERE space_id = ?1 AND position = -1",
						[space_id],
					)?
					.ok_or_else(|| format!("Space {space_id} has no active default bench"))?;

				let archived_name = archived_default_name(old_id);
				let now = EpochUs::now();
				tx.exec(
					"UPDATE bench
					 SET name = ?1, position = NULL, archived = 1,
					     mtime = max(mtime, ?2), ltime = max(ltime, ?2)
					 WHERE id = ?3",
					params![archived_name, now, old_id],
				)?;

				insert_default_bench(tx, space_id, now)
			})
			.await?;

		publish_space_change(space_id, EntityAction::Updated);
		Ok(ArchiveDefault { new_default_bench_id })
	}

	pub(crate) fn subscribe_catalog_changes() -> watch::Receiver<()> {
		CATALOG_CHANGES.subscribe()
	}
}

// endregion: --- Bmc

// region:    --- Support

static CATALOG_CHANGES: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::channel(()).0);

async fn insert_space_with_default(
	mm: &ModelManager,
	space_c: SpaceForCreate,
	ignore_dir_conflict: bool,
) -> Result<Option<Id>> {
	let id = mm
		.db()
		.exec_in_blocking_tx(move |tx| {
			let id = Id::from(Uuid::now_v7());
			let now = EpochUs::now();
			let sql = if ignore_dir_conflict {
				"INSERT INTO space (id, ctime, mtime, dir, label) VALUES (?1, ?2, ?2, ?3, ?4)
				 ON CONFLICT(dir) DO NOTHING RETURNING id"
			} else {
				"INSERT INTO space (id, ctime, mtime, dir, label) VALUES (?1, ?2, ?2, ?3, ?4)
				 RETURNING id"
			};
			let id = tx.exec_returning_as_optional(sql, params![id, now, space_c.dir, space_c.label])?;
			if let Some(id) = id {
				insert_default_bench(tx, id, now)?;
			}
			Ok(id)
		})
		.await?;

	if let Some(id) = id {
		publish_space_change(id, EntityAction::Created);
		CATALOG_CHANGES.send_replace(());
	}
	Ok(id)
}

fn insert_default_bench(tx: &DbTx<'_>, space_id: Id, now: EpochUs) -> Result<Id> {
	let id = Id::from(Uuid::now_v7());
	tx.exec(
		"INSERT INTO bench (id, space_id, ctime, mtime, ltime, name, position)
		 VALUES (?1, ?2, ?3, ?3, ?3, 'default', -1)",
		params![id, space_id, now],
	)?;
	Ok(id)
}

pub(super) fn publish_space_change(space_id: Id, action: EntityAction) {
	get_model_bus().publish(ModelChangeEvent::new(
		EntityType::Space,
		action,
		Some(space_id),
		RelIds {
			space_id: Some(space_id),
			..RelIds::default()
		},
	));
}

/// Encodes the raw UUID bytes in Bitcoin Base58, preserving leading zero bytes.
fn archived_default_name(id: Id) -> String {
	const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
	let uuid = id.as_uuid();
	let mut value = uuid.as_u128();
	let mut digits = Vec::with_capacity(22);
	while value != 0 {
		digits.push(char::from(ALPHABET[(value % 58) as usize]));
		value /= 58;
	}

	let mut name = String::from("default-");
	name.extend(uuid.as_bytes().iter().take_while(|&&byte| byte == 0).map(|_| '1'));
	name.extend(digits.into_iter().rev());
	name
}

/// Normalizes a workspace directory to an absolute path, so two clients spelling
/// the same workspace differently resolve to one row.
fn normalize_dir(dir: String) -> Result<String> {
	let path = Path::new(&dir);
	let abs = if path.is_absolute() {
		path.to_path_buf()
	} else {
		std::env::current_dir()
			.map_err(|err| format!("Cannot resolve current dir: {err}"))?
			.join(path)
	};
	let normalized = std::fs::canonicalize(&abs).unwrap_or(abs);
	Ok(normalized.to_string_lossy().to_string())
}

/// Directory-only projection used to build the lookup filter and the
/// not-exists clause, so the label never participates in the identity lookup.
#[derive(Debug, Clone, Fields)]
struct SpaceDirFilter {
	dir: Option<String>,
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "space_bmc_tests.rs"]
mod tests;

// endregion: --- Tests

use crate::model::support::{self, DbBmc};
use crate::model::{EntityType, Id, ListSpaceOptions, ModelManager, Result, Space, SpaceForCreate};
use modql::field::{Fields, HasSqliteFields};
use std::path::Path;
use std::sync::LazyLock;
use tokio::sync::watch;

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
		let fields = space_c.sqlite_not_none_fields();
		let id = support::create::<Self>(mm, fields).await?;
		CATALOG_CHANGES.send_replace(());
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
		let not_exists_fields = SpaceDirFilter { dir: Some(dir.clone()) }.sqlite_not_none_fields();
		let fields = SpaceForCreate {
			dir: dir.clone(),
			label,
		}
		.sqlite_not_none_fields();
		if let Some(id) = support::create_where_not_exists::<Self>(mm, fields, not_exists_fields, None).await? {
			CATALOG_CHANGES.send_replace(());
			return Ok(id);
		}

		// -- The row appeared between the check and the insert, so read it back
		let space = Self::get_by_dir(mm, &dir)
			.await?
			.ok_or_else(|| format!("Cannot resolve space for dir: {dir}"))?;
		Ok(space.id)
	}

	pub(crate) fn subscribe_catalog_changes() -> watch::Receiver<()> {
		CATALOG_CHANGES.subscribe()
	}
}

// endregion: --- Bmc

// region:    --- Support

static CATALOG_CHANGES: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::channel(()).0);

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
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;
	use crate::model::get_model_manager;

	#[tokio::test]
	async fn test_model_space_bmc_get_or_create_same_dir_same_id() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;

		// -- Exec
		let id_first = SpaceBmc::get_or_create_by_dir(mm, "/tmp/zc-test-space-same-dir", None).await?;
		let id_second = SpaceBmc::get_or_create_by_dir(mm, "/tmp/zc-test-space-same-dir", None).await?;

		// -- Check
		assert_eq!(id_first, id_second);

		Ok(())
	}

	#[tokio::test]
	async fn test_model_space_bmc_get_or_create_diff_dir_diff_id() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;

		// -- Exec
		let id_a = SpaceBmc::get_or_create_by_dir(mm, "/tmp/zc-test-space-dir-a", None).await?;
		let id_b = SpaceBmc::get_or_create_by_dir(mm, "/tmp/zc-test-space-dir-b", None).await?;

		// -- Check
		assert_ne!(id_a, id_b);

		Ok(())
	}

	#[tokio::test]
	async fn test_model_space_bmc_get_or_create_keeps_label() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;

		// -- Exec
		let id = SpaceBmc::get_or_create_by_dir(mm, "/tmp/zc-test-space-label", Some("dev/zcoder".to_string())).await?;

		// -- Check
		let space = SpaceBmc::get(mm, id).await?;
		assert_eq!(space.id, id);
		assert_eq!(space.label.as_deref(), Some("dev/zcoder"));

		Ok(())
	}

	#[tokio::test]
	async fn test_model_space_bmc_list_id_order_with_offset() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let dir = normalize_dir("/tmp/zc-test-space-list-offset".to_string())?;
		let id = SpaceBmc::get_or_create_by_dir(mm, &dir, None).await?;
		let filter = SpaceDirFilter { dir: Some(dir) };
		let mut options = ListSpaceOptions::from_limit(1);
		options.order_bys = Some("id".into());
		let next_options = options.clone().with_offset(1);

		// -- Exec
		let first = support::list::<SpaceBmc, Space>(mm, Some(options), Some(filter.sqlite_not_none_fields())).await?;
		let next =
			support::list::<SpaceBmc, Space>(mm, Some(next_options), Some(filter.sqlite_not_none_fields())).await?;

		// -- Check
		assert_eq!(first.len(), 1);
		assert_eq!(first[0].id, id);
		assert!(next.is_empty());

		Ok(())
	}
}

// endregion: --- Tests

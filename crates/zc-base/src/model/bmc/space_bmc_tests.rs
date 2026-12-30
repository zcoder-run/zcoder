type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use crate::model::{Bench, get_model_manager};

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
	let first_filter = filter.clone().sqlite_not_none_fields();
	let first = support::list::<SpaceBmc, Space>(mm, Some(options), Some(first_filter)).await?;
	let next = support::list::<SpaceBmc, Space>(mm, Some(next_options), Some(filter.sqlite_not_none_fields())).await?;

	// -- Check
	assert_eq!(first.len(), 1);
	assert_eq!(first[0].id, id);
	assert!(next.is_empty());

	Ok(())
}

#[tokio::test]
async fn test_model_space_bmc_create_initial_default() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;

	// -- Exec
	let space_id = SpaceBmc::create(
		&mm,
		SpaceForCreate {
			dir: "/tmp/zc-test-space-initial-default".into(),
			label: None,
		},
	)
	.await?;
	let bench = active_default(&mm, space_id).await?;

	// -- Check
	assert_eq!(bench.space_id, space_id);
	assert_eq!(bench.name, "default");
	assert_eq!(bench.position, Some(-1));
	assert_ne!(bench.archived, Some(true));
	assert_eq!(bench.ctime, bench.mtime);
	assert_eq!(bench.mtime, bench.ltime);
	Ok(())
}

#[tokio::test]
async fn test_model_space_bmc_get_or_create_concurrent_default() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let dir = "/tmp/zc-test-space-concurrent-default";

	// -- Exec
	let (first, second) = tokio::join!(
		SpaceBmc::get_or_create_by_dir(&mm, dir, None),
		SpaceBmc::get_or_create_by_dir(&mm, dir, None),
	);
	let space_id = first?;
	let bench = active_default(&mm, space_id).await?;
	let count = mm
		.db()
		.exec_returning_num("SELECT count(*) FROM bench WHERE space_id = ?1", [space_id])
		.await?;

	// -- Check
	assert_eq!(space_id, second?);
	assert_eq!(bench.space_id, space_id);
	assert_eq!(count, 1);
	Ok(())
}

#[tokio::test]
async fn test_model_space_bmc_archive_default_bench_replacement() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-space-archive", None).await?;
	let old = active_default(&mm, space_id).await?;

	// -- Exec
	let archived = SpaceBmc::archive_default_bench(&mm, space_id).await?;
	let old_after: Bench = mm
		.db()
		.fetch_first(
			"SELECT id, space_id, ctime, mtime, ltime, name, position, archived FROM bench WHERE id = ?1",
			[old.id],
		)
		.await?
		.ok_or("Expected the archived bench to remain")?;
	let replacement = active_default(&mm, space_id).await?;

	// -- Check
	assert_eq!(replacement.id, archived.new_default_bench_id);
	assert_ne!(replacement.id, old.id);
	assert_eq!(replacement.name, "default");
	assert_ne!(replacement.archived, Some(true));
	assert_eq!(old_after.space_id, space_id);
	assert_eq!(old_after.name, archived_default_name(old.id));
	assert_eq!(old_after.archived, Some(true));
	assert_eq!(old_after.position, None);
	assert_eq!(old_after.ctime, old.ctime);
	assert!(old_after.mtime >= old.mtime);
	assert!(old_after.ltime >= old.ltime && old_after.ltime >= old_after.mtime);
	Ok(())
}

#[tokio::test]
async fn test_model_space_bmc_archive_default_bench_rolls_back() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-space-archive-rollback", None).await?;
	let old = active_default(&mm, space_id).await?;
	reject_default_inserts(&mm).await?;

	// -- Exec
	let result = SpaceBmc::archive_default_bench(&mm, space_id).await;
	let current = active_default(&mm, space_id).await?;

	// -- Check
	assert!(result.is_err());
	assert_eq!(current.id, old.id);
	assert_eq!(current.name, old.name);
	assert_eq!(current.position, old.position);
	assert_eq!(current.archived, old.archived);
	assert_eq!(current.mtime, old.mtime);
	assert_eq!(current.ltime, old.ltime);
	Ok(())
}

#[tokio::test]
async fn test_model_space_bmc_create_rolls_back_without_default() -> Result<()> {
	// -- Setup & Fixtures
	let mm = ModelManager::new()?;
	let dir = "/tmp/zc-test-space-create-rollback";
	reject_default_inserts(&mm).await?;

	// -- Exec
	let direct = SpaceBmc::create(
		&mm,
		SpaceForCreate {
			dir: dir.into(),
			label: None,
		},
	)
	.await;
	let resolved = SpaceBmc::get_or_create_by_dir(&mm, dir, None).await;

	// -- Check
	assert!(direct.is_err());
	assert!(resolved.is_err());
	assert!(SpaceBmc::get_by_dir(&mm, dir).await?.is_none());
	Ok(())
}

#[test]
fn test_model_space_bmc_archived_default_name_base58() {
	// -- Setup & Fixtures
	let id = Id::from(Uuid::from_u128(58));

	// -- Exec
	let name = archived_default_name(id);

	// -- Check
	assert_eq!(name, "default-11111111111111121");
}

// region:    --- Test Support

async fn active_default(mm: &ModelManager, space_id: Id) -> Result<Bench> {
	let bench = mm
		.db()
		.fetch_first(
			"SELECT id, space_id, ctime, mtime, ltime, name, position, archived
			 FROM bench WHERE space_id = ?1 AND position = -1",
			[space_id],
		)
		.await?
		.ok_or("Expected an active default bench")?;
	Ok(bench)
}

async fn reject_default_inserts(mm: &ModelManager) -> Result<()> {
	mm.db()
		.exec(
			"CREATE TRIGGER reject_default_insert BEFORE INSERT ON bench WHEN NEW.position = -1
			 BEGIN SELECT RAISE(ABORT, 'default insert rejected'); END",
			[],
		)
		.await?;
	Ok(())
}

// endregion: --- Test Support

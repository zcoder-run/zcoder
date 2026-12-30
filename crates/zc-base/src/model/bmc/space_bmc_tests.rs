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
	let first_filter = filter.clone().sqlite_not_none_fields();
	let first = support::list::<SpaceBmc, Space>(mm, Some(options), Some(first_filter)).await?;
	let next = support::list::<SpaceBmc, Space>(mm, Some(next_options), Some(filter.sqlite_not_none_fields())).await?;

	// -- Check
	assert_eq!(first.len(), 1);
	assert_eq!(first[0].id, id);
	assert!(next.is_empty());

	Ok(())
}

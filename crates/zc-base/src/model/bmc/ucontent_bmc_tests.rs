type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;
use crate::model::support;
use crate::model::{EntityAction, RelIds, Ucontent, get_model_bus, get_model_manager};
use tokio::sync::broadcast::error::TryRecvError;
use zc_common::hash::b3_hash_string;

#[tokio::test]
async fn test_model_ucontent_bmc_get_or_create_for_text_reuses_id() -> Result<()> {
	// -- Setup & Fixtures
	let mm = get_model_manager()?;
	let content = "ucontent reuse fixture";

	// -- Exec
	let id = UcontentBmc::get_or_create_for_text(mm, content, false).await?;
	let reused_id = UcontentBmc::get_or_create_for_text(mm, content, false).await?;

	// -- Check
	assert_eq!(id, reused_id);
	let count = mm
		.db()
		.exec_returning_num("SELECT COUNT(*) FROM ucontent WHERE content = ? AND is_json = 0", [content])
		.await?;
	assert_eq!(count, 1);

	Ok(())
}

#[tokio::test]
async fn test_model_ucontent_bmc_get_or_create_for_text_distinguishes_json_flag() -> Result<()> {
	// -- Setup & Fixtures
	let mm = get_model_manager()?;
	let content = r#"{"fixture":"ucontent flag"}"#;

	// -- Exec
	let text_id = UcontentBmc::get_or_create_for_text(mm, content, false).await?;
	let json_id = UcontentBmc::get_or_create_for_text(mm, content, true).await?;

	// -- Check
	assert_ne!(text_id, json_id);
	let text: Ucontent = support::get::<UcontentBmc, _>(mm, text_id).await?;
	let json: Ucontent = support::get::<UcontentBmc, _>(mm, json_id).await?;
	assert!(!text.is_json);
	assert!(json.is_json);
	assert_ne!(text.hash, json.hash);

	Ok(())
}

#[tokio::test]
async fn test_model_ucontent_bmc_get_or_create_for_text_stores_utf8_digest_blob() -> Result<()> {
	// -- Setup & Fixtures
	let mm = get_model_manager()?;
	let content = "café";
	let expected = b3_hash_string("is_json=falselength=5café")?;

	// -- Exec
	let id = UcontentBmc::get_or_create_for_text(mm, content, false).await?;

	// -- Check
	let row: Ucontent = support::get::<UcontentBmc, _>(mm, id).await?;
	let storage_type: String = mm.db().exec_returning_as("SELECT typeof(hash) FROM ucontent WHERE id = ?", [id]).await?;
	assert_eq!(storage_type, "blob");
	assert_eq!(row.hash.len(), 32);
	assert_eq!(row.hash.as_slice(), expected.as_bytes().as_slice());
	assert_eq!(row.content.as_deref(), Some(content));

	Ok(())
}

#[tokio::test]
async fn test_model_ucontent_bmc_get_or_create_for_text_preserves_empty_text() -> Result<()> {
	// -- Setup & Fixtures
	let mm = get_model_manager()?;

	// -- Exec
	let id = UcontentBmc::get_or_create_for_text(mm, "", false).await?;

	// -- Check
	let row: Ucontent = support::get::<UcontentBmc, _>(mm, id).await?;
	assert_eq!(row.content.as_deref(), Some(""));

	Ok(())
}

#[tokio::test]
async fn test_model_ucontent_bmc_get_or_create_for_text_hit_does_not_write_or_publish() -> Result<()> {
	// -- Setup & Fixtures
	let mm = get_model_manager()?;
	let content = "ucontent event fixture";
	let mut events = get_model_bus().subscribe();
	let id = UcontentBmc::get_or_create_for_text(mm, content, false).await?;
	mm.db().exec("UPDATE ucontent SET mtime = 0 WHERE id = ?", [id]).await?;
	let before: Ucontent = support::get::<UcontentBmc, _>(mm, id).await?;

	// -- Exec
	let reused_id = UcontentBmc::get_or_create_for_text(mm, content, false).await?;

	// -- Check
	assert_eq!(reused_id, id);
	let after: Ucontent = support::get::<UcontentBmc, _>(mm, id).await?;
	assert_eq!(after.mtime, before.mtime);

	let mut matching_events = Vec::new();
	loop {
		match events.try_recv() {
			Ok(event) if event.entity == EntityType::Ucontent && event.id == Some(id) => {
				matching_events.push(event);
			}
			Ok(_) => {}
			Err(TryRecvError::Empty) => break,
			Err(err) => return Err(err.into()),
		}
	}
	assert_eq!(matching_events.len(), 1);
	let event = matching_events.first().ok_or("Should have a creation event")?;
	assert_eq!(event.action, EntityAction::Created);
	assert_eq!(event.rel_ids, RelIds::default());

	Ok(())
}

#[tokio::test]
async fn test_model_ucontent_bmc_get_or_create_for_text_in_tx_rolls_back_without_event() -> Result<()> {
	// -- Setup & Fixtures
	let mm = get_model_manager()?;
	let content = "ucontent rollback fixture";
	let rollback_reason = "Force rollback after payload insertion";
	let mut events = get_model_bus().subscribe();
	let mut inserted_id = None;

	// -- Exec
	let result: crate::model::Result<()> = mm
		.db()
		.exec_in_tx(|tx| {
			let (id, inserted) = UcontentBmc::get_or_create_for_text_in_tx(tx, content, false)?;
			assert!(inserted);
			let stored: String = tx.exec_returning_as("SELECT content FROM ucontent WHERE id = ?", [id])?;
			assert_eq!(stored, content);
			inserted_id = Some(id);
			Err(rollback_reason.into())
		})
		.await;

	// -- Check
	assert!(matches!(result, Err(crate::model::Error::Custom(reason)) if reason == rollback_reason));
	let id = inserted_id.ok_or("Should have inserted a payload inside the transaction")?;
	let count = mm.db().exec_returning_num("SELECT COUNT(*) FROM ucontent WHERE id = ?", [id]).await?;
	assert_eq!(count, 0);

	loop {
		match events.try_recv() {
			Ok(event) => assert!(!(event.entity == EntityType::Ucontent && event.id == Some(id))),
			Err(TryRecvError::Empty) => break,
			Err(err) => return Err(err.into()),
		}
	}

	Ok(())
}

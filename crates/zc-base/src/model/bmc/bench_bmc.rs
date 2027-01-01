use super::space_bmc::publish_space_change;
use crate::model::db::DbTx;
use crate::model::{Bench, EntityAction, EpochUs, Id, ModelManager, Result};
use rusqlite::params;
use uuid::Uuid;

pub struct BenchBmc;

/// Workspace-scoped writes.
impl BenchBmc {
	/// Creates the next numbered bench without reusing numbers from archived benches.
	pub async fn create_numbered(mm: &ModelManager, space_id: Id) -> Result<Bench> {
		let bench = mm
			.db()
			.exec_in_blocking_tx(move |tx| {
				let latest: i64 = tx
					.exec_returning_as_optional(
						"SELECT max(CAST(substr(name, 7) AS INTEGER))
						 FROM bench
						 WHERE space_id = ?1 AND name GLOB 'bench [1-9]*'
						 AND substr(name, 7) NOT GLOB '*[^0-9]*'
						 HAVING count(*) > 0",
						[space_id],
					)?
					.unwrap_or_default();
				let number = latest.checked_add(1).ok_or("Bench numbering limit reached")?;
				let id = Id::from(Uuid::now_v7());
				let now = EpochUs::now();
				let name = format!("bench {number}");
				tx.exec(
					"INSERT INTO bench (id, space_id, ctime, mtime, ltime, name, position)
					 VALUES (?1, ?2, ?3, ?3, ?3, ?4, ?5)",
					params![id, space_id, now, name, number],
				)?;
				Ok(Bench {
					id,
					space_id,
					ctime: now,
					mtime: now,
					ltime: now,
					name,
					position: Some(number),
					archived: None,
				})
			})
			.await?;

		publish_space_change(space_id, EntityAction::Updated);
		Ok(bench)
	}
}

/// Workspace-scoped reads.
impl BenchBmc {
	/// Returns the active default or an error if the workspace has no default.
	pub async fn get_default(mm: &ModelManager, space_id: Id) -> Result<Bench> {
		mm.db()
			.exec_in_blocking_tx(move |tx| {
				tx.fetch_first(
					"SELECT id, space_id, ctime, mtime, ltime, name, position, archived
					 FROM bench WHERE space_id = ?1 AND position = -1 LIMIT 1",
					[space_id],
				)?
				.ok_or_else(|| format!("Space {space_id} has no active default bench").into())
			})
			.await
	}

	/// Lists active benches, with the default before manually positioned benches.
	pub async fn list_active(mm: &ModelManager, space_id: Id) -> Result<Vec<Bench>> {
		mm.db()
			.exec_in_blocking_tx(move |tx| {
				tx.fetch_all(
					"SELECT id, space_id, ctime, mtime, ltime, name, position, archived
					 FROM bench WHERE space_id = ?1 AND coalesce(archived, 0) = 0
					 ORDER BY (position IS -1) DESC, (position IS NULL), position, id",
					[space_id],
				)
			})
			.await
	}
}

// region:    --- Support

pub(super) fn touch_bench(tx: &DbTx<'_>, space_id: Id, bench_id: Id, now: i64) -> Result<()> {
	tx.exec(
		"UPDATE bench SET ltime = max(ltime, ?3) WHERE space_id = ?1 AND id = ?2",
		(space_id, bench_id, now),
	)?;
	Ok(())
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;
	use crate::model::SpaceBmc;
	use rusqlite::params;
	use tokio::try_join;
	use uuid::Uuid;

	#[tokio::test]
	async fn test_model_bench_bmc_create_numbered() -> Result<()> {
		// -- Setup & Fixtures
		let mm = ModelManager::new()?;
		let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-bench-numbered", None).await?;
		let other_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-bench-numbered-other", None).await?;

		// -- Exec
		let (a, b) = try_join!(
			BenchBmc::create_numbered(&mm, space_id),
			BenchBmc::create_numbered(&mm, space_id)
		)?;
		let other = BenchBmc::create_numbered(&mm, other_id).await?;
		let active = BenchBmc::list_active(&mm, space_id).await?;

		// -- Check
		assert_ne!(a.id, b.id);
		assert_eq!(other.name, "bench 1");
		assert_eq!(
			active.iter().map(|bench| bench.name.as_str()).collect::<Vec<_>>(),
			["default", "bench 1", "bench 2"]
		);
		assert!(active.iter().all(|bench| bench.space_id == space_id));
		Ok(())
	}

	#[tokio::test]
	async fn test_model_bench_bmc_get_default_after_archive() -> Result<()> {
		// -- Setup & Fixtures
		let mm = ModelManager::new()?;
		let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-bench-default", None).await?;
		let old_default = BenchBmc::get_default(&mm, space_id).await?;

		// -- Exec
		let archive = SpaceBmc::archive_default_bench(&mm, space_id).await?;
		let current = BenchBmc::get_default(&mm, space_id).await?;
		let active = BenchBmc::list_active(&mm, space_id).await?;

		// -- Check
		assert_eq!(current.id, archive.new_default_bench_id);
		assert_ne!(current.id, old_default.id);
		assert_eq!(current.space_id, space_id);
		assert_eq!(current.position, Some(-1));
		assert_eq!(active.iter().map(|bench| bench.id).collect::<Vec<_>>(), [current.id]);
		assert!(BenchBmc::get_default(&mm, Id::default()).await.is_err());
		Ok(())
	}

	#[tokio::test]
	async fn test_model_bench_bmc_list_active_scope_and_order() -> Result<()> {
		// -- Setup & Fixtures
		let mm = ModelManager::new()?;
		let space_id = SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-bench-list", None).await?;
		SpaceBmc::get_or_create_by_dir(&mm, "/tmp/zc-test-bench-list-other", None).await?;
		let default = BenchBmc::get_default(&mm, space_id).await?;
		for (seq, position, archived) in [
			(6, None, None),
			(5, None, Some(false)),
			(4, Some(3), None),
			(3, Some(-2), Some(false)),
			(2, Some(-2), None),
			(1, Some(0), Some(true)),
		] {
			mm.db()
				.exec(
					"INSERT INTO bench (id, space_id, ctime, mtime, ltime, name, position, archived)
					 VALUES (?1, ?2, 0, 0, 0, 'fixture', ?3, ?4)",
					params![Id::from(Uuid::from_u128(seq)), space_id, position, archived],
				)
				.await?;
		}

		// -- Exec
		let active = BenchBmc::list_active(&mm, space_id).await?;

		// -- Check
		let expected = [
			default.id,
			Id::from(Uuid::from_u128(2)),
			Id::from(Uuid::from_u128(3)),
			Id::from(Uuid::from_u128(4)),
			Id::from(Uuid::from_u128(5)),
			Id::from(Uuid::from_u128(6)),
		];
		assert_eq!(active.iter().map(|bench| bench.id).collect::<Vec<_>>(), expected);
		assert!(active.iter().all(|bench| bench.space_id == space_id));
		Ok(())
	}
}

// endregion: --- Tests

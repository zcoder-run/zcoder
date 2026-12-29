use super::UcontentBmc;
use crate::model::db::DbTx;
use crate::model::support::prep_fields::prep_fields_for_create;
use crate::model::support::{DEFAULT_LIST_LIMIT, DbBmc};
use crate::model::{
	Air, AirForCreate, AirForUpdate, EntityAction, EntityType, Id, ModelChangeEvent, ModelManager, RelIds, Result,
	get_model_bus,
};
use modql::field::{HasSqliteFields, SqliteField};
use modql::filter::ListOptions;
use rusqlite::{ToSql, params_from_iter};
use zc_common::time::now_micro;

// region:    --- Bmc

pub struct AirBmc;

impl DbBmc for AirBmc {
	const TABLE: &'static str = "aixc";
	const ENTITY_TYPE: EntityType = EntityType::Aixc;
}

/// Basic CRUD
impl AirBmc {
	pub async fn create(mm: &ModelManager, air_c: AirForCreate) -> Result<Id> {
		let run_id = air_c.run_id;
		Self::create_next(mm, run_id, air_c).await
	}

	/// Atomically increments the Run's `air_idx_seq`, then creates a new Aixc record
	/// with that sequence number as `idx`.
	pub async fn create_next(mm: &ModelManager, run_id: Id, mut air_c: AirForCreate) -> Result<Id> {
		if run_id != air_c.run_id {
			return Err("AIXC run ID does not match the run used to allocate its sequence".into());
		}

		let db = mm.db();
		let rel_ids = RelIds {
			run_id: Some(run_id),
			space_id: air_c.space_id,
		};

		let (id, created_payloads) = db
			.exec_in_tx(|tx_db| {
				// Atomically increment air_idx_seq on the Run record
				let sql =
					"UPDATE run SET aixc_idx_seq = aixc_idx_seq + 1, mtime = ?2 WHERE id = ?1 RETURNING aixc_idx_seq";
				let now = zc_common::time::now_micro();
				let new_idx: i64 = tx_db.exec_returning_as(sql, (run_id, now))?;

				let mut created_payloads = Vec::new();
				let payload_fields = resolve_payload_fields(
					tx_db,
					[
						("prompt_uc_id", air_c.prompt_json.take(), true),
						("answer_uc_id", air_c.answer_json.take(), true),
						("usage_uc_id", air_c.usage_json.take(), true),
						("error_uc_id", air_c.error.take(), false),
					],
					&mut created_payloads,
				)?;

				// Build fields for the Aixc record (includes run_id from air_c)
				let mut fields = air_c.sqlite_not_none_fields();
				for field in payload_fields {
					fields.push(field);
				}
				fields.push(SqliteField::new("idx", new_idx));
				prep_fields_for_create::<Self>(&mut fields);

				let sql = format!(
					"INSERT INTO {} ({}) VALUES ({}) RETURNING id",
					Self::TABLE,
					fields.sql_columns(),
					fields.sql_placeholders()
				);

				let values = fields.values_as_dyn_to_sql_vec();
				let id: Id = tx_db.exec_returning_as(&sql, &*values)?;

				Ok((id, created_payloads))
			})
			.await?;

		// Publish Model Event
		publish_air_write(created_payloads, EntityAction::Created, id, rel_ids);

		Ok(id)
	}

	#[allow(unused)]
	pub async fn update(mm: &ModelManager, id: Id, mut air_u: AirForUpdate) -> Result<usize> {
		let change = mm
			.db()
			.exec_in_tx(|tx| {
				let payloads = [
					("prompt_uc_id", air_u.prompt_json.take(), true),
					("answer_uc_id", air_u.answer_json.take(), true),
					("usage_uc_id", air_u.usage_json.take(), true),
					("error_uc_id", air_u.error.take(), false),
				];
				let mut fields = air_u.sqlite_not_none_fields();
				if fields.values_as_dyn_to_sql_vec().is_empty() && payloads.iter().all(|(_, text, _)| text.is_none()) {
					return Ok(None);
				}

				let Some(run_id) = tx.exec_returning_as_optional("SELECT run_id FROM aixc WHERE id = ?1", [id])? else {
					return Ok(None);
				};

				let mut created_payloads = Vec::new();
				for field in resolve_payload_fields(tx, payloads, &mut created_payloads)? {
					fields.push(field);
				}
				fields.push(SqliteField::new("mtime", now_micro()));

				let sql = format!(
					"UPDATE {} SET ({}) = ({}) WHERE id = ? RETURNING space_id",
					Self::TABLE,
					fields.sql_columns(),
					fields.sql_placeholders()
				);
				let values = fields.values_as_dyn_to_sql_vec().into_iter().chain([&id as &dyn ToSql]);
				let space_id = tx.exec_returning_as(&sql, params_from_iter(values))?;
				let rel_ids = RelIds { run_id: Some(run_id), space_id };
				Ok(Some((created_payloads, rel_ids)))
			})
			.await?;

		let Some((created_payloads, rel_ids)) = change else {
			return Ok(0);
		};
		publish_air_write(created_payloads, EntityAction::Updated, id, rel_ids);
		Ok(1)
	}

	#[allow(unused)]
	pub async fn get(mm: &ModelManager, id: Id) -> Result<Air> {
		let sql = format!("SELECT * FROM ({AIR_PROJECTION}) AS aixc WHERE id = ?1 LIMIT 1");
		let air = mm
			.db()
			.fetch_first(&sql, [id])
			.await?
			.ok_or_else(|| format!("Cannot get entity '{}'", Self::TABLE))?;
		Ok(air)
	}

	#[allow(unused)]
	pub async fn list(mm: &ModelManager, list_options: Option<ListOptions>) -> Result<Vec<Air>> {
		let list_options = list_options.unwrap_or_default();
		let limit = list_options.limit.unwrap_or(DEFAULT_LIST_LIMIT);
		let order_by = list_options
			.order_bys
			.map(|order_bys| order_bys.join_for_sql())
			.unwrap_or_else(|| "id".to_string());
		let sql = format!("SELECT * FROM ({AIR_PROJECTION}) AS aixc ORDER BY {order_by} LIMIT ?1");
		mm.db().fetch_all(&sql, [limit]).await
	}

	pub async fn list_for_run(mm: &ModelManager, run_id: Id) -> Result<Vec<Air>> {
		let sql = format!("SELECT * FROM ({AIR_PROJECTION}) AS aixc WHERE run_id = ?1 ORDER BY id LIMIT ?2");
		mm.db().fetch_all(&sql, (run_id, DEFAULT_LIST_LIMIT)).await
	}
}

// endregion: --- Bmc

// region:    --- Support

const AIR_PROJECTION: &str = "
	SELECT x.id, x.run_id, x.space_id, x.idx, x.label, x.ctime, x.mtime,
	       x.start, x.ai_start, x.ai_end, x.end, x.model_ov, x.model_upstream,
	       p.content AS prompt_json, a.content AS answer_json, u.content AS usage_json,
	       x.token_in, x.token_out, x.token_reason, x.token_cache_hit, x.token_cache_write,
	       x.cost, e.content AS error, x.end_state
	FROM aixc AS x
	LEFT JOIN ucontent AS p ON p.id = x.prompt_uc_id
	LEFT JOIN ucontent AS a ON a.id = x.answer_uc_id
	LEFT JOIN ucontent AS u ON u.id = x.usage_uc_id
	LEFT JOIN ucontent AS e ON e.id = x.error_uc_id";

fn resolve_payload_fields(
	tx: &DbTx<'_>,
	payloads: [(&'static str, Option<String>, bool); 4],
	created_payloads: &mut Vec<Id>,
) -> Result<Vec<SqliteField>> {
	let mut fields = Vec::new();
	for (column, text, is_json) in payloads {
		if let Some(text) = text {
			let (id, inserted) = UcontentBmc::get_or_create_for_text_in_tx(tx, &text, is_json)?;
			if inserted {
				created_payloads.push(id);
			}
			fields.push(SqliteField::new(column, id));
		}
	}
	Ok(fields)
}

fn publish_air_write(created_payloads: Vec<Id>, action: EntityAction, id: Id, rel_ids: RelIds) {
	let bus = get_model_bus();
	for payload_id in created_payloads {
		bus.publish(ModelChangeEvent::new(
			EntityType::Ucontent,
			EntityAction::Created,
			Some(payload_id),
			RelIds::default(),
		));
	}
	bus.publish(ModelChangeEvent::new(AirBmc::ENTITY_TYPE, action, Some(id), rel_ids));
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>; // For tests.

	use super::*;
	use crate::model::{RunBmc, get_model_manager};
	use zc_core::model::{AirEndState, RunForCreate};

	// region:    --- Support

	fn air_for_create(run_id: Id) -> AirForCreate {
		AirForCreate {
			run_id,
			space_id: None,
			label: None,
			model_ov: None,
			model_upstream: None,
			prompt_json: None,
			answer_json: None,
			usage_json: None,
			token_in: None,
			token_out: None,
			token_reason: None,
			token_cache_hit: None,
			token_cache_write: None,
			cost: None,
			error: None,
			end_state: None,
			start: None,
			ai_start: None,
			ai_end: None,
			end: None,
		}
	}

	// endregion: --- Support

	#[tokio::test]
	async fn test_model_air_bmc_create_next() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let run_c = RunForCreate {
			space_id: None,
			prompt: Some("test prompt".to_string()),
			answer: Some("test answer".to_string()),
		};
		let run_id = RunBmc::create(mm, run_c).await?;

		let mut air_c = air_for_create(run_id);
		air_c.label = Some("first call".to_string());
		air_c.model_ov = Some("gpt-4".to_string());

		// -- Exec
		let air_id = AirBmc::create_next(mm, run_id, air_c).await?;

		// -- Check
		let aixc = AirBmc::get(mm, air_id).await?;
		assert_eq!(aixc.run_id, run_id);
		assert_eq!(aixc.idx, 1);
		assert_eq!(aixc.label.as_deref(), Some("first call"));
		assert_eq!(aixc.model_ov.as_deref(), Some("gpt-4"));

		let run = RunBmc::get(mm, run_id).await?;
		assert_eq!(run.aixc_idx_seq, 1);

		Ok(())
	}

	#[tokio::test]
	async fn test_model_air_bmc_create_multiple_nexts() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let run_c = RunForCreate {
			space_id: None,
			prompt: Some("multi".to_string()),
			answer: None,
		};
		let run_id = RunBmc::create(mm, run_c).await?;

		// -- Exec & Check
		let id1 = AirBmc::create_next(mm, run_id, {
			let mut c = air_for_create(run_id);
			c.label = Some("first".to_string());
			c
		})
		.await?;
		let id2 = AirBmc::create_next(mm, run_id, {
			let mut c = air_for_create(run_id);
			c.label = Some("second".to_string());
			c
		})
		.await?;
		let id3 = AirBmc::create_next(mm, run_id, {
			let mut c = air_for_create(run_id);
			c.label = Some("third".to_string());
			c
		})
		.await?;

		let a1 = AirBmc::get(mm, id1).await?;
		let a2 = AirBmc::get(mm, id2).await?;
		let a3 = AirBmc::get(mm, id3).await?;

		assert_eq!(a1.idx, 1);
		assert_eq!(a2.idx, 2);
		assert_eq!(a3.idx, 3);

		let run = RunBmc::get(mm, run_id).await?;
		assert_eq!(run.aixc_idx_seq, 3);

		Ok(())
	}

	#[tokio::test]
	async fn test_model_air_bmc_update() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let run_c = RunForCreate {
			space_id: None,
			prompt: Some("update test".to_string()),
			answer: None,
		};
		let run_id = RunBmc::create(mm, run_c).await?;

		let air_id = AirBmc::create_next(mm, run_id, air_for_create(run_id)).await?;

		let update = AirForUpdate {
			label: Some("updated label".to_string()),
			model_ov: Some("claude-3".to_string()),
			..Default::default()
		};

		// -- Exec
		let count = AirBmc::update(mm, air_id, update).await?;

		// -- Check
		assert_eq!(count, 1);
		let aixc = AirBmc::get(mm, air_id).await?;
		assert_eq!(aixc.label.as_deref(), Some("updated label"));
		assert_eq!(aixc.model_ov.as_deref(), Some("claude-3"));

		Ok(())
	}

	#[tokio::test]
	async fn test_model_air_bmc_list() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let run_c = RunForCreate {
			space_id: None,
			prompt: Some("list test".to_string()),
			answer: None,
		};
		let run_id = RunBmc::create(mm, run_c).await?;
		AirBmc::create_next(mm, run_id, air_for_create(run_id)).await?;
		AirBmc::create_next(mm, run_id, air_for_create(run_id)).await?;

		// -- Exec
		let list = AirBmc::list(mm, None).await?;

		// -- Check
		assert!(list.len() >= 2);

		Ok(())
	}

	#[tokio::test]
	async fn test_model_air_bmc_list_for_run() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let run1_id = RunBmc::create(
			mm,
			RunForCreate {
				space_id: None,
				prompt: Some("run 1".to_string()),
				answer: None,
			},
		)
		.await?;
		let run2_id = RunBmc::create(
			mm,
			RunForCreate {
				space_id: None,
				prompt: Some("run 2".to_string()),
				answer: None,
			},
		)
		.await?;

		AirBmc::create_next(mm, run1_id, air_for_create(run1_id)).await?;
		AirBmc::create_next(mm, run1_id, air_for_create(run1_id)).await?;
		AirBmc::create_next(mm, run2_id, air_for_create(run2_id)).await?;

		// -- Exec
		let list1 = AirBmc::list_for_run(mm, run1_id).await?;
		let list2 = AirBmc::list_for_run(mm, run2_id).await?;

		// -- Check
		assert_eq!(list1.len(), 2);
		assert!(list1.iter().all(|a| a.run_id == run1_id));
		assert_eq!(list2.len(), 1);
		assert!(list2.iter().all(|a| a.run_id == run2_id));

		Ok(())
	}

	#[tokio::test]
	async fn test_model_air_bmc_model_event_on_create_and_update() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let mut bus_rx = get_model_bus().subscribe();

		let run_c = RunForCreate {
			space_id: None,
			prompt: Some("event test prompt".to_string()),
			answer: None,
		};
		let run_id = RunBmc::create(mm, run_c).await?;

		// -- Exec: Create Air
		let mut air_c = air_for_create(run_id);
		let test_space_id = Id::default();
		air_c.space_id = Some(test_space_id);
		let air_id = AirBmc::create_next(mm, run_id, air_c).await?;

		// -- Check: Create Event
		let event = loop {
			let evt = bus_rx.recv().await?;
			if evt.entity == EntityType::Aixc && evt.id == Some(air_id) {
				break evt;
			}
		};
		assert_eq!(event.entity, EntityType::Aixc);
		assert_eq!(event.action, EntityAction::Created);
		assert_eq!(event.id, Some(air_id));
		assert_eq!(event.rel_ids.run_id, Some(run_id));
		assert_eq!(event.rel_ids.space_id, Some(test_space_id));

		// -- Exec: Update Air
		let update = AirForUpdate {
			end_state: Some(AirEndState::Success.to_string()),
			..Default::default()
		};
		let _ = AirBmc::update(mm, air_id, update).await?;

		// -- Check: Update Event
		let event = loop {
			let evt = bus_rx.recv().await?;
			if evt.entity == EntityType::Aixc && evt.id == Some(air_id) && evt.action == EntityAction::Updated {
				break evt;
			}
		};
		assert_eq!(event.entity, EntityType::Aixc);
		assert_eq!(event.action, EntityAction::Updated);
		assert_eq!(event.id, Some(air_id));
		assert_eq!(event.rel_ids.run_id, Some(run_id));
		assert_eq!(event.rel_ids.space_id, Some(test_space_id));

		Ok(())
	}
}

#[cfg(test)]
#[path = "air_bmc_payload_tests.rs"]
mod payload_tests;

// endregion: --- Tests

use super::UcontentBmc;
use crate::model::db::DbTx;
use crate::model::support::{DEFAULT_LIST_LIMIT, DbBmc};
use crate::model::{
	AirBmc, EntityAction, EntityType, Id, ModelChangeEvent, ModelManager, RelIds, Result, Run, RunForCreate,
	RunForUpdate, get_model_bus,
};
use modql::filter::ListOptions;
use rusqlite::params;
use uuid::Uuid;
use zc_common::time::now_micro;

// region:    --- Bmc

pub struct RunBmc;

impl DbBmc for RunBmc {
	const TABLE: &'static str = "run";
	const ENTITY_TYPE: EntityType = EntityType::Run;
}

/// Basic CRUD
impl RunBmc {
	pub async fn create(mm: &ModelManager, run_c: RunForCreate) -> Result<Id> {
		let id = Id::from(&Uuid::now_v7());
		let space_id = run_c.space_id;
		let created_payloads = mm
			.db()
			.exec_in_tx(|tx| {
				let mut created_payloads = Vec::new();
				let prompt_uc_id = resolve_payload(tx, run_c.prompt.as_deref(), &mut created_payloads)?;
				let answer_uc_id = resolve_payload(tx, run_c.answer.as_deref(), &mut created_payloads)?;

				tx.exec(
					"INSERT INTO run (id, space_id, prompt_uc_id, answer_uc_id, ctime, mtime)
					 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
					params![id, space_id, prompt_uc_id, answer_uc_id, now_micro()],
				)?;

				Ok(created_payloads)
			})
			.await?;

		publish_run_write(created_payloads, EntityAction::Created, id, space_id);
		Ok(id)
	}

	#[allow(unused)]
	pub async fn update(mm: &ModelManager, id: Id, run_u: RunForUpdate) -> Result<usize> {
		let RunForUpdate {
			space_id,
			prompt,
			answer,
			error,
			end,
			end_state,
			total_cost,
		} = run_u;
		if space_id.is_none()
			&& prompt.is_none()
			&& answer.is_none()
			&& error.is_none()
			&& end.is_none()
			&& end_state.is_none()
			&& total_cost.is_none()
		{
			return Ok(0);
		}

		let change = mm
			.db()
			.exec_in_tx(|tx| {
				let exists: Option<i64> = tx.exec_returning_as_optional("SELECT 1 FROM run WHERE id = ?1", [id])?;
				if exists.is_none() {
					return Ok(None);
				}

				let mut created_payloads = Vec::new();
				let prompt_uc_id = resolve_payload(tx, prompt.as_deref(), &mut created_payloads)?;
				let answer_uc_id = resolve_payload(tx, answer.as_deref(), &mut created_payloads)?;
				let error_uc_id = resolve_payload(tx, error.as_deref(), &mut created_payloads)?;

				let space_id: Option<Id> = tx.exec_returning_as(
					"UPDATE run SET
						space_id = COALESCE(?2, space_id),
						prompt_uc_id = COALESCE(?3, prompt_uc_id),
						answer_uc_id = COALESCE(?4, answer_uc_id),
						error_uc_id = COALESCE(?5, error_uc_id),
						end = COALESCE(?6, end),
						end_state = COALESCE(?7, end_state),
						total_cost = COALESCE(?8, total_cost),
						mtime = ?9
					 WHERE id = ?1 RETURNING space_id",
					params![id, space_id, prompt_uc_id, answer_uc_id, error_uc_id, end, end_state, total_cost, now_micro()],
				)?;

				Ok(Some((created_payloads, space_id)))
			})
			.await?;

		let Some((created_payloads, space_id)) = change else {
			return Ok(0);
		};
		publish_run_write(created_payloads, EntityAction::Updated, id, space_id);
		Ok(1)
	}

	#[allow(unused)]
	pub async fn get(mm: &ModelManager, id: Id) -> Result<Run> {
		let sql = format!("SELECT * FROM ({RUN_PROJECTION}) AS run WHERE id = ?1 LIMIT 1");
		let run = mm
			.db()
			.fetch_first(&sql, [id])
			.await?
			.ok_or_else(|| format!("Cannot get entity '{}'", Self::TABLE))?;
		Ok(run)
	}

	pub async fn list(mm: &ModelManager, list_options: Option<ListOptions>) -> Result<Vec<Run>> {
		let list_options = list_options.unwrap_or_default();
		let limit = list_options.limit.unwrap_or(DEFAULT_LIST_LIMIT);
		let order_by = list_options
			.order_bys
			.map(|order_bys| order_bys.join_for_sql())
			.unwrap_or_else(|| "id".to_string());
		let sql = format!("SELECT * FROM ({RUN_PROJECTION}) AS run ORDER BY {order_by} LIMIT ?1");
		mm.db().fetch_all(&sql, [limit]).await
	}

	pub async fn recompute_total_cost(mm: &ModelManager, run_id: Id) -> Result<f64> {
		let airs = AirBmc::list_for_run(mm, run_id).await?;
		let total_cost: f64 = airs.iter().filter_map(|a| a.cost).sum();
		let run_u = RunForUpdate {
			total_cost: Some(total_cost),
			..Default::default()
		};
		Self::update(mm, run_id, run_u).await?;
		Ok(total_cost)
	}
}

// endregion: --- Bmc

// region:    --- Support

const RUN_PROJECTION: &str = "
	SELECT r.id, r.space_id, r.ctime, r.mtime,
	       p.content AS prompt, a.content AS answer, e.content AS error,
	       r.end, r.end_state, r.total_cost, r.aixc_idx_seq
	FROM run AS r
	LEFT JOIN ucontent AS p ON p.id = r.prompt_uc_id
	LEFT JOIN ucontent AS a ON a.id = r.answer_uc_id
	LEFT JOIN ucontent AS e ON e.id = r.error_uc_id";

fn resolve_payload(tx: &DbTx<'_>, text: Option<&str>, created_payloads: &mut Vec<Id>) -> Result<Option<Id>> {
	let Some(text) = text else {
		return Ok(None);
	};
	let (id, inserted) = UcontentBmc::get_or_create_for_text_in_tx(tx, text, false)?;
	if inserted {
		created_payloads.push(id);
	}
	Ok(Some(id))
}

fn publish_run_write(created_payloads: Vec<Id>, action: EntityAction, id: Id, space_id: Option<Id>) {
	let bus = get_model_bus();
	for payload_id in created_payloads {
		bus.publish(ModelChangeEvent::new(
			EntityType::Ucontent,
			EntityAction::Created,
			Some(payload_id),
			RelIds::default(),
		));
	}
	bus.publish(ModelChangeEvent::new(
		RunBmc::ENTITY_TYPE,
		action,
		Some(id),
		RelIds { run_id: None, space_id },
	));
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::*;
	use crate::model::get_model_manager;
	use zc_core::model::{EpochUs, RunEndState};
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>; // For tests.

	#[tokio::test]
	async fn test_model_run_bmc_create() -> Result<()> {
		// -- Fixture
		let mm = get_model_manager()?;
		let run_c = RunForCreate {
			space_id: None,
			prompt: Some("Why is shy red?".to_string()),
			answer: Some("Because not happy.".to_string()),
		};

		// -- Exec
		let id = RunBmc::create(mm, run_c).await?;

		// -- Check
		let run = RunBmc::get(mm, id).await?;
		assert_eq!(run.prompt.as_deref(), Some("Why is shy red?"));

		Ok(())
	}

	#[tokio::test]
	async fn test_model_run_bmc_update_end_state() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let run_c = RunForCreate {
			space_id: None,
			prompt: Some("compute task".to_string()),
			answer: None,
		};
		let id = RunBmc::create(mm, run_c).await?;

		// -- Exec
		let end_time = EpochUs::now();
		let run_u = RunForUpdate {
			answer: Some("task finished".to_string()),
			end: Some(end_time),
			end_state: Some(RunEndState::Success.to_string()),
			..Default::default()
		};
		let count = RunBmc::update(mm, id, run_u).await?;

		// -- Check
		assert_eq!(count, 1);
		let run = RunBmc::get(mm, id).await?;
		assert_eq!(run.answer.as_deref(), Some("task finished"));
		assert_eq!(run.end, Some(end_time));
		assert_eq!(run.end_state.as_deref(), Some("success"));

		Ok(())
	}

	#[tokio::test]
	async fn test_model_run_bmc_recompute_total_cost() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let run_c = RunForCreate {
			space_id: None,
			prompt: Some("cost aggregate test".to_string()),
			answer: None,
		};
		let run_id = RunBmc::create(mm, run_c).await?;

		let air1 = crate::model::AirForCreate {
			run_id,
			space_id: None,
			cost: Some(0.0125),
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
			error: None,
			end_state: None,
			start: None,
			ai_start: None,
			ai_end: None,
			end: None,
		};
		let air2 = crate::model::AirForCreate {
			run_id,
			cost: Some(0.0375),
			..air1.clone()
		};
		crate::model::AirBmc::create_next(mm, run_id, air1).await?;
		crate::model::AirBmc::create_next(mm, run_id, air2).await?;

		// -- Exec
		let total = RunBmc::recompute_total_cost(mm, run_id).await?;

		// -- Check
		assert!((total - 0.05).abs() < 1e-6);
		let run = RunBmc::get(mm, run_id).await?;
		let run_cost = run.total_cost.ok_or("should have total_cost")?;
		assert!((run_cost - 0.05).abs() < 1e-6);

		Ok(())
	}

	#[tokio::test]
	async fn test_model_run_bmc_space_id_and_rel_ids() -> Result<()> {
		// -- Setup & Fixtures
		let mm = get_model_manager()?;
		let mut bus_rx = crate::model::get_model_bus().subscribe();
		let test_space_id = Id::default();
		let run_c = RunForCreate {
			space_id: Some(test_space_id),
			prompt: Some("space test".to_string()),
			answer: None,
		};

		// -- Exec
		let run_id = RunBmc::create(mm, run_c).await?;

		// -- Check
		let run = RunBmc::get(mm, run_id).await?;
		assert_eq!(run.space_id, Some(test_space_id));

		let event = loop {
			let evt = bus_rx.recv().await?;
			if evt.entity == EntityType::Run && evt.id == Some(run_id) {
				break evt;
			}
		};
		assert_eq!(event.rel_ids.space_id, Some(test_space_id));

		Ok(())
	}
}

#[cfg(test)]
#[path = "run_bmc_payload_tests.rs"]
mod payload_tests;

// endregion: --- Tests

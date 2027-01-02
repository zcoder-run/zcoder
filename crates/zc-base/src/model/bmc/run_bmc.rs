use super::UcontentBmc;
use super::bench_bmc::touch_bench;
use crate::model::db::DbTx;
use crate::model::support::{DEFAULT_LIST_LIMIT, DbBmc};
use crate::model::{
	AixcBmc, EntityAction, EntityType, Id, ModelChangeEvent, ModelManager, RelIds, Result, Run, RunForCreate,
	RunForUpdate, get_model_bus,
};
use genai::chat::MessageContent;
use modql::SqliteFromRow;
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
		let bench_id = run_c.bench_id;
		mm.db()
			.exec_in_tx(|tx| {
				let active: Option<i64> = tx.exec_returning_as_optional(
					"SELECT 1 FROM bench WHERE space_id = ?1 AND id = ?2 AND coalesce(archived, 0) = 0",
					(space_id, bench_id),
				)?;
				if active.is_none() {
					return Err("The target bench is unavailable in this workspace".into());
				}

				let now = now_micro();
				let prompt_uc_id = resolve_payload(tx, run_c.prompt.as_deref())?;
				let answer_uc_id = resolve_payload(tx, run_c.answer.as_deref())?;

				tx.exec(
					"INSERT INTO run (id, space_id, bench_id, prompt_uc_id, answer_uc_id, ctime, mtime)
					 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
					params![id, space_id, bench_id, prompt_uc_id, answer_uc_id, now],
				)?;

				touch_bench(tx, space_id, bench_id, now)
			})
			.await?;

		publish_run_write(EntityAction::Created, id, RunScope { space_id, bench_id });
		Ok(id)
	}

	#[allow(unused)]
	pub async fn update(mm: &ModelManager, id: Id, run_u: RunForUpdate) -> Result<usize> {
		let RunForUpdate {
			prompt,
			answer,
			error,
			end,
			end_state,
			total_cost,
		} = run_u;
		if prompt.is_none()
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
				let Some(scope) = RunScope::find(tx, id)? else {
					return Ok(None);
				};

				let prompt_uc_id = resolve_payload(tx, prompt.as_deref())?;
				let answer_uc_id = resolve_payload(tx, answer.as_deref())?;
				let error_uc_id = resolve_payload(tx, error.as_deref())?;

				let now = now_micro();
				let count = tx.exec(
					"UPDATE run SET
						prompt_uc_id = COALESCE(?2, prompt_uc_id),
						answer_uc_id = COALESCE(?3, answer_uc_id),
						error_uc_id = COALESCE(?4, error_uc_id),
						end = COALESCE(?5, end),
						end_state = COALESCE(?6, end_state),
						total_cost = COALESCE(?7, total_cost),
						mtime = ?8
					 WHERE id = ?1",
					params![id, prompt_uc_id, answer_uc_id, error_uc_id, end, end_state, total_cost, now],
				)?;
				if count == 0 {
					return Ok(None);
				}
				touch_bench(tx, scope.space_id, scope.bench_id, now)?;
				Ok(Some(scope))
			})
			.await?;

		let Some(scope) = change else {
			return Ok(0);
		};
		publish_run_write(EntityAction::Updated, id, scope);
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

	/// Reads the newest run in the requested bench by creation time and ID.
	pub async fn latest_for_bench(mm: &ModelManager, space_id: Id, bench_id: Id) -> Result<Option<Run>> {
		let sql = format!(
			"SELECT * FROM ({RUN_PROJECTION}) AS run
			 WHERE space_id = ?1 AND bench_id = ?2 ORDER BY ctime DESC, id DESC LIMIT 1"
		);
		mm.db().fetch_first(&sql, (space_id, bench_id)).await
	}

	/// Reports candidate availability without loading the stored payload bodies.
	pub(crate) async fn tab_availability(
		mm: &ModelManager,
		space_id: Id,
		run_id: Id,
	) -> Result<Option<StoredRunTabAvailability>> {
		mm.db()
			.fetch_first(
				"SELECT r.prompt_uc_id IS NOT NULL AS user_prompt,
				        EXISTS (SELECT 1 FROM aixc AS x WHERE x.run_id = r.id
				                AND x.prompt_uc_id IS NOT NULL) AS ai_prompt,
				        EXISTS (SELECT 1 FROM aixc AS x WHERE x.run_id = r.id
				                AND x.answer_uc_id IS NOT NULL) AS ai_raw_response,
				        r.answer_uc_id IS NOT NULL AS ai_user_response,
				        (r.end IS NOT NULL OR r.end_state IS NOT NULL) AS finished
				 FROM run AS r WHERE r.space_id = ?1 AND r.id = ?2",
				(space_id, run_id),
			)
			.await
	}

	/// Reads only the submitted text for a run in the requested workspace.
	pub(crate) async fn user_prompt(mm: &ModelManager, space_id: Id, run_id: Id) -> Result<Option<String>> {
		read_tab_text(
			mm,
			space_id,
			run_id,
			"SELECT p.content FROM run AS r JOIN ucontent AS p ON p.id = r.prompt_uc_id
			 WHERE r.space_id = ?1 AND r.id = ?2",
		)
		.await
	}

	/// Reads only the processed answer for a run in the requested workspace.
	pub(crate) async fn user_response(mm: &ModelManager, space_id: Id, run_id: Id) -> Result<Option<String>> {
		read_tab_text(
			mm,
			space_id,
			run_id,
			"SELECT a.content FROM run AS r JOIN ucontent AS a ON a.id = r.answer_uc_id
			 WHERE r.space_id = ?1 AND r.id = ?2",
		)
		.await
	}

	/// Reads the stored chat requests in original call order for a run in the requested workspace.
	pub(crate) async fn ai_prompt_payloads(mm: &ModelManager, space_id: Id, run_id: Id) -> Result<Vec<(i64, String)>> {
		let rows: Vec<StoredRunPrompt> = mm
			.db()
			.fetch_all(
				"SELECT x.idx AS call_number, p.content AS prompt_json
				 FROM run AS r
				 JOIN aixc AS x ON x.run_id = r.id
				 JOIN ucontent AS p ON p.id = x.prompt_uc_id
				 WHERE r.space_id = ?1 AND r.id = ?2
				 ORDER BY x.idx ASC",
				(space_id, run_id),
			)
			.await?;
		Ok(rows.into_iter().map(|row| (row.call_number, row.prompt_json)).collect())
	}

	/// Reads only the model metadata from the latest AI call in the requested workspace.
	pub(crate) async fn model_names(
		mm: &ModelManager,
		space_id: Id,
		run_id: Id,
	) -> Result<Option<(Option<String>, Option<String>)>> {
		let row: Option<StoredRunModel> = mm
			.db()
			.fetch_first(
				"SELECT x.model_ov, x.model_upstream
				 FROM aixc AS x
				 JOIN run AS r ON r.id = x.run_id
				 WHERE r.space_id = ?1 AND r.id = ?2
				 ORDER BY x.idx DESC LIMIT 1",
				(space_id, run_id),
			)
			.await?;
		Ok(row.map(|row| (row.model_ov, row.model_upstream)))
	}

	/// Reads raw response text with its original call sequence for a run in the requested workspace.
	pub(crate) async fn raw_responses(mm: &ModelManager, space_id: Id, run_id: Id) -> Result<Vec<(i64, String)>> {
		let rows: Vec<StoredRunResponse> = mm
			.db()
			.fetch_all(
				"SELECT x.idx AS call_number, a.content AS answer_json
				 FROM run AS r
				 JOIN aixc AS x ON x.run_id = r.id
				 JOIN ucontent AS a ON a.id = x.answer_uc_id
				 WHERE r.space_id = ?1 AND r.id = ?2
				 ORDER BY x.idx ASC",
				(space_id, run_id),
			)
			.await?;

		let mut responses = Vec::with_capacity(rows.len());
		for row in rows {
			let content: MessageContent = serde_json::from_str(&row.answer_json).map_err(|err| {
				format!(
					"Cannot decode raw response for run {run_id}, call {}: {err}",
					row.call_number
				)
			})?;
			if let Some(text) = content.into_joined_texts()
				&& !text.trim().is_empty()
			{
				responses.push((row.call_number, text));
			}
		}
		Ok(responses)
	}

	pub async fn recompute_total_cost(mm: &ModelManager, run_id: Id) -> Result<f64> {
		let airs = AixcBmc::list_for_run(mm, run_id).await?;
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

#[derive(SqliteFromRow)]
pub(crate) struct StoredRunTabAvailability {
	pub(crate) user_prompt: bool,
	pub(crate) ai_prompt: bool,
	pub(crate) ai_raw_response: bool,
	pub(crate) ai_user_response: bool,
	pub(crate) finished: bool,
}

#[derive(SqliteFromRow)]
struct StoredRunText {
	content: Option<String>,
}

#[derive(SqliteFromRow)]
struct StoredRunPrompt {
	call_number: i64,
	prompt_json: String,
}

async fn read_tab_text(mm: &ModelManager, space_id: Id, run_id: Id, sql: &str) -> Result<Option<String>> {
	let row: Option<StoredRunText> = mm.db().fetch_first(sql, (space_id, run_id)).await?;
	Ok(row.and_then(|row| row.content).filter(|text| !text.trim().is_empty()))
}

#[derive(SqliteFromRow)]
struct StoredRunModel {
	model_ov: Option<String>,
	model_upstream: Option<String>,
}

#[derive(SqliteFromRow)]
struct StoredRunResponse {
	call_number: i64,
	answer_json: String,
}

const RUN_PROJECTION: &str = "
	SELECT r.id, r.space_id, r.bench_id, r.ctime, r.mtime,
	       p.content AS prompt, a.content AS answer, e.content AS error,
	       r.end, r.end_state, r.total_cost, r.aixc_idx_seq
	FROM run AS r
	LEFT JOIN ucontent AS p ON p.id = r.prompt_uc_id
	LEFT JOIN ucontent AS a ON a.id = r.answer_uc_id
	LEFT JOIN ucontent AS e ON e.id = r.error_uc_id";

fn resolve_payload(tx: &DbTx<'_>, text: Option<&str>) -> Result<Option<Id>> {
	let Some(text) = text else {
		return Ok(None);
	};
	let (id, _) = UcontentBmc::get_or_create_for_text_in_tx(tx, text, false)?;
	Ok(Some(id))
}

fn publish_run_write(action: EntityAction, id: Id, scope: RunScope) {
	get_model_bus().publish(ModelChangeEvent::new_with_bench(
		RunBmc::ENTITY_TYPE,
		action,
		Some(id),
		RelIds {
			run_id: None,
			space_id: Some(scope.space_id),
		},
		Some(scope.bench_id),
	));
}

#[derive(SqliteFromRow)]
pub(super) struct RunScope {
	pub(super) space_id: Id,
	pub(super) bench_id: Id,
}

/// Transaction-local ownership lookup.
impl RunScope {
	pub(super) fn find(tx: &DbTx<'_>, run_id: Id) -> Result<Option<Self>> {
		tx.fetch_first("SELECT space_id, bench_id FROM run WHERE id = ?1", [run_id])
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
pub(crate) async fn run_create_fixture(mm: &ModelManager) -> Result<RunForCreate> {
	use crate::model::{BenchBmc, SpaceBmc};

	let space_id = SpaceBmc::get_or_create_by_dir(mm, "/tmp/zc-test-run-fixture", None).await?;
	let bench = BenchBmc::get_default(mm, space_id).await?;
	Ok(RunForCreate {
		space_id,
		bench_id: bench.id,
		prompt: None,
		answer: None,
	})
}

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
			prompt: Some("Why is shy red?".to_string()),
			answer: Some("Because not happy.".to_string()),
			..run_create_fixture(mm).await?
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
			prompt: Some("compute task".to_string()),
			answer: None,
			..run_create_fixture(mm).await?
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
			prompt: Some("cost aggregate test".to_string()),
			answer: None,
			..run_create_fixture(mm).await?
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
		crate::model::AixcBmc::create_next(mm, run_id, air1).await?;
		crate::model::AixcBmc::create_next(mm, run_id, air2).await?;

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
		let fixture = run_create_fixture(mm).await?;
		let test_space_id = fixture.space_id;
		let bench_id = fixture.bench_id;
		let run_c = RunForCreate {
			prompt: Some("space test".to_string()),
			answer: None,
			..fixture
		};

		// -- Exec
		let run_id = RunBmc::create(mm, run_c).await?;

		// -- Check
		let run = RunBmc::get(mm, run_id).await?;
		assert_eq!(run.space_id, test_space_id);
		assert_eq!(run.bench_id, bench_id);

		let event = loop {
			let evt = bus_rx.recv().await?;
			if evt.entity == EntityType::Run && evt.id == Some(run_id) {
				break evt;
			}
		};
		assert_eq!(event.rel_ids.space_id, Some(test_space_id));
		assert_eq!(event.bench_id, Some(bench_id));

		Ok(())
	}
}

#[cfg(test)]
#[path = "run_bmc_payload_tests.rs"]
mod payload_tests;

// endregion: --- Tests

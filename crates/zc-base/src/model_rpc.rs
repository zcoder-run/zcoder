use crate::model::{
	AgentBmc, AixcBmc, BenchBmc, Id, ListSpaceOptions, ModelManager, RunBmc, SpaceBmc, get_model_manager,
};
use genai::chat::MessageContent;
use serde_json::{Map, Value};
use std::sync::LazyLock;
use zc_router::{
	ModelRpcCmd, ModelRpcCmdRx, ModelRpcError, ModelRpcReply, ModelRpcResult, RunAiPrompt, RunAiPromptField,
	RunAiPromptMessage, RunModelInfo, RunModelRates, RunRawResponse, RunTabAvailability, WorkspaceCatalogEntry,
};

// region:    --- Model RPC Handler

/// Runs the model RPC handler loop, serving the read requests that the router forwards
/// by reading Core state.
pub async fn run_model_rpc_handler(mut model_rpc_cmd_rx: ModelRpcCmdRx) {
	while let Ok(cmd) = model_rpc_cmd_rx.recv().await {
		handle_model_rpc_cmd(cmd).await;
	}
}

// endregion: --- Model RPC Handler

// region:    --- Support

async fn handle_model_rpc_cmd(cmd: ModelRpcCmd) {
	match cmd {
		ModelRpcCmd::RunGet { id, res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => RunBmc::get(mm, id).await.map(Some).map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::Run(reply));
		}
		ModelRpcCmd::RunList { options, res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => RunBmc::list(mm, Some(options)).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunList(reply));
		}
		ModelRpcCmd::AirGet { id, res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => AixcBmc::get(mm, id).await.map(Some).map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::Air(reply));
		}
		ModelRpcCmd::AirList { options, res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => AixcBmc::list(mm, Some(options)).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::AirList(reply));
		}
		ModelRpcCmd::DbSize { res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => mm.db_size().await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::DbSize(reply));
		}
		ModelRpcCmd::WorkspaceCatalog { res_tx } => {
			let reply = match model_manager() {
				Ok(mm) => load_workspace_catalog(mm).await,
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::WorkspaceCatalog(reply));
		}
		ModelRpcCmd::BenchGetDefault { space_id, res_tx } => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => BenchBmc::get_default(mm, space_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::BenchGetDefault(reply));
		}
		ModelRpcCmd::BenchListActive { space_id, res_tx } => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => BenchBmc::list_active(mm, space_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::BenchListActive(reply));
		}
		ModelRpcCmd::BenchCreateNumbered { space_id, res_tx } => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => BenchBmc::create_numbered(mm, space_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::BenchCreateNumbered(reply));
		}
		ModelRpcCmd::RunLatestForBench {
			space_id,
			bench_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => RunBmc::latest_for_bench(mm, space_id, bench_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunLatestForBench(reply));
		}
		ModelRpcCmd::RunModelInfo {
			space_id,
			run_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => load_run_model_info(mm, space_id, run_id).await,
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunModelInfo(reply));
		}
		ModelRpcCmd::RunRawResponses {
			space_id,
			run_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => RunBmc::raw_responses(mm, space_id, run_id)
					.await
					.map(|responses| {
						responses
							.into_iter()
							.map(|(call_number, raw_text)| RunRawResponse { call_number, raw_text })
							.collect()
					})
					.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunRawResponses(reply));
		}
		ModelRpcCmd::RunTabAvailability {
			space_id,
			run_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => RunBmc::tab_availability(mm, space_id, run_id)
					.await
					.map(|row| {
						row.map(|row| RunTabAvailability {
							user_prompt: row.user_prompt,
							ai_prompt: row.ai_prompt,
							ai_raw_response: row.ai_raw_response,
							ai_user_response: row.ai_user_response,
							finished: row.finished,
						})
					})
					.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunTabAvailability(reply));
		}
		ModelRpcCmd::RunUserPrompt {
			space_id,
			run_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => RunBmc::user_prompt(mm, space_id, run_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunUserPrompt(reply));
		}
		ModelRpcCmd::RunAiPrompts {
			space_id,
			run_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => load_run_ai_prompts(mm, space_id, run_id).await,
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunAiPrompts(reply));
		}
		ModelRpcCmd::RunUserResponse {
			space_id,
			run_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => RunBmc::user_response(mm, space_id, run_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::RunUserResponse(reply));
		}
		ModelRpcCmd::AgentListVisible { space_id, res_tx } => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => AgentBmc::list_visible(mm, space_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::AgentListVisible(reply));
		}
		ModelRpcCmd::AgentGetVisible {
			space_id,
			agent_id,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => AgentBmc::get_visible(mm, space_id, agent_id).await.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::AgentGetVisible(reply));
		}
		ModelRpcCmd::AgentUpdateMainTmpl {
			space_id,
			agent_id,
			main_tmpl,
			res_tx,
		} => {
			let reply = match workspace_model(space_id) {
				Ok((mm, space_id)) => AgentBmc::update_main_tmpl(mm, space_id, agent_id, main_tmpl)
					.await
					.map_err(map_model_err),
				Err(err) => Err(err),
			};
			res_tx.send(ModelRpcReply::AgentUpdateMainTmpl(reply));
		}
	}
}

async fn load_run_ai_prompts(mm: &ModelManager, space_id: Id, run_id: Id) -> ModelRpcResult<Vec<RunAiPrompt>> {
	RunBmc::ai_prompt_payloads(mm, space_id, run_id)
		.await
		.map_err(map_model_err)?
		.into_iter()
		.map(|(call_number, json)| decode_ai_prompt(run_id, call_number, &json))
		.collect()
}

fn decode_ai_prompt(run_id: Id, call_number: i64, json: &str) -> ModelRpcResult<RunAiPrompt> {
	let invalid = || {
		ModelRpcError::custom(format!(
			"Cannot decode stored AI prompt for run {run_id}, call {call_number}"
		))
	};

	// Decode the stored request envelope without dropping fields unknown to the current client library.
	let mut request: Map<String, Value> = serde_json::from_str(json).map_err(|_| invalid())?;
	let Some(Value::Array(messages)) = request.remove("messages") else {
		return Err(invalid());
	};
	let mut projected = Vec::with_capacity(messages.len());
	for message in messages {
		let Value::Object(mut fields) = message else {
			return Err(invalid());
		};
		let Some(Value::String(role)) = fields.remove("role") else {
			return Err(invalid());
		};
		let content = fields.remove("content").ok_or_else(&invalid)?;
		let content_json = serde_json::to_string_pretty(&content).map_err(|_| invalid())?;
		let text = serde_json::from_value::<MessageContent>(content)
			.ok()
			.and_then(MessageContent::into_joined_texts);
		projected.push(RunAiPromptMessage {
			role,
			text,
			content_json,
			message_fields: project_ai_prompt_fields(fields).ok_or_else(&invalid)?,
		});
	}
	Ok(RunAiPrompt {
		call_number,
		messages: projected,
		request_fields: project_ai_prompt_fields(request).ok_or_else(invalid)?,
	})
}

fn project_ai_prompt_fields(fields: Map<String, Value>) -> Option<Vec<RunAiPromptField>> {
	fields
		.into_iter()
		.map(|(name, value)| {
			Some(RunAiPromptField {
				name,
				value_json: serde_json::to_string_pretty(&value).ok()?,
			})
		})
		.collect()
}

async fn load_run_model_info(mm: &ModelManager, space_id: Id, run_id: Id) -> ModelRpcResult<Option<RunModelInfo>> {
	let Some((resolved_model, response_model)) =
		RunBmc::model_names(mm, space_id, run_id).await.map_err(map_model_err)?
	else {
		return Ok(None);
	};
	let rates = match resolved_model.as_deref() {
		Some(model) => run_model_rates(model).await,
		None => None,
	};
	Ok(Some(RunModelInfo {
		resolved_model,
		response_model,
		rates,
	}))
}

async fn run_model_rates(model: &str) -> Option<RunModelRates> {
	static CLIENT: LazyLock<Option<genai::Client>> = LazyLock::new(|| genai::Client::new().ok());

	let target = CLIENT.as_ref()?.resolve_service_target(model).await.ok()?;
	let pricing = aicost::model_pricing(&target.model)?;
	Some(RunModelRates {
		input_per_million: pricing.prices.input_normal,
		output_per_million: pricing.prices.output_normal,
	})
}

async fn load_workspace_catalog(mm: &ModelManager) -> ModelRpcResult<Vec<WorkspaceCatalogEntry>> {
	const PAGE_SIZE: i64 = 100;
	let mut offset = 0;
	let mut entries = Vec::new();
	loop {
		let mut options = ListSpaceOptions::default().with_offset(offset).with_limit(PAGE_SIZE);
		options.order_bys = Some("id".into());
		let spaces = SpaceBmc::list(mm, Some(options)).await.map_err(map_model_err)?;
		if spaces.is_empty() {
			break;
		}
		offset += spaces.len() as i64;
		entries.extend(spaces.into_iter().map(|space| WorkspaceCatalogEntry { space, is_open: false }));
	}
	entries.sort_by(|a, b| a.space.dir.cmp(&b.space.dir));
	Ok(entries)
}

fn model_manager() -> ModelRpcResult<&'static ModelManager> {
	get_model_manager().map_err(ModelRpcError::custom)
}

fn workspace_model(space_id: Option<Id>) -> ModelRpcResult<(&'static ModelManager, Id)> {
	let space_id = space_id.ok_or_else(|| ModelRpcError::custom("scoped operations require an attached workspace"))?;
	Ok((model_manager()?, space_id))
}

fn map_model_err(err: crate::model::Error) -> ModelRpcError {
	ModelRpcError::custom(err.to_string())
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;
	use genai::chat::{ChatMessage, ChatRequest};
	use serde_json::json;
	use zc_common::event_base::new_once;
	use zc_router::ModelRpcReq;

	#[test]
	fn test_model_rpc_decode_ai_prompt_preserves_request() -> Result<()> {
		// -- Setup & Fixtures
		let text = "  first line\n<AIPROG>\nreturn 42\n</AIPROG>\n";
		let mut stored = serde_json::to_value(ChatRequest::from_messages(vec![ChatMessage::user(text)]))?;
		stored["system"] = json!("Rendered system instructions");
		stored["custom"] = json!({"nested": [true, null, 42]});
		let messages = stored["messages"].as_array_mut().ok_or("Should have stored messages")?;
		messages[0]["metadata"] = json!({"name": "caller"});
		messages.push(json!({"role": "tool", "content": {"custom_part": [1, 2]}}));
		let body = serde_json::to_string(&stored)?;

		// -- Exec
		let prompt = decode_ai_prompt(Id::default(), 4, &body)?;

		// -- Check
		assert_eq!(prompt.call_number, 4);
		assert_eq!(prompt.messages.len(), 2);
		for (original, message) in stored["messages"]
			.as_array()
			.ok_or("Should have stored messages")?
			.iter()
			.zip(&prompt.messages)
		{
			assert_eq!(original["role"].as_str(), Some(message.role.as_str()));
			assert_eq!(
				serde_json::from_str::<Value>(&message.content_json)?,
				original["content"]
			);
		}
		assert_eq!(prompt.messages[0].text.as_deref(), Some(text));
		assert!(prompt.messages[0].message_fields.iter().any(|field| field.name == "metadata"));
		for field in &prompt.request_fields {
			assert_eq!(serde_json::from_str::<Value>(&field.value_json)?, stored[&field.name]);
		}
		assert_eq!(
			prompt.request_fields.len() + 1,
			stored.as_object().ok_or("Should have a request object")?.len()
		);
		Ok(())
	}

	#[test]
	fn test_model_rpc_decode_ai_prompt_reports_call_without_payload() -> Result<()> {
		// -- Setup & Fixtures
		let run_id = Id::default();
		let private_text = "private prompt text";

		// -- Exec & Check
		for body in [
			private_text.to_string(),
			json!({"messages": [{"content": private_text}]}).to_string(),
		] {
			let Err(err) = decode_ai_prompt(run_id, 7, &body) else {
				return Err("Should reject the malformed request".into());
			};
			let message = err.to_string();
			assert!(message.contains(&run_id.to_string()));
			assert!(message.contains("call 7"));
			assert!(!message.contains(private_text));
		}
		Ok(())
	}

	#[tokio::test]
	async fn test_model_rpc_run_tabs_require_attached_workspace() -> Result<()> {
		// -- Setup & Fixtures
		let run_id = Id::default();
		let requests = [
			ModelRpcReq::RunTabAvailability { run_id },
			ModelRpcReq::RunUserPrompt { run_id },
			ModelRpcReq::RunAiPrompts { run_id },
			ModelRpcReq::RunUserResponse { run_id },
		];

		// -- Exec & Check
		for (idx, req) in requests.into_iter().enumerate() {
			let (tx, rx) = new_once("test_run_tabs_missing_workspace");
			handle_model_rpc_cmd(req.into_cmd(tx)).await;
			let err = match (idx, rx.recv().await?) {
				(0, ModelRpcReply::RunTabAvailability(Err(err)))
				| (1, ModelRpcReply::RunUserPrompt(Err(err)))
				| (2, ModelRpcReply::RunAiPrompts(Err(err)))
				| (3, ModelRpcReply::RunUserResponse(Err(err))) => err,
				_ => return Err("Should return the requested reply variant with a workspace error".into()),
			};
			assert!(err.to_string().contains("attached workspace"));
		}
		Ok(())
	}
}

// endregion: --- Tests

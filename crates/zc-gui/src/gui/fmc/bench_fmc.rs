use gpui::{App, AppContext, Context, EventEmitter, Task};
use std::future::Future;
use std::time::Duration;
use tokio::runtime::Handle;
use zc_core::model::{Bench, EntityType, Id, Run};
use zc_router::{
	ExecCmd, ModelRpcResult, RouterClient, RouterMsgData, RunAiPrompt, RunModelInfo, RunRawResponse,
	RunTabAvailability, bench_create_numbered, bench_list_active, run_ai_prompts, run_latest_for_bench, run_model_info,
	run_raw_responses, run_tab_availability, run_user_prompt, run_user_response, submit_prompt,
};

pub(in crate::gui) struct BenchFmc {
	runtime: Handle,
	client: Option<RouterClient>,
	bridge: Option<Task<()>>,
}

pub(in crate::gui) enum BenchEvent {
	ActiveChanged,
	RunChanged(Id),
	Disconnected,
}

pub(in crate::gui) type BenchRpcResult<T> = Result<T, String>;

/// Constructor.
impl BenchFmc {
	pub(in crate::gui) fn new(runtime: Handle) -> Self {
		Self {
			runtime,
			client: None,
			bridge: None,
		}
	}
}

/// Connection lifecycle.
impl BenchFmc {
	pub(in crate::gui) fn connect(&mut self, client: RouterClient, cx: &mut Context<Self>) -> Option<Id> {
		self.disconnect();
		let space_id = client.space_id()?;
		let mut changes = client.take_model_change_rx()?;
		self.client = Some(client);
		self.bridge = Some(cx.spawn(async move |fmc, cx| {
			while let Ok(msg) = changes.recv().await {
				let RouterMsgData::ModelChange(change) = msg.data else {
					continue;
				};
				if change.rel_ids.space_id != Some(space_id) {
					continue;
				}
				let event = match change.entity {
					EntityType::Space => BenchEvent::ActiveChanged,
					EntityType::Run | EntityType::Aixc => {
						let Some(bench_id) = change.bench_id else {
							continue;
						};
						BenchEvent::RunChanged(bench_id)
					}
					_ => continue,
				};
				if fmc.update(cx, |_, cx| cx.emit(event)).is_err() {
					return;
				}
			}
			let _ = fmc.update(cx, |fmc, cx| {
				fmc.client = None;
				cx.emit(BenchEvent::Disconnected);
			});
		}));
		Some(space_id)
	}

	pub(in crate::gui) fn disconnect(&mut self) {
		self.bridge = None;
		self.client = None;
	}
}

/// Workspace RPCs.
impl BenchFmc {
	pub(in crate::gui) fn list_active(&self, app: &App) -> Option<Task<BenchRpcResult<Vec<Bench>>>> {
		self.request(app, "Could not load benches in time.", async |client| {
			bench_list_active(&client).await
		})
	}

	pub(in crate::gui) fn create_numbered(&self, app: &App) -> Option<Task<BenchRpcResult<Bench>>> {
		self.request(
			app,
			"Creation timed out. Check the bench list before trying again.",
			async |client| bench_create_numbered(&client).await,
		)
	}

	pub(in crate::gui) fn latest(&self, bench_id: Id, app: &App) -> Option<Task<BenchRpcResult<Option<Run>>>> {
		self.request(app, "Could not load the latest run in time.", async move |client| {
			run_latest_for_bench(&client, bench_id).await
		})
	}

	pub(in crate::gui) fn model_info(
		&self,
		run_id: Id,
		app: &App,
	) -> Option<Task<BenchRpcResult<Option<RunModelInfo>>>> {
		self.request(
			app,
			"Could not load run model information in time.",
			async move |client| run_model_info(&client, run_id).await,
		)
	}

	pub(in crate::gui) fn raw_responses(
		&self,
		run_id: Id,
		app: &App,
	) -> Option<Task<BenchRpcResult<Vec<RunRawResponse>>>> {
		self.request(app, "Could not load the raw responses in time.", async move |client| {
			run_raw_responses(&client, run_id).await
		})
	}

	pub(in crate::gui) fn tab_availability(
		&self,
		run_id: Id,
		app: &App,
	) -> Option<Task<BenchRpcResult<Option<RunTabAvailability>>>> {
		self.request(
			app,
			"Could not check run detail availability in time.",
			async move |client| run_tab_availability(&client, run_id).await,
		)
	}

	pub(in crate::gui) fn user_prompt(&self, run_id: Id, app: &App) -> Option<Task<BenchRpcResult<Option<String>>>> {
		self.request(app, "Could not load the user prompt in time.", async move |client| {
			run_user_prompt(&client, run_id).await
		})
	}

	pub(in crate::gui) fn ai_prompts(&self, run_id: Id, app: &App) -> Option<Task<BenchRpcResult<Vec<RunAiPrompt>>>> {
		self.request(app, "Could not load the AI prompts in time.", async move |client| {
			run_ai_prompts(&client, run_id).await
		})
	}

	pub(in crate::gui) fn user_response(&self, run_id: Id, app: &App) -> Option<Task<BenchRpcResult<Option<String>>>> {
		self.request(app, "Could not load the user response in time.", async move |client| {
			run_user_response(&client, run_id).await
		})
	}

	pub(in crate::gui) fn submit(
		&self,
		space_id: Id,
		bench_id: Id,
		prompt: String,
		app: &App,
	) -> Option<Task<BenchRpcResult<Id>>> {
		if self.client.as_ref()?.space_id() != Some(space_id) {
			return None;
		}
		self.request(
			app,
			"Request timed out. Check the latest result before retrying a prompt.",
			async move |client| {
				submit_prompt(
					&client,
					ExecCmd::RunPromptForBench {
						space_id,
						bench_id,
						prompt,
					},
				)
				.await
			},
		)
	}
}

/// Committed workspace changes.
impl EventEmitter<BenchEvent> for BenchFmc {}

// region:    --- Support

/// Tokio execution and GPUI reply delivery.
impl BenchFmc {
	fn request<T, F, Fut>(&self, app: &App, timeout_message: &'static str, rpc: F) -> Option<Task<BenchRpcResult<T>>>
	where
		T: Send + 'static,
		F: FnOnce(RouterClient) -> Fut + Send + 'static,
		Fut: Future<Output = ModelRpcResult<T>> + Send + 'static,
	{
		let client = self.client.clone()?;
		let job = self
			.runtime
			.spawn(async move { tokio::time::timeout(Duration::from_secs(5), rpc(client)).await });
		Some(app.background_spawn(async move {
			match job.await {
				Ok(Ok(reply)) => reply.map_err(|err| err.to_string()),
				Ok(Err(_)) => Err(timeout_message.into()),
				Err(err) => Err(err.to_string()),
			}
		}))
	}
}

// endregion: --- Support

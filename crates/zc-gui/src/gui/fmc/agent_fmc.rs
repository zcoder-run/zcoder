use gpui::{App, AppContext, Task};
use std::future::Future;
use std::time::Duration;
use tokio::runtime::Handle;
use zc_core::model::{Agent, AgentSummary, Id};
use zc_router::{ModelRpcResult, RouterClient, agent_get_visible, agent_list_visible, agent_update_main_tmpl};

pub(in crate::gui) struct AgentFmc {
	client: RouterClient,
	runtime: Handle,
}

/// Constructor.
impl AgentFmc {
	pub(in crate::gui) fn new(client: RouterClient, runtime: Handle) -> Self {
		Self { client, runtime }
	}
}

/// Workspace RPCs.
impl AgentFmc {
	pub(in crate::gui) fn list(&self, app: &App) -> Task<Result<Vec<AgentSummary>, String>> {
		self.request(app, "Loading agents timed out.", async |client| {
			agent_list_visible(&client).await
		})
	}

	pub(in crate::gui) fn get(&self, id: Id, app: &App) -> Task<Result<Option<Agent>, String>> {
		self.request(app, "Loading the template timed out.", async move |client| {
			agent_get_visible(&client, id).await
		})
	}

	pub(in crate::gui) fn save(&self, id: Id, draft: String, app: &App) -> Task<Result<Option<Agent>, String>> {
		self.request(
			app,
			"Save timed out. The template may already have been saved.",
			async move |client| agent_update_main_tmpl(&client, id, draft).await,
		)
	}
}

// region:    --- Support

/// Tokio execution and GPUI reply delivery.
impl AgentFmc {
	fn request<T, F, Fut>(&self, app: &App, timeout_message: &'static str, rpc: F) -> Task<Result<T, String>>
	where
		T: Send + 'static,
		F: FnOnce(RouterClient) -> Fut + Send + 'static,
		Fut: Future<Output = ModelRpcResult<T>> + Send + 'static,
	{
		let client = self.client.clone();
		let job = self
			.runtime
			.spawn(async move { tokio::time::timeout(Duration::from_secs(5), rpc(client)).await });
		app.background_spawn(async move {
			match job.await {
				Ok(Ok(reply)) => reply.map_err(|err| err.to_string()),
				Ok(Err(_)) => Err(timeout_message.into()),
				Err(err) => Err(err.to_string()),
			}
		})
	}
}

// endregion: --- Support

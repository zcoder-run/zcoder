use crate::model::{SpaceBmc, get_model_manager};
use futures_util::future::BoxFuture;
use zc_core::model::Id;
use zc_router::{ClientInfo, SpaceResolver};

pub struct BaseSpaceResolver;

impl SpaceResolver for BaseSpaceResolver {
	fn resolve<'a>(&'a self, info: &'a ClientInfo) -> BoxFuture<'a, zc_router::Result<Id>> {
		Box::pin(async move {
			let mm = get_model_manager().map_err(|e| zc_router::Error::custom(e.to_string()))?;
			// -- Materialize first, so the dir exists before it is canonicalized into the space row.
			// -- Materialize the workspace `.zcoder/` assets on connect, so a missing
			//    `.zcoder/config.toml` is seeded from the bundled `space/config.toml`.
			if let Err(err) = zc_asset::update_space_dir(&info.space_dir) {
				tracing::warn!("->> failed to sync workspace assets for {}: {err}", info.space_dir);
			}

			let id = SpaceBmc::get_or_create_by_dir(mm, &info.space_dir, info.label.clone())
				.await
				.map_err(|e| zc_router::Error::custom(e.to_string()))?;

			Ok(id)
		})
	}
}

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[tokio::test]
	async fn test_base_space_resolver_resolves_dir() -> Result<()> {
		let resolver = BaseSpaceResolver;
		let info = ClientInfo::from_space_dir("/tmp/zc-test-base-space-resolver");
		let id1 = resolver.resolve(&info).await?;
		let id2 = resolver.resolve(&info).await?;
		assert_eq!(id1, id2);
		Ok(())
	}

	#[tokio::test]
	async fn test_base_space_resolver_materializes_space_config() -> Result<()> {
		// -- Setup & Fixtures
		let space_dir = std::env::temp_dir().join(format!("zc-test-base-space-resolver-assets-{}", std::process::id()));
		let space_dir_str = space_dir.to_string_lossy().to_string();
		let config_path = space_dir.join(".zcoder").join("config.toml");
		let _ = std::fs::remove_dir_all(&space_dir);

		let resolver = BaseSpaceResolver;
		let info = ClientInfo::from_space_dir(space_dir_str.as_str());

		// -- Exec
		resolver.resolve(&info).await?;

		// -- Check
		assert!(
			config_path.exists(),
			"expected .zcoder/config.toml to be materialized on connect"
		);

		// -- Clean
		let _ = std::fs::remove_dir_all(&space_dir);
		Ok(())
	}
}

// endregion: --- Tests

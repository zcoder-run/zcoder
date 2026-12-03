use crate::config::{Error, Result};
use serde::{Deserialize, Serialize};
use simple_fs::SPath;
use std::collections::{BTreeMap, HashSet};
use std::ops::Deref;
use std::sync::Arc;

const MAX_ALIAS_DEPTH: usize = 16;
const REASONING_SUFFIXES: [&str; 7] = ["-zero", "-none", "-low", "-medium", "-high", "-xhigh", "-max"];

// region:    --- Types

#[derive(Debug, Clone, Default)]
pub struct Config(Arc<ConfigInner>);

impl Deref for Config {
	type Target = ConfigInner;

	fn deref(&self) -> &Self::Target {
		&self.0
	}
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(from = "ConfigToml", into = "ConfigToml")]
pub struct ConfigInner {
	pub maestro_model: Option<String>,

	pub space: Option<SpaceConfig>,

	pub model_sizes: Option<BTreeMap<String, String>>,

	pub model_aliases: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Default)]
pub struct SpaceConfig {
	pub space_dir: Option<SPath>,
}

// endregion: --- Types

// region:    --- Config

impl Config {
	pub fn from_toml_str(toml_str: &str) -> Result<Self> {
		let inner = ConfigInner::from_toml_str(toml_str)?;
		Ok(Self(Arc::new(inner)))
	}

	pub fn layer_toml_strs(base_toml: &str, overlay_toml: &str) -> Result<Self> {
		let inner = ConfigInner::layer_toml_strs(base_toml, overlay_toml)?;
		Ok(Self(Arc::new(inner)))
	}

	pub fn layer_toml_strs_layers(layers: &[&str]) -> Result<Self> {
		let inner = ConfigInner::layer_toml_strs_layers(layers)?;
		Ok(Self(Arc::new(inner)))
	}

	pub fn with_maestro_model(mut self, model: impl Into<String>) -> Self {
		Arc::make_mut(&mut self.0).maestro_model = Some(model.into());
		self
	}

	pub fn with_space_dir(mut self, dir: impl Into<SPath>) -> Self {
		let space = Arc::make_mut(&mut self.0).space.get_or_insert_with(Default::default);
		space.space_dir = Some(dir.into());
		self
	}

	pub fn with_workspace_working_dir(self, dir: impl Into<SPath>) -> Self {
		self.with_space_dir(dir)
	}

	pub fn with_model_aliases(mut self, aliases: BTreeMap<String, String>) -> Self {
		Arc::make_mut(&mut self.0).model_aliases = Some(aliases);
		self
	}

	pub fn with_model_sizes(mut self, sizes: BTreeMap<String, String>) -> Self {
		Arc::make_mut(&mut self.0).model_sizes = Some(sizes);
		self
	}

	pub fn append_model_alias(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
		Arc::make_mut(&mut self.0)
			.model_aliases
			.get_or_insert_with(BTreeMap::new)
			.insert(key.into(), value.into());
		self
	}

	pub fn append_model_size(mut self, size: impl Into<String>, target: impl Into<String>) -> Self {
		Arc::make_mut(&mut self.0)
			.model_sizes
			.get_or_insert_with(BTreeMap::new)
			.insert(size.into(), target.into());
		self
	}

	pub fn maestro_model(&self) -> &str {
		self.0.maestro_model()
	}

	pub fn space_dir(&self) -> Option<&SPath> {
		self.0.space_dir()
	}

	pub fn workspace_working_dir(&self) -> Option<&SPath> {
		self.0.space_dir()
	}

	pub fn model_sizes(&self) -> Option<&BTreeMap<String, String>> {
		self.0.model_sizes.as_ref()
	}

	pub fn model_aliases(&self) -> Option<&BTreeMap<String, String>> {
		self.0.model_aliases.as_ref()
	}

	pub fn merge(mut self, over: Config) -> Self {
		Arc::make_mut(&mut self.0).merge_with((*over.0).clone());
		self
	}

	pub fn get_model(&self, ref_name: &str) -> Result<String> {
		self.0.get_model(ref_name)
	}
}

// endregion: --- Config

// region:    --- ConfigInner

impl ConfigInner {
	pub fn from_toml_str(toml_str: &str) -> Result<Self> {
		let inner: Self = toml::from_str(toml_str)?;
		Ok(inner)
	}

	pub fn layer_toml_strs(base_toml: &str, overlay_toml: &str) -> Result<Self> {
		Self::layer_toml_strs_layers(&[base_toml, overlay_toml])
	}

	/// Layers multiple TOML strings in order, where later layers override earlier ones.
	pub fn layer_toml_strs_layers(layers: &[&str]) -> Result<Self> {
		let mut merged_json = serde_json::Value::Object(serde_json::Map::new());
		for layer in layers {
			let layer_toml_val: toml::Value = toml::from_str(layer)?;
			let layer_json: serde_json::Value =
				serde_json::to_value(layer_toml_val).map_err(|e| Error::custom(e.to_string()))?;
			merged_json = zc_common::jsons::merge(merged_json, layer_json);
		}
		let inner: ConfigInner = serde_json::from_value(merged_json).map_err(|e| Error::custom(e.to_string()))?;
		Ok(inner)
	}

	pub fn maestro_model(&self) -> &str {
		match self.maestro_model.as_deref() {
			Some(m) if !m.is_empty() => m,
			_ => "$small",
		}
	}

	pub fn space_dir(&self) -> Option<&SPath> {
		self.space.as_ref().and_then(|w| w.space_dir.as_ref())
	}

	pub fn merge_with(&mut self, over: ConfigInner) {
		if over.maestro_model.is_some() {
			self.maestro_model = over.maestro_model;
		}
		if let Some(over_space) = over.space
			&& let Some(over_dir) = over_space.space_dir
		{
			let space = self.space.get_or_insert_with(Default::default);
			space.space_dir = Some(over_dir);
		}
		if let Some(over_sizes) = over.model_sizes {
			let sizes = self.model_sizes.get_or_insert_with(BTreeMap::new);
			sizes.extend(over_sizes);
		}
		if let Some(over_aliases) = over.model_aliases {
			let aliases = self.model_aliases.get_or_insert_with(BTreeMap::new);
			aliases.extend(over_aliases);
		}
	}

	pub fn get_model(&self, ref_name: &str) -> Result<String> {
		let trimmed = ref_name.trim();
		if trimmed.is_empty() {
			return Ok(String::new());
		}

		let (trimmed_base, query_suffixes) = peel_reasoning_suffixes(trimmed);
		let mut size_suffixes = Vec::new();

		// 1. Check size preset if starts with '$'
		let target = if let Some(size_key) = trimmed_base.strip_prefix('$') {
			let size_val = self
				.model_sizes
				.as_ref()
				.and_then(|sizes| sizes.get(size_key))
				.map(|s| s.as_str())
				.ok_or_else(|| Error::ModelSizeNotFound(trimmed_base.to_string()))?;
			let (size_base, s_suffixes) = peel_reasoning_suffixes(size_val);
			size_suffixes = s_suffixes;
			size_base
		} else {
			trimmed_base
		};

		// 2. Resolve alias chain with cycle detection
		let mut current = target;
		let mut visited = HashSet::new();
		visited.insert(current);
		let mut alias_hops_suffixes: Vec<Vec<&str>> = Vec::new();

		for _ in 0..MAX_ALIAS_DEPTH {
			if let Some(aliased) = self.model_aliases.as_ref().and_then(|aliases| aliases.get(current)) {
				let (next, a_suffixes) = peel_reasoning_suffixes(aliased);
				alias_hops_suffixes.push(a_suffixes);
				if visited.contains(next) {
					return Err(Error::ModelAliasCycle(format!(
						"Circular model alias detected for '{trimmed_base}' at '{next}'"
					)));
				}
				visited.insert(next);
				current = next;
			} else {
				break;
			}
		}

		let mut model = current.to_string();
		for hop_suffixes in alias_hops_suffixes.into_iter().rev() {
			for suffix in hop_suffixes {
				model.push_str(suffix);
			}
		}
		for suffix in size_suffixes {
			model.push_str(suffix);
		}
		for suffix in query_suffixes {
			model.push_str(suffix);
		}
		Ok(model)
	}
}

// endregion: --- Config

// region:    --- Froms

impl From<Arc<ConfigInner>> for Config {
	fn from(inner: Arc<ConfigInner>) -> Self {
		Self(inner)
	}
}

impl From<ConfigInner> for Config {
	fn from(inner: ConfigInner) -> Self {
		Self(Arc::new(inner))
	}
}

impl From<ConfigToml> for ConfigInner {
	fn from(toml: ConfigToml) -> Self {
		let space = toml.space.map(|sc| SpaceConfig {
			space_dir: sc.space_dir.map(SPath::from),
		});
		let maestro_model = toml.maestro.and_then(|m| m.model);
		Self {
			maestro_model,
			space,
			model_sizes: toml.model_sizes,
			model_aliases: toml.model_aliases,
		}
	}
}

impl From<ConfigInner> for ConfigToml {
	fn from(inner: ConfigInner) -> Self {
		let space = inner.space.map(|w| SpaceConfigToml {
			space_dir: w.space_dir.map(|p| p.as_str().to_string()),
		});
		let maestro = inner.maestro_model.map(|m| MaestroToml { model: Some(m) });
		Self {
			space,
			maestro,
			model_sizes: inner.model_sizes,
			model_aliases: inner.model_aliases,
		}
	}
}

// endregion: --- Froms

// region:    --- Support

fn peel_reasoning_suffixes(mut model: &str) -> (&str, Vec<&str>) {
	let mut suffixes = Vec::new();
	'outer: loop {
		for suffix in REASONING_SUFFIXES {
			if let Some(base) = model.strip_suffix(suffix) {
				suffixes.push(suffix);
				model = base;
				continue 'outer;
			}
		}
		break;
	}
	suffixes.reverse();
	(model, suffixes)
}

#[derive(Debug, Serialize, Deserialize)]
struct ConfigToml {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[serde(rename = "workspace")]
	space: Option<SpaceConfigToml>,

	#[serde(default, skip_serializing_if = "Option::is_none")]
	maestro: Option<MaestroToml>,

	#[serde(default, skip_serializing_if = "Option::is_none")]
	model_sizes: Option<BTreeMap<String, String>>,

	#[serde(default, skip_serializing_if = "Option::is_none")]
	model_aliases: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SpaceConfigToml {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[serde(rename = "working_dir")]
	space_dir: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MaestroToml {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	model: Option<String>,
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "config_impl_tests.rs"]
mod tests;

// endregion: --- Tests

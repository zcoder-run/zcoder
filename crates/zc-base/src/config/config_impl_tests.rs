type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;

const SAMPLE_CONFIG: &str = r#"
[maestro]
model = "$small"

[model_sizes]
small   = "lite"
medium  = "flash"
big     = "sol"

[model_aliases]
lite31  = "gemini-3.1-flash-lite"
lite    = "gemini-3.5-flash-lite"
flash   = "gemini-3.8-flash"
sol     = "gpt-5.6-sol"
chain_a = "chain_b"
chain_b = "chain_c"
chain_c = "final-model"
loop_a  = "loop_b"
loop_b  = "loop_a"
"#;

#[test]
fn test_config_from_toml_str_defaults() -> Result<()> {
	// -- Exec
	let config = Config::from_toml_str("")?;

	// -- Check
	assert_eq!(config.maestro_model(), "$small");
	assert!(config.workspace_working_dir().is_none());
	assert!(config.model_sizes.is_none());
	assert!(config.model_aliases.is_none());

	Ok(())
}

#[test]
fn test_config_fluid_builders() -> Result<()> {
	// -- Exec
	let config = Config::default()
		.with_maestro_model("custom-model")
		.with_workspace_working_dir("./sub-crate")
		.append_model_size("small", "fast-one")
		.append_model_alias("fast-one", "gpt-4o-mini");

	// -- Check
	assert_eq!(config.maestro_model(), "custom-model");
	assert_eq!(config.workspace_working_dir().map(|p| p.as_str()), Some("./sub-crate"));
	assert_eq!(config.space_dir().map(|p| p.as_str()), Some("./sub-crate"));
	let resolved = config.get_model("$small")?;
	assert_eq!(resolved, "gpt-4o-mini");

	Ok(())
}

#[test]
fn test_config_layer_toml_strs() -> Result<()> {
	// -- Setup & Fixtures
	let base = r#"
[maestro]
model = "$small"

[model_aliases]
lite = "base-lite-model"
extra = "base-extra"
"#;
	let overlay = r#"
[workspace]
working_dir = "crates/zc-core"

[model_aliases]
lite = "override-lite-model"
"#;

	// -- Exec
	let config = Config::layer_toml_strs(base, overlay)?;

	// -- Check
	assert_eq!(config.space_dir().map(|p| p.as_str()), Some("crates/zc-core"));
	assert_eq!(config.get_model("lite")?, "override-lite-model");
	assert_eq!(config.get_model("extra")?, "base-extra");

	Ok(())
}

#[test]
fn test_config_layer_toml_strs_layers_three_tiers() -> Result<()> {
	// -- Setup & Fixtures
	let default_toml = r#"
[maestro]
model = "$small"

[model_sizes]
small = "lite"

[model_aliases]
lite = "gemini-3.5-flash-lite"
flash = "gemini-3.8-flash"
"#;
	let user_toml = r#"
[model_sizes]
small = "flash"

[model_aliases]
flash = "user-flash"
"#;
	let space_toml = r#"
[model_aliases]
flash = "space-flash"
extra = "space-extra"
"#;

	// -- Exec
	let config = Config::layer_toml_strs_layers(&[default_toml, user_toml, space_toml])?;

	// -- Check
	assert_eq!(config.get_model("$small")?, "space-flash");
	assert_eq!(config.get_model("extra")?, "space-extra");
	assert_eq!(config.get_model("lite")?, "gemini-3.5-flash-lite");
	assert_eq!(config.get_model("$small-high")?, "space-flash-high");

	Ok(())
}

#[test]
fn test_config_merge() -> Result<()> {
	// -- Setup & Fixtures
	let base = Config::from_toml_str(
		r#"
[maestro]
model = "$small"

[model_sizes]
small = "lite"
"#,
	)?;

	let over = Config::from_toml_str(
		r#"
[workspace]
working_dir = "crates/zc-core"

[model_sizes]
medium = "flash"
"#,
	)?;

	// -- Exec
	let merged = base.merge(over);

	// -- Check
	assert_eq!(merged.maestro_model(), "$small");
	assert_eq!(
		merged.workspace_working_dir().map(|p| p.as_str()),
		Some("crates/zc-core")
	);
	assert_eq!(
		merged.model_sizes().unwrap().get("small").map(|s| s.as_str()),
		Some("lite")
	);
	assert_eq!(
		merged.model_sizes().unwrap().get("medium").map(|s| s.as_str()),
		Some("flash")
	);

	Ok(())
}

#[test]
fn test_config_get_model_size_preset() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let model = config.get_model("$small")?;

	// -- Check
	assert_eq!(model, "gemini-3.5-flash-lite");

	Ok(())
}

#[test]
fn test_config_get_model_direct_alias() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let model = config.get_model("flash")?;

	// -- Check
	assert_eq!(model, "gemini-3.8-flash");

	Ok(())
}

#[test]
fn test_config_get_model_supported_reasoning_suffixes() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;
	let suffixes = ["-zero", "-none", "-low", "-medium", "-high", "-xhigh", "-max"];

	// -- Exec & Check
	for suffix in suffixes {
		let model = config.get_model(&format!("raw-model{suffix}"))?;
		assert_eq!(model, format!("raw-model{suffix}"));
	}

	Ok(())
}

#[test]
fn test_config_get_model_reasoning_suffix_through_model_size() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(
		r#"
[model_sizes]
small = "luna-high"

[model_aliases]
luna = "gpt-5.6-luna"
"#,
	)?;

	// -- Exec
	let model = config.get_model("$small")?;

	// -- Check
	assert_eq!(model, "gpt-5.6-luna-high");

	Ok(())
}

#[test]
fn test_config_get_model_reasoning_suffix_through_alias_chain() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let model = config.get_model("chain_a-high")?;

	// -- Check
	assert_eq!(model, "final-model-high");

	Ok(())
}

#[test]
fn test_config_get_model_unsupported_reasoning_suffix_like_text() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let model = config.get_model("custom-model-lowish")?;

	// -- Check
	assert_eq!(model, "custom-model-lowish");

	Ok(())
}

#[test]
fn test_config_get_model_raw_fallback() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let model = config.get_model("custom/my-raw-model")?;

	// -- Check
	assert_eq!(model, "custom/my-raw-model");

	Ok(())
}

#[test]
fn test_config_get_model_multi_hop_alias() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let model = config.get_model("chain_a")?;

	// -- Check
	assert_eq!(model, "final-model");

	Ok(())
}

#[test]
fn test_config_get_model_cycle_detection() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let result = config.get_model("loop_a");

	// -- Check
	assert!(result.is_err());

	Ok(())
}

#[test]
fn test_config_get_model_natural_suffix_and_repeated() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let direct_max = config.get_model("qwen3.8-max")?;
	let repeated_max = config.get_model("qwen3.8-max-max")?;

	// -- Check
	assert_eq!(direct_max, "qwen3.8-max");
	assert_eq!(repeated_max, "qwen3.8-max-max");

	Ok(())
}

#[test]
fn test_config_get_model_alias_target_with_suffix_queried_with_suffix() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(
		r#"
[model_aliases]
qwen = "qwen3.8-max"
"#,
	)?;

	// -- Exec
	let model = config.get_model("qwen-max")?;

	// -- Check
	assert_eq!(model, "qwen3.8-max-max");

	Ok(())
}

#[test]
fn test_config_get_model_size_with_suffix_and_query_suffix() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(
		r#"
[model_sizes]
small = "luna-high"

[model_aliases]
luna = "gpt-5.6-luna"
"#,
	)?;

	// -- Exec
	let model = config.get_model("$small-max")?;

	// -- Check
	assert_eq!(model, "gpt-5.6-luna-high-max");

	Ok(())
}

#[test]
fn test_config_get_model_multi_hop_accumulated_suffixes() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(
		r#"
[model_aliases]
a = "b-low"
b = "c-medium"
c = "base-model"
"#,
	)?;

	// -- Exec
	let model = config.get_model("a-high")?;

	// -- Check
	assert_eq!(model, "base-model-medium-low-high");

	Ok(())
}

#[test]
fn test_config_get_model_size_with_suffix_resolving_alias_with_suffix() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(
		r#"
[model_sizes]
small = "qwen-low"

[model_aliases]
qwen = "qwen_cloud::qwen3.8-max"
"#,
	)?;

	// -- Exec
	let model = config.get_model("$small")?;
	let model_suffixed = config.get_model("$small-high")?;

	// -- Check
	assert_eq!(model, "qwen_cloud::qwen3.8-max-low");
	assert_eq!(model_suffixed, "qwen_cloud::qwen3.8-max-low-high");

	Ok(())
}

#[test]
fn test_config_get_model_cycle_detection_with_suffixes() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(
		r#"
[model_aliases]
cycle_a = "cycle_b-low"
cycle_b = "cycle_a-high"
"#,
	)?;

	// -- Exec
	let result = config.get_model("cycle_a-max");

	// -- Check
	assert!(result.is_err());

	Ok(())
}

#[test]
fn test_config_get_model_unknown_size() -> Result<()> {
	// -- Setup & Fixtures
	let config = Config::from_toml_str(SAMPLE_CONFIG)?;

	// -- Exec
	let result = config.get_model("$huge");

	// -- Check
	assert!(result.is_err());

	Ok(())
}

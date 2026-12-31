type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>; // For tests.

use super::*;
use serde::Serialize;
use serde_json::json;

#[test]
fn test_hbs_render_simple_json() -> Result<()> {
	// -- Setup & Fixtures
	let tmpl = "Hello {{name}}!";
	let data = HbsData::from_serializable(json!({ "name": "zc" }))?;

	// -- Exec
	let rendered = render(tmpl, data)?;

	// -- Check
	assert_eq!(rendered, "Hello zc!");

	Ok(())
}

#[test]
fn test_hbs_render_serializable_struct_ref() -> Result<()> {
	// -- Setup & Fixtures
	#[derive(Serialize)]
	struct MyData {
		name: String,
		items: Vec<&'static str>,
	}
	let my_data = MyData {
		name: "zc".to_string(),
		items: vec!["a", "b"],
	};
	let tmpl = "{{name}}:{{#each items}}[{{this}}]{{/each}}";
	let data = HbsData::from_serializable(&my_data)?;

	// -- Exec
	let rendered = render(tmpl, data)?;

	// -- Check
	assert_eq!(rendered, "zc:[a][b]");

	Ok(())
}

#[test]
fn test_hbs_render_missing_var_empty() -> Result<()> {
	// -- Setup & Fixtures
	let tmpl = "Hello {{missing}}!";
	let data = HbsData::from_serializable(json!({ "name": "zc" }))?;

	// -- Exec
	let rendered = render(tmpl, data)?;

	// -- Check
	assert_eq!(rendered, "Hello !");

	Ok(())
}

#[test]
fn test_hbs_render_invalid_template_err() -> Result<()> {
	// -- Setup & Fixtures
	let tmpl = "{{#if name}}Hello {{name}}";

	// -- Exec
	let res = render(tmpl, None);

	// -- Check
	assert!(res.is_err());

	Ok(())
}

#[test]
fn test_hbs_render_optional_data() -> Result<()> {
	// -- Setup & Fixtures
	let tmpl = "Hello {{name}}!";
	let data = HbsData::from_serializable(json!({ "name": "zc" }))?;

	// -- Exec
	let without_data = render(tmpl, None)?;
	let with_data = render(tmpl, Some(data))?;

	// -- Check
	assert_eq!(without_data, "Hello !");
	assert_eq!(with_data, "Hello zc!");
	assert_eq!(HbsData::from(None).as_value(), &serde_json::Value::Null);

	Ok(())
}

#[test]
fn test_hbs_render_fallible_conversion_err() -> Result<()> {
	// -- Setup & Fixtures
	let data = JsonContext("{");

	// -- Exec
	let res = render("Hello!", data);

	// -- Check
	assert!(matches!(res, Err(Error::Json(_))));

	Ok(())
}

// region:    --- Test Support

struct JsonContext(&'static str);

/// Parses JSON before creating the template context.
impl TryFrom<JsonContext> for HbsData {
	type Error = Error;

	fn try_from(value: JsonContext) -> core::result::Result<Self, Self::Error> {
		let json: serde_json::Value = serde_json::from_str(value.0)?;
		Self::from_serializable(json)
	}
}

// endregion: --- Test Support

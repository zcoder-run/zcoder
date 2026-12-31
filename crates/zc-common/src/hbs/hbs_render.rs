use super::HbsData;
use crate::{Error, Result};
use handlebars::Handlebars;

/// Renders a Handlebars template string with the given data.
///
/// Pass `None` for a JSON null context, or `HbsData` or `Some(HbsData)` for an explicit context.
/// Use `HbsData::from_serializable` to prepare a serializable value.
pub fn render(tmpl: &str, data: impl TryInto<HbsData, Error: Into<Error>>) -> Result<String> {
	let data = data.try_into().map_err(Into::<Error>::into)?;

	let hbs = Handlebars::new();
	let rendered = hbs.render_template(tmpl, data.as_value())?;

	Ok(rendered)
}

// region:    --- Tests

#[cfg(test)]
#[path = "hbs_render_tests.rs"]
mod tests;

// endregion: --- Tests

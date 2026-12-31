type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>; // For tests.

use super::*;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;

#[test]
fn test_hbs_data_from_serializable_value() -> Result<()> {
	// -- Setup & Fixtures
	let val = json!({ "name": "zc", "count": 42 });

	// -- Exec
	let data = HbsData::from_serializable(val.clone())?;

	// -- Check
	assert_eq!(data.as_value(), &val);

	Ok(())
}

#[test]
fn test_hbs_data_from_serializable_struct() -> Result<()> {
	// -- Setup & Fixtures
	#[derive(Serialize)]
	struct MyData {
		name: String,
		count: i32,
	}
	let my_data = MyData {
		name: "zc".to_string(),
		count: 42,
	};

	// -- Exec
	let data = HbsData::from_serializable(&my_data)?;

	// -- Check
	assert_eq!(data.as_value(), &json!({ "name": "zc", "count": 42 }));

	Ok(())
}

#[test]
fn test_hbs_data_from_serializable_invalid_value_err() -> Result<()> {
	// -- Setup & Fixtures
	let mut map: HashMap<(u8, u8), u8> = HashMap::new();
	map.insert((1, 2), 3);

	// -- Exec
	let res = HbsData::from_serializable(map);

	// -- Check
	assert!(res.is_err());

	Ok(())
}

type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;

#[test]
fn test_model_rpc_req_serde_roundtrip() -> Result<()> {
	let req = ModelRpcReq::RunGet { id: Id::default() };
	let json = serde_json::to_string(&req)?;
	let back: ModelRpcReq = serde_json::from_str(&json)?;
	match back {
		ModelRpcReq::RunGet { id } => assert_eq!(id, Id::default()),
		_ => panic!("unexpected deserialized variant"),
	}

	let mut options = ListRunOptions::default().with_offset(10).with_limit(20);
	options.order_bys = Some("ctime desc".into());
	let req_list = ModelRpcReq::RunList { options };
	let json = serde_json::to_string(&req_list)?;
	let back_list: ModelRpcReq = serde_json::from_str(&json)?;
	match back_list {
		ModelRpcReq::RunList { options } => {
			assert_eq!(options.offset, Some(10));
			assert_eq!(options.limit, Some(20));
			assert!(options.order_bys.is_some());
		}
		_ => panic!("unexpected deserialized variant"),
	}

	Ok(())
}

#[test]
fn test_model_rpc_reply_serde_roundtrip() -> Result<()> {
	// -- Setup & Fixtures
	let reply = ModelRpcReply::DbSize(Ok(42));

	// -- Exec
	let json = serde_json::to_string(&reply)?;
	let back: ModelRpcReply = serde_json::from_str(&json)?;

	// -- Check
	match back {
		ModelRpcReply::DbSize(Ok(val)) => assert_eq!(val, 42),
		_ => panic!("unexpected deserialized variant"),
	}

	Ok(())
}

#[test]
fn test_model_rpc_error_serde_roundtrip() -> Result<()> {
	// -- Setup & Fixtures
	let err = ModelRpcError::custom("test error");

	// -- Exec
	let json = serde_json::to_string(&err)?;
	let back: ModelRpcError = serde_json::from_str(&json)?;

	// -- Check
	assert_eq!(back.message, "test error");

	Ok(())
}

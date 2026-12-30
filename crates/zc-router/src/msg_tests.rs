type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::*;

#[test]
fn test_msg_legacy_attach_preserves_payload() -> Result<()> {
	// -- Setup & Fixtures
	let info = ClientInfo::from_space_dir("/home/dev/zcoder");
	let mut expected_payload = [0; 128];
	let mut actual_payload = [0; 128];
	let mut expected = vec![5];
	expected.extend_from_slice(postcard::to_slice(
		&(info.space_dir.as_str(), info.label.as_deref()),
		&mut expected_payload,
	)?);

	// -- Exec
	let actual = postcard::to_slice(&RouterMsgData::Attach(info), &mut actual_payload)?;
	let decoded: RouterMsgData = postcard::from_bytes(&expected)?;

	// -- Check
	assert_eq!(&*actual, expected.as_slice());
	let RouterMsgData::Attach(info) = decoded else {
		return Err("expected legacy attach".into());
	};
	assert_eq!(info.kind, crate::ClientKind::Tui);
	assert_eq!(info.space_dir, "/home/dev/zcoder");
	Ok(())
}

#[test]
fn test_msg_router_msg_construct() -> Result<()> {
	// -- Exec
	let msg = RouterMsg {
		msg_id: MsgId::new(7),
		space_id: Id::default(),
		data: RouterMsgData::Exec(ExecCmd::RunPrompt("hello".to_string())),
	};

	// -- Check
	assert_eq!(msg.msg_id.as_u64(), 7);
	assert!(matches!(msg.data, RouterMsgData::Exec(_)));

	Ok(())
}

#[test]
fn test_msg_router_msg_serde_roundtrip() -> Result<()> {
	let msg = RouterMsg {
		msg_id: MsgId::new(42),
		space_id: Id::default(),
		data: RouterMsgData::ModelRpcReq(ModelRpcReq::DbSize),
	};
	let json = serde_json::to_string(&msg)?;
	let back: RouterMsg = serde_json::from_str(&json)?;
	assert_eq!(back.msg_id.as_u64(), 42);
	assert!(matches!(back.data, RouterMsgData::ModelRpcReq(ModelRpcReq::DbSize)));
	Ok(())
}

#[test]
fn test_msg_attach_envelope_serde_roundtrip() -> Result<()> {
	// -- Attach
	let attach = RouterMsg {
		msg_id: MsgId::new(1),
		space_id: Id::default(),
		data: RouterMsgData::Attach(ClientInfo::from_space_dir("/home/dev/zcoder")),
	};
	let json = serde_json::to_string(&attach)?;
	let back: RouterMsg = serde_json::from_str(&json)?;
	match back.data {
		RouterMsgData::Attach(info) => {
			assert_eq!(info.space_dir, "/home/dev/zcoder");
			assert_eq!(info.label.as_deref(), Some("dev/zcoder"));
		}
		_ => panic!("unexpected deserialized variant"),
	}

	// -- AttachOk
	let assigned = Id::try_from("00000000-0000-0000-0000-000000000007".to_string())?;
	let attach_ok = RouterMsg::new(RouterMsgData::AttachOk(assigned));
	let json = serde_json::to_string(&attach_ok)?;
	let back: RouterMsg = serde_json::from_str(&json)?;
	match back.data {
		RouterMsgData::AttachOk(id) => assert_eq!(id, assigned),
		_ => panic!("unexpected deserialized variant"),
	}

	// -- AttachErr
	let attach_err = RouterMsg::new(RouterMsgData::AttachErr("attach failed".to_string()));
	let json = serde_json::to_string(&attach_err)?;
	let back: RouterMsg = serde_json::from_str(&json)?;
	match back.data {
		RouterMsgData::AttachErr(message) => assert_eq!(message, "attach failed"),
		_ => panic!("unexpected deserialized variant"),
	}

	Ok(())
}

type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

use super::hash_type::B3_HASH_LEN;
use super::*;
use simple_fs::{SPath, ensure_file_dir};

#[test]
fn test_hash_b3_hash_string_utf8() -> Result<()> {
	// -- Setup & Fixtures
	let content = "hello 🌍";

	// -- Exec
	let hash = b3_hash_string(content)?;

	// -- Check
	assert_eq!(hash.as_bytes(), blake3::hash(content.as_bytes()).as_bytes());
	Ok(())
}

#[test]
fn test_hash_b3_hash_stream_binary() -> Result<()> {
	// -- Setup & Fixtures
	let content = [0u8, 255, 128, 42];

	// -- Exec
	let hash = b3_hash_stream(content.as_slice())?;

	// -- Check
	assert_eq!(hash.as_bytes(), blake3::hash(&content).as_bytes());
	Ok(())
}

#[test]
fn test_hash_b3_hash_file_matches_blake3() -> Result<()> {
	// -- Setup & Fixtures
	let content = b"hello file";
	let dir = SPath::new(".tmp/tests-data/.tmp/test_hash_b3_hash_file_matches_blake3");
	let path = dir.join("content.txt");
	ensure_file_dir(&path)?;
	std::fs::write(path.as_std_path(), content)?;

	// -- Exec
	let hash = b3_hash_file(&path)?;

	// -- Check
	assert_eq!(hash.as_bytes(), blake3::hash(content).as_bytes());

	// std::fs::remove_dir_all(dir.as_std_path())?;
	Ok(())
}

#[test]
fn test_hash_b3_hasher_update_composed() -> Result<()> {
	// -- Setup & Fixtures
	let mut hasher = B3Hasher::new();
	let payload = "🌍";

	// -- Exec
	hasher.update("is_json=false");
	hasher.update(format!("length={}", payload.len()));
	hasher.update(payload);
	let hash = hasher.finalize();

	// -- Check
	let expected = b3_hash_string("is_json=falselength=4🌍")?;
	assert_eq!(hash, expected);
	Ok(())
}

#[test]
fn test_hash_hash_as_bytes_round_trip() -> Result<()> {
	// -- Setup & Fixtures
	let bytes = [7; B3_HASH_LEN];

	// -- Exec
	let hash = Hash::from_bytes(bytes);

	// -- Check
	assert_eq!(hash.as_bytes(), &bytes);
	Ok(())
}

#[test]
fn test_hash_hash_as_b58_preserves_leading_zeroes() -> Result<()> {
	// -- Setup & Fixtures
	let mut bytes = [0; B3_HASH_LEN];
	bytes[B3_HASH_LEN - 1] = 1;
	let hash = Hash::from_bytes(bytes);

	// -- Exec
	let encoded = hash.as_b58();

	// -- Check
	assert_eq!(encoded, format!("{}2", "1".repeat(B3_HASH_LEN - 1)));
	Ok(())
}

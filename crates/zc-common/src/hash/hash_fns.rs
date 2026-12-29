use super::{Error, Hash, Result};
use simple_fs::SPath;
use std::fs::File;
use std::io::Read;

/// An incremental BLAKE3 hasher.
#[derive(Default)]
pub struct B3Hasher(blake3::Hasher);

/// Hashes the bytes of a file with BLAKE3.
pub fn b3_hash_file(path: &SPath) -> Result<Hash> {
	let file = File::open(path.as_std_path()).map_err(|source| Error::FileOpen { source })?;
	b3_hash_stream(file)
}

/// Hashes a string's UTF-8 bytes with BLAKE3.
pub fn b3_hash_string(content: &str) -> Result<Hash> {
	Ok(blake3::hash(content.as_bytes()).into())
}

/// Hashes a readable stream with BLAKE3.
pub fn b3_hash_stream(content: impl Read) -> Result<Hash> {
	let mut hasher = blake3::Hasher::new();
	hasher.update_reader(content).map_err(|source| Error::StreamRead { source })?;
	Ok(hasher.finalize().into())
}

/// Constructors
impl B3Hasher {
	pub fn new() -> Self {
		Self::default()
	}
}

/// Incremental hashing
impl B3Hasher {
	/// Adds bytes to the digest input without inserting separators.
	pub fn update(&mut self, bytes: impl AsRef<[u8]>) {
		self.0.update(bytes.as_ref());
	}

	/// Finishes hashing and returns the digest.
	pub fn finalize(self) -> Hash {
		self.0.finalize().into()
	}
}

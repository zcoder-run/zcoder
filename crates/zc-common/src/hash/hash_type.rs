pub(super) const B3_HASH_LEN: usize = 32;

/// A 32-byte BLAKE3 digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hash([u8; B3_HASH_LEN]);

/// Constructors
impl Hash {
	pub fn from_bytes(bytes: [u8; B3_HASH_LEN]) -> Self {
		Self(bytes)
	}
}

/// Accessors
impl Hash {
	pub fn as_bytes(&self) -> &[u8; B3_HASH_LEN] {
		&self.0
	}

	pub fn as_b58(&self) -> String {
		bs58::encode(self.0).into_string()
	}
}

// region:    --- Froms

impl From<blake3::Hash> for Hash {
	fn from(value: blake3::Hash) -> Self {
		Self(value.into())
	}
}

// endregion: --- Froms

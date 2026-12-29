//! BLAKE3 hashing and digest encoding.

// region:    --- Modules

mod error;
mod hash_fns;
mod hash_type;

pub use error::{Error, Result};
pub use hash_fns::{B3Hasher, b3_hash_file, b3_hash_stream, b3_hash_string};
pub use hash_type::Hash;

#[cfg(test)]
#[path = "hash_tests.rs"]
mod tests;

// endregion: --- Modules

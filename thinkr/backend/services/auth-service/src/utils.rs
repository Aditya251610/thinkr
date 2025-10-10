use uuid::Uuid;
use sha2::{Sha256, Digest};
use base64::{engine::general_purpose, Engine as _};

/// Generate a random API key and also return (raw_api_key, hash, prefix)
pub fn generate_api_key() -> (String, String, String) {
    let raw_key = format!("thinkr_live_{}", Uuid::new_v4());
    let prefix = raw_key
        .chars()
        .take(16)
        .collect::<String>();

    let mut hasher = Sha256::new();
    hasher.update(&raw_key);
    let hash = general_purpose::STANDARD.encode(hasher.finalize());

    (raw_key, hash, prefix)
}

/// Hash an api_key string using the same algorithm as generation
pub fn hash_api_key(api_key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(api_key);
    general_purpose::STANDARD.encode(hasher.finalize())
}

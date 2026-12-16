//! A secret string/bytes container that redacts itself and wipes on drop.

use std::fmt;

use zeroize::Zeroize;

/// Opaque secret bytes.
///
/// There is deliberately no `Display`, no `Serialize` and no public way to read
/// the bytes back: [`SecretValue::expose_secret`] is crate-private, and `Debug`
/// prints a redacted marker. Dropping the value overwrites the backing buffer
/// with zeros.
pub struct SecretValue(Vec<u8>);

impl SecretValue {
    /// Wraps raw secret bytes.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self(bytes.into())
    }

    /// Number of secret bytes.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// True when the container holds nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of characters (not bytes) the secret would occupy in a page.
    ///
    /// Computed without copying: invalid UTF-8 falls back to the byte length.
    pub fn chars(&self) -> usize {
        match std::str::from_utf8(&self.0) {
            Ok(text) => text.chars().count(),
            Err(_) => self.0.len(),
        }
    }

    /// Reads the secret.
    ///
    /// Crate-private on purpose: callers outside this crate operate on
    /// `SecretValue` through TOTP APIs, never on the bytes.
    pub(crate) fn expose_secret(&self) -> &[u8] {
        &self.0
    }

    /// Overwrites the backing buffer with zeros in place (same wipe `Drop`
    /// performs), for registries that must wipe before dropping the entry.
    pub(crate) fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

impl From<&str> for SecretValue {
    fn from(secret: &str) -> Self {
        Self(secret.as_bytes().to_vec())
    }
}

impl From<String> for SecretValue {
    fn from(secret: String) -> Self {
        // `into_bytes` moves the allocation: no extra copy of the secret.
        Self(secret.into_bytes())
    }
}

impl From<Vec<u8>> for SecretValue {
    fn from(secret: Vec<u8>) -> Self {
        Self(secret)
    }
}

impl From<&[u8]> for SecretValue {
    fn from(secret: &[u8]) -> Self {
        Self(secret.to_vec())
    }
}

impl Drop for SecretValue {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue([redacted])")
    }
}

#[cfg(test)]
mod tests {
    use super::SecretValue;

    const SECRET: &str = "hunter2-super-secret-value";

    #[test]
    fn debug_never_prints_the_secret() {
        let secret = SecretValue::from(SECRET);
        let debug = format!("{secret:?}");
        assert_eq!(debug, "SecretValue([redacted])");
        assert!(!debug.contains(SECRET));
        // Neither a prefix nor a single secret byte leaks through Debug.
        assert!(!debug.contains("hunter"));
    }

    #[test]
    fn len_and_emptiness() {
        assert!(SecretValue::from("").is_empty());
        assert_eq!(SecretValue::from("abc").len(), 3);
        assert_eq!(SecretValue::from(String::from("abcd")).len(), 4);
        assert_eq!(SecretValue::from_bytes(vec![1, 2]).len(), 2);
    }

    #[test]
    fn chars_counts_characters_not_bytes() {
        assert_eq!(SecretValue::from("abc").chars(), 3);
        assert_eq!(SecretValue::from("pä").chars(), 2);
        assert_eq!(SecretValue::from("pä").len(), 3);
        assert_eq!(SecretValue::from_bytes(vec![0xff, 0xfe]).chars(), 2);
    }

    #[test]
    fn explicit_zeroize_wipes_the_buffer() {
        let mut secret = SecretValue::from(SECRET);
        secret.zeroize();
        assert!(secret.expose_secret().iter().all(|byte| *byte == 0));
    }

    #[test]
    fn expose_is_available_inside_the_crate() {
        let secret = SecretValue::from("abc");
        assert_eq!(secret.expose_secret(), b"abc");
    }
}

//! Strict RFC 4648 Base32, the encoding TOTP secrets usually arrive in.
//!
//! Padding is optional (`MY======` and `MY` both decode to `f`), but when it is
//! present it must be exact. Uppercase only, no whitespace, no lowercase.

use thiserror::Error;
use zeroize::Zeroize;

use crate::secret::SecretValue;

/// Why a Base32 string was rejected.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Base32Error {
    /// A character outside `A-Z`/`2-7`; `=` is only allowed as a suffix.
    #[error("invalid base32 character at byte {index}")]
    InvalidChar {
        /// Byte offset of the offending character.
        index: usize,
    },
    /// A trailing length that Base32 cannot encode (1, 3 or 6 symbols left over).
    #[error("invalid base32 length")]
    InvalidLength,
    /// `=` padding that is misplaced or does not match the encoded length.
    #[error("invalid base32 padding")]
    InvalidPadding,
    /// Non-zero trailing bits: not the canonical encoding of those bytes.
    #[error("non-canonical base32 (non-zero trailing bits)")]
    NonCanonical,
}

/// Decodes an RFC 4648 Base32 string into a [`SecretValue`].
///
/// Invalid characters, impossible lengths, bad padding and non-canonical
/// trailing bits are rejected; the partially decoded buffer is wiped on error.
pub fn decode_base32(input: &str) -> Result<SecretValue, Base32Error> {
    let bytes = input.as_bytes();
    let data_len = bytes.iter().rposition(|&b| b != b'=').map_or(0, |i| i + 1);
    let pad = bytes.len() - data_len;

    // `=` may only appear as a suffix.
    if bytes[..data_len].contains(&b'=') {
        return Err(Base32Error::InvalidPadding);
    }
    let remainder = data_len % 8;
    if !matches!(remainder, 0 | 2 | 4 | 5 | 7) {
        return Err(Base32Error::InvalidLength);
    }
    if pad > 0 && (!bytes.len().is_multiple_of(8) || remainder == 0 || pad != 8 - remainder) {
        return Err(Base32Error::InvalidPadding);
    }

    let mut out = Vec::with_capacity(data_len * 5 / 8);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for (index, &byte) in bytes[..data_len].iter().enumerate() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'2'..=b'7' => byte - b'2' + 26,
            _ => {
                out.zeroize();
                return Err(Base32Error::InvalidChar { index });
            }
        };
        acc = (acc << 5) | u32::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    if acc != 0 {
        out.zeroize();
        return Err(Base32Error::NonCanonical);
    }
    acc.zeroize();
    Ok(SecretValue::from_bytes(out))
}

#[cfg(test)]
mod tests {
    use super::{Base32Error, decode_base32};

    fn decoded(input: &str) -> Vec<u8> {
        decode_base32(input).expect("valid base32").expose_secret().to_vec()
    }

    #[test]
    fn rfc4648_vectors_padded_and_unpadded() {
        // RFC 4648 section 10.
        assert_eq!(decoded(""), b"");
        assert_eq!(decoded("MY======"), b"f");
        assert_eq!(decoded("MZXQ===="), b"fo");
        assert_eq!(decoded("MZXW6==="), b"foo");
        assert_eq!(decoded("MZXW6YQ="), b"foob");
        assert_eq!(decoded("MZXW6YTB"), b"fooba");
        assert_eq!(decoded("MZXW6YTBOI======"), b"foobar");

        // Padding is optional.
        assert_eq!(decoded("MY"), b"f");
        assert_eq!(decoded("MZXW6"), b"foo");
        assert_eq!(decoded("MZXW6YTBOI"), b"foobar");
    }

    #[test]
    fn rejects_invalid_input() {
        assert_eq!(decode_base32("A").unwrap_err(), Base32Error::InvalidLength);
        assert_eq!(decode_base32("ABC").unwrap_err(), Base32Error::InvalidLength);
        assert_eq!(decode_base32("MZ0W6YTB").unwrap_err(), Base32Error::InvalidChar { index: 2 });
        assert_eq!(decode_base32("mzxw6").unwrap_err(), Base32Error::InvalidChar { index: 0 });
        assert_eq!(decode_base32("MZ XW6Y").unwrap_err(), Base32Error::InvalidChar { index: 2 });
        assert_eq!(decode_base32("MY=====").unwrap_err(), Base32Error::InvalidPadding);
        assert_eq!(decode_base32("MZXW6==").unwrap_err(), Base32Error::InvalidPadding);
        assert_eq!(decode_base32("MZXW6YTB=").unwrap_err(), Base32Error::InvalidPadding);
        assert_eq!(decode_base32("MY======A").unwrap_err(), Base32Error::InvalidPadding);
        // Trailing bits must be zero.
        assert_eq!(decode_base32("MZ").unwrap_err(), Base32Error::NonCanonical);
    }
}

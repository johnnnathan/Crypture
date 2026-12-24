//! Self-contained classical Caesar and Vigenère cipher operations for the sandbox.
//!
//! # Fixed-Byte Semantics
//!
//! All byte-oriented functions (`*_bytes`) preserve exact byte length (`output.len() == input.len()`):
//! - Each input byte produces exactly one output byte (no padding, framing, or expansion).
//! - Only ASCII alphabetic bytes (`b'A'..=b'Z'` and `b'a'..=b'z'`) are shifted modulo 26,
//!   preserving uppercase and lowercase.
//! - All non-letter bytes—including spaces, ASCII punctuation, digits, control bytes, and
//!   non-ASCII bytes (`0x80..=0xFF`)—are copied through unchanged.
//! - Because only 7-bit ASCII letters are substituted with 7-bit ASCII letters, valid UTF-8
//!   input is guaranteed to remain valid UTF-8 output.
//! - In Vigenère operations, the keystream index advances **only** on ASCII alphabetic input
//!   bytes, never on non-letter bytes.
//! - Vigenère keys are validated strictly: empty keys and keys containing any non-ASCII-letter
//!   byte return an explicit [`ClassicalError`] with no silent fallback.
//!
//! # API Summary
//!
//! - [`ClassicalError`]: Explicit error type for invalid or empty keys.
//! - [`caesar_encrypt_bytes`], [`caesar_decrypt_bytes`]: Byte-slice Caesar cipher.
//! - [`caesar_encrypt`], [`caesar_decrypt`]: `&str` convenience wrappers for Caesar cipher.
//! - [`validate_vigenere_key`]: Validates a Vigenère key and converts it to `0..=25` shifts.
//! - [`vigenere_encrypt_bytes`], [`vigenere_decrypt_bytes`]: Byte-slice Vigenère cipher.
//! - [`vigenere_encrypt`], [`vigenere_decrypt`]: `&str` convenience wrappers for Vigenère cipher.

use std::error::Error;
use std::fmt;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Errors returned by classical cipher operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassicalError {
    /// The provided key is empty (0 bytes).
    EmptyKey,
    /// The provided key contains a byte that is not an ASCII letter (`A-Z` or `a-z`).
    InvalidKeyByte {
        /// 0-based byte index of the first invalid byte in the key.
        index: usize,
        /// The invalid byte value.
        byte: u8,
    },
}

impl fmt::Display for ClassicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClassicalError::EmptyKey => write!(f, "Vigenere key must not be empty"),
            ClassicalError::InvalidKeyByte { index, byte } => write!(
                f,
                "invalid Vigenere key byte 0x{byte:02X} at index {index}: expected ASCII letter A-Z or a-z"
            ),
        }
    }
}

impl Error for ClassicalError {}

#[derive(Clone, Debug, PartialEq)]
pub struct VigenereKey {
    text: String,
    shifts: Vec<u8>,
}

impl TryFrom<String> for VigenereKey {
    type Error = ClassicalError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let shifts = validate_vigenere_key(text.as_bytes())?;
        Ok(Self { text, shifts })
    }
}

impl Serialize for VigenereKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

impl<'de> Deserialize<'de> for VigenereKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::try_from(text).map_err(serde::de::Error::custom)
    }
}

impl VigenereKey {
    pub fn transform(&self, input: &[u8], decrypt: bool) -> Vec<u8> {
        transform_with_shifts(input, &self.shifts, !decrypt)
    }
}

#[inline]
fn shift_ascii_letter(byte: u8, shift: u8) -> u8 {
    debug_assert!(shift < 26);
    match byte {
        b'A'..=b'Z' => b'A' + (byte - b'A' + shift) % 26,
        b'a'..=b'z' => b'a' + (byte - b'a' + shift) % 26,
        _ => byte,
    }
}

/// Encrypts `input` bytes using the Caesar cipher with `shift` (normalized modulo 26).
///
/// Preserves exact byte length, ASCII letter case, and all non-letter bytes unchanged.
pub fn caesar_encrypt_bytes(input: &[u8], shift: i32) -> Vec<u8> {
    let k = shift.rem_euclid(26) as u8;
    input.iter().map(|&b| shift_ascii_letter(b, k)).collect()
}

/// Decrypts `input` bytes using the Caesar cipher with `shift` (normalized modulo 26).
///
/// Preserves exact byte length, ASCII letter case, and all non-letter bytes unchanged.
pub fn caesar_decrypt_bytes(input: &[u8], shift: i32) -> Vec<u8> {
    let k = shift.rem_euclid(26) as u8;
    let inv = (26 - k) % 26;
    input.iter().map(|&b| shift_ascii_letter(b, inv)).collect()
}

/// Encrypts `text` using the Caesar cipher with `shift` (normalized modulo 26).
///
/// Preserves case, punctuation, whitespace, and non-ASCII characters.
pub fn caesar_encrypt(text: &str, shift: i32) -> String {
    let bytes = caesar_encrypt_bytes(text.as_bytes(), shift);
    String::from_utf8(bytes).expect("ASCII letter substitution preserves UTF-8")
}

/// Decrypts `text` using the Caesar cipher with `shift` (normalized modulo 26).
///
/// Preserves case, punctuation, whitespace, and non-ASCII characters.
pub fn caesar_decrypt(text: &str, shift: i32) -> String {
    let bytes = caesar_decrypt_bytes(text.as_bytes(), shift);
    String::from_utf8(bytes).expect("ASCII letter substitution preserves UTF-8")
}

/// Validates a Vigenère `key` and converts each ASCII letter into a shift in `0..=25`.
///
/// Key letters are treated case-insensitively (`A`/`a` -> `0`, ..., `Z`/`z` -> `25`).
/// Returns [`ClassicalError::EmptyKey`] if `key` is empty, or
/// [`ClassicalError::InvalidKeyByte`] on the first non-ASCII-letter byte.
pub fn validate_vigenere_key(key: &[u8]) -> Result<Vec<u8>, ClassicalError> {
    if key.is_empty() {
        return Err(ClassicalError::EmptyKey);
    }

    let mut shifts = Vec::with_capacity(key.len());
    for (index, &byte) in key.iter().enumerate() {
        let shift = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a',
            _ => return Err(ClassicalError::InvalidKeyByte { index, byte }),
        };
        shifts.push(shift);
    }
    Ok(shifts)
}

fn vigenere_transform_bytes(
    input: &[u8],
    key: &[u8],
    encrypt: bool,
) -> Result<Vec<u8>, ClassicalError> {
    let shifts = validate_vigenere_key(key)?;
    Ok(transform_with_shifts(input, &shifts, encrypt))
}

fn transform_with_shifts(input: &[u8], shifts: &[u8], encrypt: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut key_idx = 0usize;

    for &byte in input {
        if byte.is_ascii_alphabetic() {
            let shift = shifts[key_idx % shifts.len()];
            key_idx += 1;
            let effective_shift = if encrypt { shift } else { (26 - shift) % 26 };
            out.push(shift_ascii_letter(byte, effective_shift));
        } else {
            out.push(byte);
        }
    }

    out
}

/// Encrypts `input` bytes using the Vigenère cipher with `key`.
///
/// Preserves exact byte length, ASCII letter case, and non-letter bytes.
/// Does not advance the key index on non-letter bytes.
/// Returns [`ClassicalError`] if `key` is empty or contains non-ASCII-letter bytes.
pub fn vigenere_encrypt_bytes(input: &[u8], key: &[u8]) -> Result<Vec<u8>, ClassicalError> {
    vigenere_transform_bytes(input, key, true)
}

/// Decrypts `input` bytes using the Vigenère cipher with `key`.
///
/// Preserves exact byte length, ASCII letter case, and non-letter bytes.
/// Does not advance the key index on non-letter bytes.
/// Returns [`ClassicalError`] if `key` is empty or contains non-ASCII-letter bytes.
pub fn vigenere_decrypt_bytes(input: &[u8], key: &[u8]) -> Result<Vec<u8>, ClassicalError> {
    vigenere_transform_bytes(input, key, false)
}

/// Encrypts `text` using the Vigenère cipher with `key`.
///
/// Preserves case, punctuation, whitespace, and non-ASCII characters without
/// advancing the key on non-letter bytes.
/// Returns [`ClassicalError`] if `key` is empty or contains non-ASCII-letter bytes.
pub fn vigenere_encrypt(text: &str, key: &str) -> Result<String, ClassicalError> {
    let bytes = vigenere_encrypt_bytes(text.as_bytes(), key.as_bytes())?;
    Ok(String::from_utf8(bytes).expect("ASCII letter substitution preserves UTF-8"))
}

/// Decrypts `text` using the Vigenère cipher with `key`.
///
/// Preserves case, punctuation, whitespace, and non-ASCII characters without
/// advancing the key on non-letter bytes.
/// Returns [`ClassicalError`] if `key` is empty or contains non-ASCII-letter bytes.
pub fn vigenere_decrypt(text: &str, key: &str) -> Result<String, ClassicalError> {
    let bytes = vigenere_decrypt_bytes(text.as_bytes(), key.as_bytes())?;
    Ok(String::from_utf8(bytes).expect("ASCII letter substitution preserves UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caesar_known_vectors() {
        let plain = "THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG";
        let cipher = "WKH TXLFN EURZQ IRA MXPSV RYHU WKH ODCB GRJ";
        assert_eq!(caesar_encrypt(plain, 3), cipher);
        assert_eq!(caesar_decrypt(cipher, 3), plain);

        // ROT13 self-inverse vector
        assert_eq!(caesar_encrypt("Hello, World!", 13), "Uryyb, Jbeyq!");
        assert_eq!(caesar_decrypt("Uryyb, Jbeyq!", 13), "Hello, World!");
    }

    #[test]
    fn caesar_preserves_case_punctuation_and_fixed_bytes() {
        let input = "Attack at Dawn! 123\n";
        let encrypted = caesar_encrypt(input, 5);
        assert_eq!(encrypted, "Fyyfhp fy Ifbs! 123\n");
        assert_eq!(encrypted.len(), input.len());
        assert_eq!(caesar_decrypt(&encrypted, 5), input);

        // Non-ASCII bytes pass through untouched in fixed-byte mode
        let raw = [b'A', 0x00, 0xFF, b'z', b'!'];
        let enc_raw = caesar_encrypt_bytes(&raw, 1);
        assert_eq!(enc_raw, vec![b'B', 0x00, 0xFF, b'a', b'!']);
        assert_eq!(caesar_decrypt_bytes(&enc_raw, 1), raw);
    }

    #[test]
    fn caesar_shift_normalization_and_edge_cases() {
        assert_eq!(caesar_encrypt("", 3), "");
        assert_eq!(caesar_encrypt("Abc", 0), "Abc");
        assert_eq!(caesar_encrypt("Abc", 26), "Abc");
        assert_eq!(caesar_encrypt("Abc", 29), "Def");
        assert_eq!(caesar_encrypt("Def", -3), "Abc");
        assert_eq!(caesar_decrypt("Abc", -3), "Def");

        // i32::MIN must not overflow
        let s = "Sandbox-42";
        let enc = caesar_encrypt(s, i32::MIN);
        assert_eq!(enc.len(), s.len());
        assert_eq!(caesar_decrypt(&enc, i32::MIN), s);
    }

    #[test]
    fn vigenere_known_vectors() {
        assert_eq!(
            vigenere_encrypt("ATTACKATDAWN", "LEMON").unwrap(),
            "LXFOPVEFRNHR"
        );
        assert_eq!(
            vigenere_decrypt("LXFOPVEFRNHR", "LEMON").unwrap(),
            "ATTACKATDAWN"
        );

        assert_eq!(
            vigenere_encrypt("MICHIGAN TECHNOLOGICAL UNIVERSITY", "HOUGHTON").unwrap(),
            "TWWNPZOA ASWNUHZBNWWGS NBVCSLYPMM"
        );
        assert_eq!(
            vigenere_decrypt("TWWNPZOA ASWNUHZBNWWGS NBVCSLYPMM", "HOUGHTON").unwrap(),
            "MICHIGAN TECHNOLOGICAL UNIVERSITY"
        );
    }

    #[test]
    fn vigenere_preserves_case_punctuation_and_does_not_advance_key() {
        let plain = "Attack at dawn! 123";
        let cipher = vigenere_encrypt(plain, "Lemon").unwrap();
        assert_eq!(cipher, "Lxfopv ef rnhr! 123");
        assert_eq!(cipher.len(), plain.len());
        assert_eq!(vigenere_decrypt(&cipher, "lEmOn").unwrap(), plain);

        // Fixed-byte mode with non-ASCII and control bytes
        let raw = [b'A', 0x00, 0x80, b'T', b'-', b't'];
        let enc = vigenere_encrypt_bytes(&raw, b"BC").unwrap();
        // Shifts: B=1, C=2; non-letters do not advance key: A(+1)=B, T(+2)=V, t(+1)=u
        assert_eq!(enc, vec![b'B', 0x00, 0x80, b'V', b'-', b'u']);
        assert_eq!(vigenere_decrypt_bytes(&enc, b"bc").unwrap(), raw);
    }

    #[test]
    fn vigenere_key_validation_explicit_errors() {
        assert_eq!(validate_vigenere_key(b""), Err(ClassicalError::EmptyKey));
        assert_eq!(
            vigenere_encrypt("ABC", ""),
            Err(ClassicalError::EmptyKey)
        );
        assert_eq!(
            vigenere_decrypt("ABC", ""),
            Err(ClassicalError::EmptyKey)
        );

        assert_eq!(
            validate_vigenere_key(b"A1B"),
            Err(ClassicalError::InvalidKeyByte {
                index: 1,
                byte: b'1',
            })
        );
        assert_eq!(
            vigenere_encrypt("ABC", "LE MON"),
            Err(ClassicalError::InvalidKeyByte {
                index: 2,
                byte: b' ',
            })
        );
        assert_eq!(
            vigenere_decrypt("ABC", "KEY!"),
            Err(ClassicalError::InvalidKeyByte {
                index: 3,
                byte: b'!',
            })
        );
        assert_eq!(
            vigenere_encrypt("ABC", "é"),
            Err(ClassicalError::InvalidKeyByte {
                index: 0,
                byte: 0xC3,
            })
        );
    }
}

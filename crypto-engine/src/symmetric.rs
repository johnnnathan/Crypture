//! Self-contained symmetric cryptography module for the circuit sandbox.
//!
//! Provides:
//! - Single-block encryption and decryption for AES-128, AES-192, AES-256,
//!   and historical/educational DES and Double-DES (2DES).
//! - Block cipher modes of operation: ECB, CBC, PCBC, and CTR (all backed by
//!   RustCrypto crates).
//! - Authenticated encryption with associated data (AEAD): AES-128-GCM,
//!   AES-192-GCM, and AES-256-GCM with explicit 12-byte nonce, 16-byte tag,
//!   and strict authentication checks (never returning plaintext on failure).
//!
//! # Educational / Historical Ciphers
//! [`BlockCipherAlgorithm::Des`] and [`BlockCipherAlgorithm::DoubleDes`] are
//! included strictly for educational and historical demonstration. Both use
//! 64-bit blocks and are cryptographically weak by modern standards (DES has
//! a 56-bit effective key; Double-DES has 112-bit effective key material and
//! is vulnerable to meet-in-the-middle attacks). Do not use them for real
//! security.

use aes_gcm::{
    Aes128Gcm, Aes256Gcm, AesGcm,
    aead::{AeadInOut, Nonce, Tag, consts::U12},
};
use cipher::{
    AlgorithmName, Block, BlockCipherDecBackend, BlockCipherDecClosure, BlockCipherDecrypt,
    BlockCipherEncBackend, BlockCipherEncClosure, BlockCipherEncrypt, BlockModeDecrypt,
    BlockModeEncrypt, BlockSizeUser, InOut, Key, KeyInit, KeyIvInit, KeySizeUser,
    ParBlocksSizeUser, StreamCipher,
    block_padding::{NoPadding, Pkcs7},
    consts::{U1, U8, U16},
};
use core::fmt;
use serde::{Deserialize, Serialize};

type Aes192Gcm = AesGcm<aes::Aes192, U12>;

/// Standard 96-bit (12-byte) nonce length for AES-GCM.
pub const AES_GCM_NONCE_LEN: usize = 12;

/// Standard 128-bit (16-byte) authentication tag length for AES-GCM.
pub const AES_GCM_TAG_LEN: usize = 16;

/// Supported symmetric block cipher algorithms.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockCipherAlgorithm {
    /// AES with 128-bit (16-byte) key and 128-bit (16-byte) block.
    Aes128,
    /// AES with 192-bit (24-byte) key and 128-bit (16-byte) block.
    Aes192,
    /// AES with 256-bit (32-byte) key and 128-bit (16-byte) block.
    Aes256,
    /// Historical/educational single DES with 64-bit (8-byte) key (56-bit
    /// effective) and 64-bit (8-byte) block.
    Des,
    /// Historical/educational Double-DES (`E_{K2}(E_{K1}(P))`) with 128-bit
    /// (16-byte, `K1 || K2`) key and 64-bit (8-byte) block.
    DoubleDes,
}

impl BlockCipherAlgorithm {
    /// Required key length in bytes.
    pub const fn key_len(self) -> usize {
        match self {
            Self::Aes128 => 16,
            Self::Aes192 => 24,
            Self::Aes256 => 32,
            Self::Des => 8,
            Self::DoubleDes => 16,
        }
    }

    /// Block size in bytes.
    pub const fn block_len(self) -> usize {
        match self {
            Self::Aes128 | Self::Aes192 | Self::Aes256 => 16,
            Self::Des | Self::DoubleDes => 8,
        }
    }

    /// Returns `true` for historical/educational ciphers (`Des`, `DoubleDes`)
    /// that must not be used for production security.
    pub const fn is_educational(self) -> bool {
        matches!(self, Self::Des | Self::DoubleDes)
    }

    /// Human-readable algorithm name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Aes128 => "AES-128",
            Self::Aes192 => "AES-192",
            Self::Aes256 => "AES-256",
            Self::Des => "DES (educational)",
            Self::DoubleDes => "2DES (educational)",
        }
    }
}

/// Supported block cipher modes of operation.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockMode {
    /// Electronic Codebook mode (no IV).
    Ecb,
    /// Cipher Block Chaining mode (requires block-sized IV).
    Cbc,
    /// Propagating Cipher Block Chaining mode (requires block-sized IV).
    Pcbc,
    /// Counter mode using big-endian full-block counter (`Ctr128BE` for
    /// 16-byte blocks, `Ctr64BE` for 8-byte blocks; requires block-sized IV/counter).
    Ctr,
}

impl BlockMode {
    /// Returns `true` if this mode requires an explicit IV / initial counter.
    pub const fn requires_iv(self) -> bool {
        match self {
            Self::Ecb => false,
            Self::Cbc | Self::Pcbc | Self::Ctr => true,
        }
    }

    /// Returns `true` if this mode operates on padded blocks (`Ecb`, `Cbc`, `Pcbc`)
    /// rather than as a stream cipher (`Ctr`).
    pub const fn uses_padding(self) -> bool {
        match self {
            Self::Ecb | Self::Cbc | Self::Pcbc => true,
            Self::Ctr => false,
        }
    }
}

/// Padding strategy for block-oriented modes (`Ecb`, `Cbc`, `Pcbc`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaddingMode {
    /// No padding; input must be a non-empty exact multiple of the block size
    /// (for `Ecb`, `Cbc`, `Pcbc`). For `Ctr`, `PaddingMode::None` is required
    /// and arbitrary byte lengths (including empty) are accepted.
    None,
    /// Standard PKCS#7 padding (valid for `Ecb`, `Cbc`, `Pcbc`; rejected for `Ctr`).
    Pkcs7,
}

/// Supported AES-GCM authenticated encryption variants.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AesGcmAlgorithm {
    /// AES-128-GCM (16-byte key, 12-byte nonce, 16-byte tag).
    Aes128Gcm,
    /// AES-192-GCM (24-byte key, 12-byte nonce, 16-byte tag).
    Aes192Gcm,
    /// AES-256-GCM (32-byte key, 12-byte nonce, 16-byte tag).
    Aes256Gcm,
}

impl AesGcmAlgorithm {
    /// Required key length in bytes.
    pub const fn key_len(self) -> usize {
        match self {
            Self::Aes128Gcm => 16,
            Self::Aes192Gcm => 24,
            Self::Aes256Gcm => 32,
        }
    }

    /// Required nonce length in bytes (always 12).
    pub const fn nonce_len(self) -> usize {
        AES_GCM_NONCE_LEN
    }

    /// Authentication tag length in bytes (always 16).
    pub const fn tag_len(self) -> usize {
        AES_GCM_TAG_LEN
    }

    /// Human-readable algorithm name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Aes128Gcm => "AES-128-GCM",
            Self::Aes192Gcm => "AES-192-GCM",
            Self::Aes256Gcm => "AES-256-GCM",
        }
    }
}

/// Output of AES-GCM authenticated encryption.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AesGcmOutput {
    /// Encrypted payload (same byte length as plaintext).
    pub ciphertext: Vec<u8>,
    /// 128-bit (16-byte) authentication tag.
    pub tag: [u8; AES_GCM_TAG_LEN],
}

/// Explicit error type for all symmetric cryptography operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymmetricError {
    /// Key length does not match the selected algorithm.
    InvalidKeyLength {
        algorithm: &'static str,
        expected: usize,
        actual: usize,
    },
    /// Input block length does not match the cipher block size.
    InvalidBlockLength {
        algorithm: &'static str,
        expected: usize,
        actual: usize,
    },
    /// Mode requires an IV/counter, but `None` was provided.
    MissingIv { mode: BlockMode },
    /// Mode does not use an IV (`Ecb`), but `Some` was provided.
    UnexpectedIv { mode: BlockMode },
    /// Provided IV/counter length does not match the cipher block size.
    InvalidIvLength {
        algorithm: &'static str,
        mode: BlockMode,
        expected: usize,
        actual: usize,
    },
    /// Padding mode is incompatible with the chosen cipher mode (e.g. `Pkcs7` with `Ctr`).
    UnsupportedPadding {
        mode: BlockMode,
        padding: PaddingMode,
    },
    /// Input length is invalid for unpadded block-mode operation.
    InvalidInputLength {
        reason: &'static str,
        expected_multiple: usize,
        actual: usize,
    },
    /// PKCS#7 unpadding failed (malformed padding or wrong key/IV/ciphertext).
    PaddingError,
    /// AES-GCM nonce length is not 12 bytes.
    InvalidNonceLength { expected: usize, actual: usize },
    /// AES-GCM tag length is not 16 bytes.
    InvalidTagLength { expected: usize, actual: usize },
    /// AES-GCM authentication tag verification failed; no plaintext is returned.
    AuthenticationFailed,
}

impl fmt::Display for SymmetricError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKeyLength {
                algorithm,
                expected,
                actual,
            } => write!(
                f,
                "{algorithm}: invalid key length (expected {expected} bytes, got {actual})"
            ),
            Self::InvalidBlockLength {
                algorithm,
                expected,
                actual,
            } => write!(
                f,
                "{algorithm}: invalid block length (expected {expected} bytes, got {actual})"
            ),
            Self::MissingIv { mode } => {
                write!(f, "{mode:?} mode requires an explicit IV/counter")
            }
            Self::UnexpectedIv { mode } => {
                write!(f, "{mode:?} mode does not accept an IV")
            }
            Self::InvalidIvLength {
                algorithm,
                mode,
                expected,
                actual,
            } => write!(
                f,
                "{algorithm} ({mode:?}): invalid IV length (expected {expected} bytes, got {actual})"
            ),
            Self::UnsupportedPadding { mode, padding } => {
                write!(f, "{padding:?} padding is not supported for {mode:?} mode")
            }
            Self::InvalidInputLength {
                reason,
                expected_multiple,
                actual,
            } => write!(
                f,
                "invalid input length ({reason}; expected non-empty multiple of {expected_multiple} bytes, got {actual})"
            ),
            Self::PaddingError => write!(f, "invalid PKCS#7 padding"),
            Self::InvalidNonceLength { expected, actual } => {
                write!(f, "invalid AES-GCM nonce length (expected {expected} bytes, got {actual})")
            }
            Self::InvalidTagLength { expected, actual } => {
                write!(f, "invalid AES-GCM tag length (expected {expected} bytes, got {actual})")
            }
            Self::AuthenticationFailed => {
                write!(f, "AES-GCM authentication failed; ciphertext/tag/AAD rejected")
            }
        }
    }
}

impl std::error::Error for SymmetricError {}

/// Historical/educational Double-DES (2DES) block cipher:
/// `E(K1 || K2, P) = E_DES(K2, E_DES(K1, P))` and
/// `D(K1 || K2, C) = D_DES(K1, D_DES(K2, C))`.
#[derive(Clone)]
pub struct DoubleDes {
    d1: des::Des,
    d2: des::Des,
}

impl KeySizeUser for DoubleDes {
    type KeySize = U16;
}

impl KeyInit for DoubleDes {
    fn new(key: &Key<Self>) -> Self {
        let d1 = des::Des::new_from_slice(&key[0..8]).expect("8-byte K1 slice");
        let d2 = des::Des::new_from_slice(&key[8..16]).expect("8-byte K2 slice");
        Self { d1, d2 }
    }
}

impl BlockSizeUser for DoubleDes {
    type BlockSize = U8;
}

impl ParBlocksSizeUser for DoubleDes {
    type ParBlocksSize = U1;
}

impl BlockCipherEncrypt for DoubleDes {
    fn encrypt_with_backend(&self, f: impl BlockCipherEncClosure<BlockSize = Self::BlockSize>) {
        f.call(self);
    }
}

impl BlockCipherEncBackend for DoubleDes {
    fn encrypt_block(&self, mut block: InOut<'_, '_, Block<Self>>) {
        let mut buf = block.clone_in();
        BlockCipherEncrypt::encrypt_block(&self.d1, &mut buf);
        BlockCipherEncrypt::encrypt_block(&self.d2, &mut buf);
        block.get_out().copy_from_slice(&buf);
    }
}

impl BlockCipherDecrypt for DoubleDes {
    fn decrypt_with_backend(&self, f: impl BlockCipherDecClosure<BlockSize = Self::BlockSize>) {
        f.call(self);
    }
}

impl BlockCipherDecBackend for DoubleDes {
    fn decrypt_block(&self, mut block: InOut<'_, '_, Block<Self>>) {
        let mut buf = block.clone_in();
        BlockCipherDecrypt::decrypt_block(&self.d2, &mut buf);
        BlockCipherDecrypt::decrypt_block(&self.d1, &mut buf);
        block.get_out().copy_from_slice(&buf);
    }
}

impl fmt::Debug for DoubleDes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DoubleDes { ... }")
    }
}

impl AlgorithmName for DoubleDes {
    fn write_alg_name(f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DoubleDes")
    }
}

fn validate_key(alg: BlockCipherAlgorithm, key: &[u8]) -> Result<(), SymmetricError> {
    let expected = alg.key_len();
    if key.len() != expected {
        return Err(SymmetricError::InvalidKeyLength {
            algorithm: alg.name(),
            expected,
            actual: key.len(),
        });
    }
    Ok(())
}

fn validate_block(alg: BlockCipherAlgorithm, block: &[u8]) -> Result<(), SymmetricError> {
    let expected = alg.block_len();
    if block.len() != expected {
        return Err(SymmetricError::InvalidBlockLength {
            algorithm: alg.name(),
            expected,
            actual: block.len(),
        });
    }
    Ok(())
}

fn validate_iv<'a>(
    alg: BlockCipherAlgorithm,
    mode: BlockMode,
    iv: Option<&'a [u8]>,
) -> Result<Option<&'a [u8]>, SymmetricError> {
    match (mode.requires_iv(), iv) {
        (false, Some(_)) => Err(SymmetricError::UnexpectedIv { mode }),
        (false, None) => Ok(None),
        (true, None) => Err(SymmetricError::MissingIv { mode }),
        (true, Some(bytes)) => {
            let expected = alg.block_len();
            if bytes.len() != expected {
                return Err(SymmetricError::InvalidIvLength {
                    algorithm: alg.name(),
                    mode,
                    expected,
                    actual: bytes.len(),
                });
            }
            Ok(Some(bytes))
        }
    }
}

/// Encrypt a single block (`16` bytes for AES, `8` bytes for DES/2DES).
pub fn encrypt_block(
    alg: BlockCipherAlgorithm,
    key: &[u8],
    block: &[u8],
) -> Result<Vec<u8>, SymmetricError> {
    validate_key(alg, key)?;
    validate_block(alg, block)?;

    match alg {
        BlockCipherAlgorithm::Aes128 => {
            let mut out: [u8; 16] = block.try_into().expect("validated block len");
            let cipher = aes::Aes128::new_from_slice(key).expect("validated key len");
            cipher.encrypt_block((&mut out).into());
            Ok(out.to_vec())
        }
        BlockCipherAlgorithm::Aes192 => {
            let mut out: [u8; 16] = block.try_into().expect("validated block len");
            let cipher = aes::Aes192::new_from_slice(key).expect("validated key len");
            cipher.encrypt_block((&mut out).into());
            Ok(out.to_vec())
        }
        BlockCipherAlgorithm::Aes256 => {
            let mut out: [u8; 16] = block.try_into().expect("validated block len");
            let cipher = aes::Aes256::new_from_slice(key).expect("validated key len");
            cipher.encrypt_block((&mut out).into());
            Ok(out.to_vec())
        }
        BlockCipherAlgorithm::Des => {
            let mut out: [u8; 8] = block.try_into().expect("validated block len");
            let cipher = des::Des::new_from_slice(key).expect("validated key len");
            BlockCipherEncrypt::encrypt_block(&cipher, (&mut out).into());
            Ok(out.to_vec())
        }
        BlockCipherAlgorithm::DoubleDes => {
            let mut out: [u8; 8] = block.try_into().expect("validated block len");
            let cipher = DoubleDes::new_from_slice(key).expect("validated key len");
            BlockCipherEncrypt::encrypt_block(&cipher, (&mut out).into());
            Ok(out.to_vec())
        }
    }
}

/// Decrypt a single block (`16` bytes for AES, `8` bytes for DES/2DES).
pub fn decrypt_block(
    alg: BlockCipherAlgorithm,
    key: &[u8],
    block: &[u8],
) -> Result<Vec<u8>, SymmetricError> {
    validate_key(alg, key)?;
    validate_block(alg, block)?;

    match alg {
        BlockCipherAlgorithm::Aes128 => {
            let mut out: [u8; 16] = block.try_into().expect("validated block len");
            let cipher = aes::Aes128::new_from_slice(key).expect("validated key len");
            cipher.decrypt_block((&mut out).into());
            Ok(out.to_vec())
        }
        BlockCipherAlgorithm::Aes192 => {
            let mut out: [u8; 16] = block.try_into().expect("validated block len");
            let cipher = aes::Aes192::new_from_slice(key).expect("validated key len");
            cipher.decrypt_block((&mut out).into());
            Ok(out.to_vec())
        }
        BlockCipherAlgorithm::Aes256 => {
            let mut out: [u8; 16] = block.try_into().expect("validated key len");
            let cipher = aes::Aes256::new_from_slice(key).expect("validated key len");
            cipher.decrypt_block((&mut out).into());
            Ok(out.to_vec())
        }
        BlockCipherAlgorithm::Des => {
            let mut out: [u8; 8] = block.try_into().expect("validated block len");
            let cipher = des::Des::new_from_slice(key).expect("validated key len");
            BlockCipherDecrypt::decrypt_block(&cipher, (&mut out).into());
            Ok(out.to_vec())
        }
        BlockCipherAlgorithm::DoubleDes => {
            let mut out: [u8; 8] = block.try_into().expect("validated block len");
            let cipher = DoubleDes::new_from_slice(key).expect("validated key len");
            BlockCipherDecrypt::decrypt_block(&cipher, (&mut out).into());
            Ok(out.to_vec())
        }
    }
}

fn encrypt_with_padding<E: BlockModeEncrypt>(
    enc: E,
    padding: PaddingMode,
    block_len: usize,
    plaintext: &[u8],
) -> Result<Vec<u8>, SymmetricError> {
    match padding {
        PaddingMode::None => {
            if plaintext.is_empty() || plaintext.len() % block_len != 0 {
                return Err(SymmetricError::InvalidInputLength {
                    reason: "unpadded block mode requires non-empty block-aligned input",
                    expected_multiple: block_len,
                    actual: plaintext.len(),
                });
            }
            Ok(enc.encrypt_padded_vec::<NoPadding>(plaintext))
        }
        PaddingMode::Pkcs7 => Ok(enc.encrypt_padded_vec::<Pkcs7>(plaintext)),
    }
}

fn decrypt_with_padding<D: BlockModeDecrypt>(
    dec: D,
    padding: PaddingMode,
    block_len: usize,
    ciphertext: &[u8],
) -> Result<Vec<u8>, SymmetricError> {
    if ciphertext.is_empty() || ciphertext.len() % block_len != 0 {
        return Err(SymmetricError::InvalidInputLength {
            reason: "block mode ciphertext must be non-empty and block-aligned",
            expected_multiple: block_len,
            actual: ciphertext.len(),
        });
    }
    match padding {
        PaddingMode::None => dec.decrypt_padded_vec::<NoPadding>(ciphertext).map_err(|_| {
            SymmetricError::InvalidInputLength {
                reason: "unpadded block mode decryption failed",
                expected_multiple: block_len,
                actual: ciphertext.len(),
            }
        }),
        PaddingMode::Pkcs7 => dec
            .decrypt_padded_vec::<Pkcs7>(ciphertext)
            .map_err(|_| SymmetricError::PaddingError),
    }
}

/// Encrypt `plaintext` using the specified cipher, mode (`Ecb`, `Cbc`, `Pcbc`, `Ctr`),
/// and padding strategy (`None`, `Pkcs7`).
pub fn encrypt_mode(
    alg: BlockCipherAlgorithm,
    mode: BlockMode,
    padding: PaddingMode,
    key: &[u8],
    iv: Option<&[u8]>,
    plaintext: &[u8],
) -> Result<Vec<u8>, SymmetricError> {
    validate_key(alg, key)?;
    let iv = validate_iv(alg, mode, iv)?;
    let block_len = alg.block_len();

    if mode == BlockMode::Ctr {
        if padding != PaddingMode::None {
            return Err(SymmetricError::UnsupportedPadding { mode, padding });
        }
        let iv = iv.expect("CTR requires IV");
        let mut buf = plaintext.to_vec();
        match alg {
            BlockCipherAlgorithm::Aes128 => {
                ctr::Ctr128BE::<aes::Aes128>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
            BlockCipherAlgorithm::Aes192 => {
                ctr::Ctr128BE::<aes::Aes192>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
            BlockCipherAlgorithm::Aes256 => {
                ctr::Ctr128BE::<aes::Aes256>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
            BlockCipherAlgorithm::Des => {
                ctr::Ctr64BE::<des::Des>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
            BlockCipherAlgorithm::DoubleDes => {
                ctr::Ctr64BE::<DoubleDes>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
        }
        return Ok(buf);
    }

    match (alg, mode) {
        (BlockCipherAlgorithm::Aes128, BlockMode::Ecb) => {
            let enc = ecb::Encryptor::<aes::Aes128>::new_from_slice(key).expect("validated key");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Aes192, BlockMode::Ecb) => {
            let enc = ecb::Encryptor::<aes::Aes192>::new_from_slice(key).expect("validated key");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Aes256, BlockMode::Ecb) => {
            let enc = ecb::Encryptor::<aes::Aes256>::new_from_slice(key).expect("validated key");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Des, BlockMode::Ecb) => {
            let enc = ecb::Encryptor::<des::Des>::new_from_slice(key).expect("validated key");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::DoubleDes, BlockMode::Ecb) => {
            let enc = ecb::Encryptor::<DoubleDes>::new_from_slice(key).expect("validated key");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }

        (BlockCipherAlgorithm::Aes128, BlockMode::Cbc) => {
            let enc = cbc::Encryptor::<aes::Aes128>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Aes192, BlockMode::Cbc) => {
            let enc = cbc::Encryptor::<aes::Aes192>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Aes256, BlockMode::Cbc) => {
            let enc = cbc::Encryptor::<aes::Aes256>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Des, BlockMode::Cbc) => {
            let enc = cbc::Encryptor::<des::Des>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::DoubleDes, BlockMode::Cbc) => {
            let enc = cbc::Encryptor::<DoubleDes>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }

        (BlockCipherAlgorithm::Aes128, BlockMode::Pcbc) => {
            let enc = pcbc::Encryptor::<aes::Aes128>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Aes192, BlockMode::Pcbc) => {
            let enc = pcbc::Encryptor::<aes::Aes192>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Aes256, BlockMode::Pcbc) => {
            let enc = pcbc::Encryptor::<aes::Aes256>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::Des, BlockMode::Pcbc) => {
            let enc = pcbc::Encryptor::<des::Des>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }
        (BlockCipherAlgorithm::DoubleDes, BlockMode::Pcbc) => {
            let enc = pcbc::Encryptor::<DoubleDes>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            encrypt_with_padding(enc, padding, block_len, plaintext)
        }

        (_, BlockMode::Ctr) => unreachable!("handled above"),
    }
}

/// Decrypt `ciphertext` using the specified cipher, mode (`Ecb`, `Cbc`, `Pcbc`, `Ctr`),
/// and padding strategy (`None`, `Pkcs7`).
pub fn decrypt_mode(
    alg: BlockCipherAlgorithm,
    mode: BlockMode,
    padding: PaddingMode,
    key: &[u8],
    iv: Option<&[u8]>,
    ciphertext: &[u8],
) -> Result<Vec<u8>, SymmetricError> {
    validate_key(alg, key)?;
    let iv = validate_iv(alg, mode, iv)?;
    let block_len = alg.block_len();

    if mode == BlockMode::Ctr {
        if padding != PaddingMode::None {
            return Err(SymmetricError::UnsupportedPadding { mode, padding });
        }
        let iv = iv.expect("CTR requires IV");
        let mut buf = ciphertext.to_vec();
        match alg {
            BlockCipherAlgorithm::Aes128 => {
                ctr::Ctr128BE::<aes::Aes128>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
            BlockCipherAlgorithm::Aes192 => {
                ctr::Ctr128BE::<aes::Aes192>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
            BlockCipherAlgorithm::Aes256 => {
                ctr::Ctr128BE::<aes::Aes256>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
            BlockCipherAlgorithm::Des => {
                ctr::Ctr64BE::<des::Des>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
            BlockCipherAlgorithm::DoubleDes => {
                ctr::Ctr64BE::<DoubleDes>::new_from_slices(key, iv)
                    .expect("validated key/iv")
                    .apply_keystream(&mut buf);
            }
        }
        return Ok(buf);
    }

    match (alg, mode) {
        (BlockCipherAlgorithm::Aes128, BlockMode::Ecb) => {
            let dec = ecb::Decryptor::<aes::Aes128>::new_from_slice(key).expect("validated key");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Aes192, BlockMode::Ecb) => {
            let dec = ecb::Decryptor::<aes::Aes192>::new_from_slice(key).expect("validated key");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Aes256, BlockMode::Ecb) => {
            let dec = ecb::Decryptor::<aes::Aes256>::new_from_slice(key).expect("validated key");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Des, BlockMode::Ecb) => {
            let dec = ecb::Decryptor::<des::Des>::new_from_slice(key).expect("validated key");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::DoubleDes, BlockMode::Ecb) => {
            let dec = ecb::Decryptor::<DoubleDes>::new_from_slice(key).expect("validated key");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }

        (BlockCipherAlgorithm::Aes128, BlockMode::Cbc) => {
            let dec = cbc::Decryptor::<aes::Aes128>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Aes192, BlockMode::Cbc) => {
            let dec = cbc::Decryptor::<aes::Aes192>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Aes256, BlockMode::Cbc) => {
            let dec = cbc::Decryptor::<aes::Aes256>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Des, BlockMode::Cbc) => {
            let dec = cbc::Decryptor::<des::Des>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::DoubleDes, BlockMode::Cbc) => {
            let dec = cbc::Decryptor::<DoubleDes>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }

        (BlockCipherAlgorithm::Aes128, BlockMode::Pcbc) => {
            let dec = pcbc::Decryptor::<aes::Aes128>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Aes192, BlockMode::Pcbc) => {
            let dec = pcbc::Decryptor::<aes::Aes192>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Aes256, BlockMode::Pcbc) => {
            let dec = pcbc::Decryptor::<aes::Aes256>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::Des, BlockMode::Pcbc) => {
            let dec = pcbc::Decryptor::<des::Des>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }
        (BlockCipherAlgorithm::DoubleDes, BlockMode::Pcbc) => {
            let dec = pcbc::Decryptor::<DoubleDes>::new_from_slices(key, iv.unwrap())
                .expect("validated key/iv");
            decrypt_with_padding(dec, padding, block_len, ciphertext)
        }

        (_, BlockMode::Ctr) => unreachable!("handled above"),
    }
}

/// Authenticated encryption using AES-GCM with explicit key, 12-byte nonce, and AAD.
/// Returns ciphertext and detached 16-byte authentication tag.
pub fn aes_gcm_encrypt(
    alg: AesGcmAlgorithm,
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<AesGcmOutput, SymmetricError> {
    let expected_key = alg.key_len();
    if key.len() != expected_key {
        return Err(SymmetricError::InvalidKeyLength {
            algorithm: alg.name(),
            expected: expected_key,
            actual: key.len(),
        });
    }
    if nonce.len() != AES_GCM_NONCE_LEN {
        return Err(SymmetricError::InvalidNonceLength {
            expected: AES_GCM_NONCE_LEN,
            actual: nonce.len(),
        });
    }

    let mut buf = plaintext.to_vec();
    let tag_bytes: [u8; AES_GCM_TAG_LEN] = match alg {
        AesGcmAlgorithm::Aes128Gcm => {
            let cipher = Aes128Gcm::new_from_slice(key).expect("validated key len");
            let nonce = Nonce::<Aes128Gcm>::try_from(nonce).expect("validated nonce len");
            let tag = cipher
                .encrypt_inout_detached(&nonce, aad, buf.as_mut_slice().into())
                .map_err(|_| SymmetricError::AuthenticationFailed)?;
            tag.into()
        }
        AesGcmAlgorithm::Aes192Gcm => {
            let cipher = Aes192Gcm::new_from_slice(key).expect("validated key len");
            let nonce = Nonce::<Aes192Gcm>::try_from(nonce).expect("validated nonce len");
            let tag = cipher
                .encrypt_inout_detached(&nonce, aad, buf.as_mut_slice().into())
                .map_err(|_| SymmetricError::AuthenticationFailed)?;
            tag.into()
        }
        AesGcmAlgorithm::Aes256Gcm => {
            let cipher = Aes256Gcm::new_from_slice(key).expect("validated key len");
            let nonce = Nonce::<Aes256Gcm>::try_from(nonce).expect("validated nonce len");
            let tag = cipher
                .encrypt_inout_detached(&nonce, aad, buf.as_mut_slice().into())
                .map_err(|_| SymmetricError::AuthenticationFailed)?;
            tag.into()
        }
    };

    Ok(AesGcmOutput {
        ciphertext: buf,
        tag: tag_bytes,
    })
}

/// Authenticated decryption using AES-GCM with explicit key, 12-byte nonce, AAD,
/// ciphertext, and 16-byte authentication tag.
///
/// On authentication failure, returns `Err(SymmetricError::AuthenticationFailed)`
/// and never returns any plaintext bytes.
pub fn aes_gcm_decrypt(
    alg: AesGcmAlgorithm,
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8],
) -> Result<Vec<u8>, SymmetricError> {
    let expected_key = alg.key_len();
    if key.len() != expected_key {
        return Err(SymmetricError::InvalidKeyLength {
            algorithm: alg.name(),
            expected: expected_key,
            actual: key.len(),
        });
    }
    if nonce.len() != AES_GCM_NONCE_LEN {
        return Err(SymmetricError::InvalidNonceLength {
            expected: AES_GCM_NONCE_LEN,
            actual: nonce.len(),
        });
    }
    if tag.len() != AES_GCM_TAG_LEN {
        return Err(SymmetricError::InvalidTagLength {
            expected: AES_GCM_TAG_LEN,
            actual: tag.len(),
        });
    }

    let mut buf = ciphertext.to_vec();
    let res = match alg {
        AesGcmAlgorithm::Aes128Gcm => {
            let cipher = Aes128Gcm::new_from_slice(key).expect("validated key len");
            let nonce = Nonce::<Aes128Gcm>::try_from(nonce).expect("validated nonce len");
            let tag = Tag::<Aes128Gcm>::try_from(tag).expect("validated tag len");
            cipher.decrypt_inout_detached(&nonce, aad, buf.as_mut_slice().into(), &tag)
        }
        AesGcmAlgorithm::Aes192Gcm => {
            let cipher = Aes192Gcm::new_from_slice(key).expect("validated key len");
            let nonce = Nonce::<Aes192Gcm>::try_from(nonce).expect("validated nonce len");
            let tag = Tag::<Aes192Gcm>::try_from(tag).expect("validated tag len");
            cipher.decrypt_inout_detached(&nonce, aad, buf.as_mut_slice().into(), &tag)
        }
        AesGcmAlgorithm::Aes256Gcm => {
            let cipher = Aes256Gcm::new_from_slice(key).expect("validated key len");
            let nonce = Nonce::<Aes256Gcm>::try_from(nonce).expect("validated nonce len");
            let tag = Tag::<Aes256Gcm>::try_from(tag).expect("validated tag len");
            cipher.decrypt_inout_detached(&nonce, aad, buf.as_mut_slice().into(), &tag)
        }
    };

    match res {
        Ok(()) => Ok(buf),
        Err(_) => {
            buf.fill(0);
            Err(SymmetricError::AuthenticationFailed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_to_bytes(s: &str) -> Vec<u8> {
        let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(clean.len() % 2 == 0, "odd hex length");
        (0..clean.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).expect("valid hex"))
            .collect()
    }

    #[test]
    fn test_metadata_and_educational_flags() {
        assert_eq!(BlockCipherAlgorithm::Aes128.key_len(), 16);
        assert_eq!(BlockCipherAlgorithm::Aes128.block_len(), 16);
        assert!(!BlockCipherAlgorithm::Aes128.is_educational());

        assert_eq!(BlockCipherAlgorithm::Aes192.key_len(), 24);
        assert_eq!(BlockCipherAlgorithm::Aes192.block_len(), 16);
        assert!(!BlockCipherAlgorithm::Aes192.is_educational());

        assert_eq!(BlockCipherAlgorithm::Aes256.key_len(), 32);
        assert_eq!(BlockCipherAlgorithm::Aes256.block_len(), 16);
        assert!(!BlockCipherAlgorithm::Aes256.is_educational());

        assert_eq!(BlockCipherAlgorithm::Des.key_len(), 8);
        assert_eq!(BlockCipherAlgorithm::Des.block_len(), 8);
        assert!(BlockCipherAlgorithm::Des.is_educational());

        assert_eq!(BlockCipherAlgorithm::DoubleDes.key_len(), 16);
        assert_eq!(BlockCipherAlgorithm::DoubleDes.block_len(), 8);
        assert!(BlockCipherAlgorithm::DoubleDes.is_educational());
    }

    #[test]
    fn test_aes_fips_197_block_kats() {
        // FIPS 197 Appendix B (AES-128)
        let k = hex_to_bytes("2b7e151628aed2a6abf7158809cf4f3c");
        let pt = hex_to_bytes("3243f6a8885a308d313198a2e0370734");
        let ct = hex_to_bytes("3925841d02dc09fbdc118597196a0b32");
        assert_eq!(encrypt_block(BlockCipherAlgorithm::Aes128, &k, &pt).unwrap(), ct);
        assert_eq!(decrypt_block(BlockCipherAlgorithm::Aes128, &k, &ct).unwrap(), pt);

        // FIPS 197 Appendix C.1 (AES-128)
        let k128 = hex_to_bytes("000102030405060708090a0b0c0d0e0f");
        let pt_c = hex_to_bytes("00112233445566778899aabbccddeeff");
        let ct128 = hex_to_bytes("69c4e0d86a7b0430d8cdb78070b4c55a");
        assert_eq!(encrypt_block(BlockCipherAlgorithm::Aes128, &k128, &pt_c).unwrap(), ct128);
        assert_eq!(decrypt_block(BlockCipherAlgorithm::Aes128, &k128, &ct128).unwrap(), pt_c);

        // FIPS 197 Appendix C.2 (AES-192)
        let k192 = hex_to_bytes("000102030405060708090a0b0c0d0e0f1011121314151617");
        let ct192 = hex_to_bytes("dda97ca4864cdfe06eaf70a0ec0d7191");
        assert_eq!(encrypt_block(BlockCipherAlgorithm::Aes192, &k192, &pt_c).unwrap(), ct192);
        assert_eq!(decrypt_block(BlockCipherAlgorithm::Aes192, &k192, &ct192).unwrap(), pt_c);

        // FIPS 197 Appendix C.3 (AES-256)
        let k256 = hex_to_bytes("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
        let ct256 = hex_to_bytes("8ea2b7ca516745bfeafc49904b496089");
        assert_eq!(encrypt_block(BlockCipherAlgorithm::Aes256, &k256, &pt_c).unwrap(), ct256);
        assert_eq!(decrypt_block(BlockCipherAlgorithm::Aes256, &k256, &ct256).unwrap(), pt_c);
    }

    #[test]
    fn test_des_and_double_des_block_kats() {
        // Classic NBS/FIPS 46-3 DES KAT: "Now is t"
        let k1 = hex_to_bytes("0123456789ABCDEF");
        let pt = hex_to_bytes("4E6F772069732074");
        let ct = hex_to_bytes("3FA40E8A984D4815");
        assert_eq!(encrypt_block(BlockCipherAlgorithm::Des, &k1, &pt).unwrap(), ct);
        assert_eq!(decrypt_block(BlockCipherAlgorithm::Des, &k1, &ct).unwrap(), pt);

        // All-zero DES KAT
        let kz = [0u8; 8];
        let ptz = [0u8; 8];
        let ctz = hex_to_bytes("8CA64DE9C1B123A7");
        assert_eq!(encrypt_block(BlockCipherAlgorithm::Des, &kz, &ptz).unwrap(), ctz);
        assert_eq!(decrypt_block(BlockCipherAlgorithm::Des, &kz, &ctz).unwrap(), ptz);

        // Double-DES KAT: E_{K2}(E_{K1}(pt))
        let k2 = hex_to_bytes("FEDCBA9876543210");
        let mut k12 = Vec::new();
        k12.extend_from_slice(&k1);
        k12.extend_from_slice(&k2);

        let mid = encrypt_block(BlockCipherAlgorithm::Des, &k1, &pt).unwrap();
        let expected_2des = encrypt_block(BlockCipherAlgorithm::Des, &k2, &mid).unwrap();
        let actual_2des = encrypt_block(BlockCipherAlgorithm::DoubleDes, &k12, &pt).unwrap();
        assert_eq!(actual_2des, expected_2des);
        assert_ne!(actual_2des, ct);
        assert_eq!(
            decrypt_block(BlockCipherAlgorithm::DoubleDes, &k12, &actual_2des).unwrap(),
            pt
        );
    }

    #[test]
    fn test_nist_sp_800_38a_ecb_cbc_ctr_kats() {
        let key = hex_to_bytes("2b7e151628aed2a6abf7158809cf4f3c");
        let pt = hex_to_bytes(
            "6bc1bee22e409f96e93d7e117393172a             ae2d8a571e03ac9c9eb76fac45af8e51             30c81c46a35ce411e5fbc1191a0a52ef             f69f2445df4f9b17ad2b417be66c3710",
        );

        // SP 800-38A F.1.1 (AES-128-ECB)
        let ecb_ct = hex_to_bytes(
            "3ad77bb40d7a3660a89ecaf32466ef97             f5d3d58503b9699de785895a96fdbaaf             43b1cd7f598ece23881b00e3ed030688             7b0c785e27e8ad3f8223207104725dd4",
        );
        assert_eq!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Ecb,
                PaddingMode::None,
                &key,
                None,
                &pt
            )
            .unwrap(),
            ecb_ct
        );
        assert_eq!(
            decrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Ecb,
                PaddingMode::None,
                &key,
                None,
                &ecb_ct
            )
            .unwrap(),
            pt
        );

        // SP 800-38A F.2.1 (AES-128-CBC)
        let cbc_iv = hex_to_bytes("000102030405060708090a0b0c0d0e0f");
        let cbc_ct = hex_to_bytes(
            "7649abac8119b246cee98e9b12e9197d             5086cb9b507219ee95db113a917678b2             73bed6b8e3c1743b7116e69e22229516             3ff1caa1681fac09120eca307586e1a7",
        );
        assert_eq!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Cbc,
                PaddingMode::None,
                &key,
                Some(&cbc_iv),
                &pt
            )
            .unwrap(),
            cbc_ct
        );
        assert_eq!(
            decrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Cbc,
                PaddingMode::None,
                &key,
                Some(&cbc_iv),
                &cbc_ct
            )
            .unwrap(),
            pt
        );

        // SP 800-38A F.5.1 (AES-128-CTR)
        let ctr_iv = hex_to_bytes("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff");
        let ctr_ct = hex_to_bytes(
            "874d6191b620e3261bef6864990db6ce             9806f66b7970fdff8617187bb9fffdff             5ae4df3edbd5d35e5b4f09020db03eab             1e031dda2fbe03d1792170a0f3009cee",
        );
        assert_eq!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Ctr,
                PaddingMode::None,
                &key,
                Some(&ctr_iv),
                &pt
            )
            .unwrap(),
            ctr_ct
        );
        assert_eq!(
            decrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Ctr,
                PaddingMode::None,
                &key,
                Some(&ctr_iv),
                &ctr_ct
            )
            .unwrap(),
            pt
        );
    }

    #[test]
    fn test_pcbc_kat_and_roundtrips() {
        let key = [0x42u8; 16];
        let iv = [0x24u8; 16];
        let pt = b"hello world! this is my plaintext.";
        let expected_ct = hex_to_bytes(
            "c7fe247ef97b21f07cbdd26cb5d346bf             ab13156d0b2f05f91c4837db5157bad5             62cb0b6fa7816e254a2fc8d852fb4315",
        );
        let ct = encrypt_mode(
            BlockCipherAlgorithm::Aes128,
            BlockMode::Pcbc,
            PaddingMode::Pkcs7,
            &key,
            Some(&iv),
            pt,
        )
        .unwrap();
        assert_eq!(ct, expected_ct);

        let dec = decrypt_mode(
            BlockCipherAlgorithm::Aes128,
            BlockMode::Pcbc,
            PaddingMode::Pkcs7,
            &key,
            Some(&iv),
            &ct,
        )
        .unwrap();
        assert_eq!(dec, pt);
    }

    #[test]
    fn test_des_and_2des_modes_roundtrip() {
        let des_key = hex_to_bytes("0123456789ABCDEF");
        let two_des_key = hex_to_bytes("0123456789ABCDEFFEDCBA9876543210");
        let iv8 = hex_to_bytes("1122334455667788");
        let msg = b"Circuit Sandbox!";
        let odd_msg = b"Short msg";

        for alg in [BlockCipherAlgorithm::Des, BlockCipherAlgorithm::DoubleDes] {
            let key = if alg == BlockCipherAlgorithm::Des {
                &des_key
            } else {
                &two_des_key
            };

            for mode in [BlockMode::Ecb, BlockMode::Cbc, BlockMode::Pcbc] {
                let iv_opt = if mode.requires_iv() {
                    Some(iv8.as_slice())
                } else {
                    None
                };

                let ct_unpadded =
                    encrypt_mode(alg, mode, PaddingMode::None, key, iv_opt, msg).unwrap();
                let pt_unpadded =
                    decrypt_mode(alg, mode, PaddingMode::None, key, iv_opt, &ct_unpadded).unwrap();
                assert_eq!(pt_unpadded, msg);

                let ct_padded =
                    encrypt_mode(alg, mode, PaddingMode::Pkcs7, key, iv_opt, odd_msg).unwrap();
                let pt_padded =
                    decrypt_mode(alg, mode, PaddingMode::Pkcs7, key, iv_opt, &ct_padded).unwrap();
                assert_eq!(pt_padded, odd_msg);
            }

            let ctr_ct = encrypt_mode(
                alg,
                BlockMode::Ctr,
                PaddingMode::None,
                key,
                Some(&iv8),
                odd_msg,
            )
            .unwrap();
            let ctr_pt = decrypt_mode(
                alg,
                BlockMode::Ctr,
                PaddingMode::None,
                key,
                Some(&iv8),
                &ctr_ct,
            )
            .unwrap();
            assert_eq!(ctr_pt, odd_msg);
        }
    }

    #[test]
    fn test_aes_gcm_kats_and_auth_failure() {
        // NIST SP 800-38D / GCM Test Case 2 (AES-128-GCM, empty AAD)
        let key128 = [0u8; 16];
        let nonce = [0u8; 12];
        let pt128 = [0u8; 16];
        let expected_ct128 = hex_to_bytes("0388dace60b6a392f328c2b971b2fe78");
        let expected_tag128 = hex_to_bytes("ab6e47d42cec13bdf53a67b21257bddf");

        let out = aes_gcm_encrypt(AesGcmAlgorithm::Aes128Gcm, &key128, &nonce, b"", &pt128).unwrap();
        assert_eq!(out.ciphertext, expected_ct128);
        assert_eq!(out.tag.as_slice(), expected_tag128.as_slice());

        let dec = aes_gcm_decrypt(
            AesGcmAlgorithm::Aes128Gcm,
            &key128,
            &nonce,
            b"",
            &out.ciphertext,
            &out.tag,
        )
        .unwrap();
        assert_eq!(dec, pt128);

        // NIST GCM Test Case 16 (AES-256-GCM with AAD)
        let key256 = hex_to_bytes("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308");
        let nonce256 = hex_to_bytes("cafebabefacedbaddecaf888");
        let aad256 = hex_to_bytes("feedfacedeadbeeffeedfacedeadbeefabaddad2");
        let pt256 = hex_to_bytes(
            "d9313225f88406e5a55909c5aff5269a             86a7a9531534f7da2e4c303d8a318a72             1c3c0c95956809532fcf0e2449a6b525             b16aedf5aa0de657ba637b39",
        );
        let expected_ct256 = hex_to_bytes(
            "522dc1f099567d07f47f37a32a84427d             643a8cdcbfe5c0c97598a2bd2555d1aa             8cb08e48590dbb3da7b08b1056828838             c5f61e6393ba7a0abcc9f662",
        );
        let expected_tag256 = hex_to_bytes("76fc6ece0f4e1768cddf8853bb2d551b");

        let out256 = aes_gcm_encrypt(
            AesGcmAlgorithm::Aes256Gcm,
            &key256,
            &nonce256,
            &aad256,
            &pt256,
        )
        .unwrap();
        assert_eq!(out256.ciphertext, expected_ct256);
        assert_eq!(out256.tag.as_slice(), expected_tag256.as_slice());

        // AES-192-GCM round-trip
        let key192 = [0x11u8; 24];
        let out192 = aes_gcm_encrypt(
            AesGcmAlgorithm::Aes192Gcm,
            &key192,
            &nonce,
            b"header",
            b"secret payload",
        )
        .unwrap();
        assert_eq!(
            aes_gcm_decrypt(
                AesGcmAlgorithm::Aes192Gcm,
                &key192,
                &nonce,
                b"header",
                &out192.ciphertext,
                &out192.tag,
            )
            .unwrap(),
            b"secret payload"
        );

        // Tamper ciphertext, tag, AAD -> AuthenticationFailed (no plaintext)
        let mut bad_ct = out256.ciphertext.clone();
        bad_ct[0] ^= 0x01;
        assert_eq!(
            aes_gcm_decrypt(
                AesGcmAlgorithm::Aes256Gcm,
                &key256,
                &nonce256,
                &aad256,
                &bad_ct,
                &out256.tag,
            ),
            Err(SymmetricError::AuthenticationFailed)
        );

        let mut bad_tag = out256.tag;
        bad_tag[15] ^= 0x80;
        assert_eq!(
            aes_gcm_decrypt(
                AesGcmAlgorithm::Aes256Gcm,
                &key256,
                &nonce256,
                &aad256,
                &out256.ciphertext,
                &bad_tag,
            ),
            Err(SymmetricError::AuthenticationFailed)
        );

        assert_eq!(
            aes_gcm_decrypt(
                AesGcmAlgorithm::Aes256Gcm,
                &key256,
                &nonce256,
                b"tampered aad",
                &out256.ciphertext,
                &out256.tag,
            ),
            Err(SymmetricError::AuthenticationFailed)
        );
    }

    #[test]
    fn test_explicit_error_validation() {
        // Key / block size mismatches
        assert!(matches!(
            encrypt_block(BlockCipherAlgorithm::Aes128, &[0u8; 15], &[0u8; 16]),
            Err(SymmetricError::InvalidKeyLength { expected: 16, actual: 15, .. })
        ));
        assert!(matches!(
            encrypt_block(BlockCipherAlgorithm::Des, &[0u8; 8], &[0u8; 16]),
            Err(SymmetricError::InvalidBlockLength { expected: 8, actual: 16, .. })
        ));

        // IV rules
        assert_eq!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Ecb,
                PaddingMode::None,
                &[0u8; 16],
                Some(&[0u8; 16]),
                &[0u8; 16],
            ),
            Err(SymmetricError::UnexpectedIv { mode: BlockMode::Ecb })
        );
        assert_eq!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Cbc,
                PaddingMode::None,
                &[0u8; 16],
                None,
                &[0u8; 16],
            ),
            Err(SymmetricError::MissingIv { mode: BlockMode::Cbc })
        );
        assert!(matches!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Cbc,
                PaddingMode::None,
                &[0u8; 16],
                Some(&[0u8; 8]),
                &[0u8; 16],
            ),
            Err(SymmetricError::InvalidIvLength { expected: 16, actual: 8, .. })
        ));

        // Padding rules
        assert_eq!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Ctr,
                PaddingMode::Pkcs7,
                &[0u8; 16],
                Some(&[0u8; 16]),
                b"hello",
            ),
            Err(SymmetricError::UnsupportedPadding {
                mode: BlockMode::Ctr,
                padding: PaddingMode::Pkcs7
            })
        );
        assert!(matches!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Cbc,
                PaddingMode::None,
                &[0u8; 16],
                Some(&[0u8; 16]),
                b"not16bytes",
            ),
            Err(SymmetricError::InvalidInputLength { expected_multiple: 16, actual: 10, .. })
        ));
        assert!(matches!(
            encrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Ecb,
                PaddingMode::None,
                &[0u8; 16],
                None,
                b"",
            ),
            Err(SymmetricError::InvalidInputLength { expected_multiple: 16, actual: 0, .. })
        ));

        // Invalid PKCS#7 padding on decrypt
        let ct = encrypt_mode(
            BlockCipherAlgorithm::Aes128,
            BlockMode::Cbc,
            PaddingMode::None,
            &[0u8; 16],
            Some(&[0u8; 16]),
            &[0u8; 16],
        )
        .unwrap();
        assert_eq!(
            decrypt_mode(
                BlockCipherAlgorithm::Aes128,
                BlockMode::Cbc,
                PaddingMode::Pkcs7,
                &[0u8; 16],
                Some(&[0u8; 16]),
                &ct,
            ),
            Err(SymmetricError::PaddingError)
        );

        // AES-GCM nonce / tag length errors
        assert_eq!(
            aes_gcm_encrypt(AesGcmAlgorithm::Aes128Gcm, &[0u8; 16], &[0u8; 11], b"", b"hi"),
            Err(SymmetricError::InvalidNonceLength { expected: 12, actual: 11 })
        );
        assert_eq!(
            aes_gcm_decrypt(
                AesGcmAlgorithm::Aes128Gcm,
                &[0u8; 16],
                &[0u8; 12],
                b"",
                b"hi",
                &[0u8; 15]
            ),
            Err(SymmetricError::InvalidTagLength { expected: 16, actual: 15 })
        );
    }
}

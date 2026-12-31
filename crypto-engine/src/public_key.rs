//! Self-contained public-key cryptography module for the circuit sandbox.
//!
//! Provides library-backed primitives for:
//! - RSA-OAEP with SHA-256 (PKCS#8 / SPKI DER keys, encryption, decryption,
//!   and modulus size inspection).
//! - X25519 Elliptic-Curve Diffie-Hellman (key generation, public-key
//!   derivation, and shared-secret agreement with all-zero rejection).

use rand::rngs::OsRng;
use rsa::{
    Oaep, RsaPrivateKey, RsaPublicKey,
    pkcs8::{DecodePrivateKey, DecodePublicKey},
    traits::PublicKeyParts,
};
#[cfg(test)]
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};
use sha2::Sha256;
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret as X25519StaticSecret};

#[cfg(test)]
const MIN_RSA_BITS: u16 = 1024;
#[cfg(test)]
const MAX_RSA_BITS: u16 = 4096;
const X25519_KEY_LEN: usize = 32;

/// Generates an RSA keypair of `bits` bits and returns `(private_pkcs8_der, public_spki_der)`.
#[cfg(test)]
pub fn generate_rsa_keypair(bits: u16) -> Result<(Vec<u8>, Vec<u8>), String> {
    if bits < MIN_RSA_BITS || bits > MAX_RSA_BITS || bits % 8 != 0 {
        return Err(format!(
            "invalid RSA key size {bits}: must be a multiple of 8 between {MIN_RSA_BITS} and {MAX_RSA_BITS} bits"
        ));
    }

    let mut rng = OsRng;
    let private_key = RsaPrivateKey::new(&mut rng, usize::from(bits))
        .map_err(|e| format!("RSA key generation failed: {e}"))?;

    let private_der = private_key
        .to_pkcs8_der()
        .map_err(|e| format!("failed to encode RSA private key as PKCS#8 DER: {e}"))?
        .as_bytes()
        .to_vec();

    let public_key = RsaPublicKey::from(&private_key);
    let public_der = public_key
        .to_public_key_der()
        .map_err(|e| format!("failed to encode RSA public key as SPKI DER: {e}"))?
        .as_bytes()
        .to_vec();

    Ok((private_der, public_der))
}

/// Encrypts `message` using RSA-OAEP with SHA-256 under an SPKI DER public key.
pub fn rsa_oaep_encrypt(public_der: &[u8], message: &[u8]) -> Result<Vec<u8>, String> {
    if public_der.is_empty() {
        return Err("RSA public key DER must not be empty".to_string());
    }

    let public_key = RsaPublicKey::from_public_key_der(public_der)
        .map_err(|e| format!("invalid RSA SPKI public key DER: {e}"))?;

    let mut rng = OsRng;
    let padding = Oaep::new::<Sha256>();
    public_key
        .encrypt(&mut rng, padding, message)
        .map_err(|e| format!("RSA-OAEP encryption failed: {e}"))
}

/// Decrypts `ciphertext` using RSA-OAEP with SHA-256 under a PKCS#8 DER private key.
pub fn rsa_oaep_decrypt(private_der: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    if private_der.is_empty() {
        return Err("RSA private key DER must not be empty".to_string());
    }
    if ciphertext.is_empty() {
        return Err("RSA-OAEP ciphertext must not be empty".to_string());
    }

    let private_key = RsaPrivateKey::from_pkcs8_der(private_der)
        .map_err(|e| format!("invalid RSA PKCS#8 private key DER: {e}"))?;

    let padding = Oaep::new::<Sha256>();
    private_key
        .decrypt_blinded(&mut OsRng, padding, ciphertext)
        .map_err(|e| format!("RSA-OAEP decryption failed: {e}"))
}

/// Returns the RSA modulus size in bytes for a PKCS#8 private key (`private = true`)
/// or an SPKI public key (`private = false`).
pub fn rsa_modulus_bytes(key_der: &[u8], private: bool) -> Result<usize, String> {
    if key_der.is_empty() {
        return Err("RSA key DER must not be empty".to_string());
    }

    if private {
        let private_key = RsaPrivateKey::from_pkcs8_der(key_der)
            .map_err(|e| format!("invalid RSA PKCS#8 private key DER: {e}"))?;
        Ok(private_key.size())
    } else {
        let public_key = RsaPublicKey::from_public_key_der(key_der)
            .map_err(|e| format!("invalid RSA SPKI public key DER: {e}"))?;
        Ok(public_key.size())
    }
}

/// Generates a 32-byte X25519 keypair and returns `(private_key, public_key)`.
pub fn generate_x25519_keypair() -> Result<(Vec<u8>, Vec<u8>), String> {
    let secret = X25519StaticSecret::random_from_rng(OsRng);
    let public = X25519PublicKey::from(&secret);
    Ok((secret.to_bytes().to_vec(), public.as_bytes().to_vec()))
}

/// Derives the 32-byte X25519 public key corresponding to a 32-byte private key.
pub fn x25519_public(private: &[u8]) -> Result<Vec<u8>, String> {
    let secret_bytes: [u8; X25519_KEY_LEN] = private.try_into().map_err(|_| {
        format!(
            "invalid X25519 private key length: expected {X25519_KEY_LEN} bytes, got {}",
            private.len()
        )
    })?;

    let secret = X25519StaticSecret::from(secret_bytes);
    let public = X25519PublicKey::from(&secret);
    Ok(public.as_bytes().to_vec())
}

/// Computes the 32-byte X25519 shared secret, rejecting all-zero shared secrets.
pub fn x25519_shared(private: &[u8], peer_public: &[u8]) -> Result<Vec<u8>, String> {
    let secret_bytes: [u8; X25519_KEY_LEN] = private.try_into().map_err(|_| {
        format!(
            "invalid X25519 private key length: expected {X25519_KEY_LEN} bytes, got {}",
            private.len()
        )
    })?;
    let peer_bytes: [u8; X25519_KEY_LEN] = peer_public.try_into().map_err(|_| {
        format!(
            "invalid X25519 peer public key length: expected {X25519_KEY_LEN} bytes, got {}",
            peer_public.len()
        )
    })?;

    let secret = X25519StaticSecret::from(secret_bytes);
    let peer = X25519PublicKey::from(peer_bytes);
    let shared = secret.diffie_hellman(&peer);

    if !shared.was_contributory() {
        return Err(
            "X25519 shared secret is all-zero (non-contributory peer public key)".to_string(),
        );
    }

    Ok(shared.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_hex(hex: &str) -> Vec<u8> {
        assert_eq!(hex.len() % 2, 0);
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn rsa_oaep_roundtrip_and_modulus_bytes() {
        let (priv_der, pub_der) = generate_rsa_keypair(2048).expect("2048-bit RSA keygen");
        assert_eq!(rsa_modulus_bytes(&priv_der, true).unwrap(), 256);
        assert_eq!(rsa_modulus_bytes(&pub_der, false).unwrap(), 256);

        for msg in [
            b"".as_slice(),
            b"hello rsa-oaep sha-256".as_slice(),
            &[0x42u8; 190], // max plaintext for 2048-bit RSA-OAEP-SHA256: 256 - 2*32 - 2 = 190
        ] {
            let ct1 = rsa_oaep_encrypt(&pub_der, msg).expect("encrypt");
            let ct2 = rsa_oaep_encrypt(&pub_der, msg).expect("encrypt second time");
            assert_eq!(ct1.len(), 256);
            assert_eq!(ct2.len(), 256);
            assert_ne!(ct1, ct2, "OAEP encryption must be randomized");

            assert_eq!(rsa_oaep_decrypt(&priv_der, &ct1).unwrap(), msg);
            assert_eq!(rsa_oaep_decrypt(&priv_der, &ct2).unwrap(), msg);
        }
    }

    #[test]
    fn rsa_oaep_standard_padding_interop() {
        // Verify our rsa_oaep_decrypt/encrypt interoperate with standard RSA-OAEP-SHA256
        // (using explicit Sha256 OAEP padding from the rsa crate).
        let (priv_der, pub_der) = generate_rsa_keypair(1024).expect("1024-bit RSA keygen");
        assert_eq!(rsa_modulus_bytes(&priv_der, true).unwrap(), 128);
        assert_eq!(rsa_modulus_bytes(&pub_der, false).unwrap(), 128);

        let pub_key = RsaPublicKey::from_public_key_der(&pub_der).unwrap();
        let mut rng = OsRng;
        let plaintext = b"standard oaep sha256 vector";
        let ct = pub_key
            .encrypt(&mut rng, Oaep::new::<Sha256>(), plaintext)
            .unwrap();
        assert_eq!(rsa_oaep_decrypt(&priv_der, &ct).unwrap(), plaintext);

        let priv_key = RsaPrivateKey::from_pkcs8_der(&priv_der).unwrap();
        let ct2 = rsa_oaep_encrypt(&pub_der, plaintext).unwrap();
        assert_eq!(
            priv_key.decrypt(Oaep::new::<Sha256>(), &ct2).unwrap(),
            plaintext
        );
    }

    #[test]
    fn rsa_invalid_inputs() {
        for bad_bits in [0u16, 512, 1023, 1025, 4097, 8192] {
            assert!(
                generate_rsa_keypair(bad_bits).is_err(),
                "expected error for bits={bad_bits}"
            );
        }

        let (priv_der, pub_der) = generate_rsa_keypair(1024).unwrap();
        let (other_priv_der, _) = generate_rsa_keypair(1024).unwrap();

        // Empty and malformed DERs
        assert!(rsa_oaep_encrypt(&[], b"hi").is_err());
        assert!(rsa_oaep_encrypt(b"not-der", b"hi").is_err());
        assert!(rsa_oaep_encrypt(&priv_der, b"hi").is_err());

        assert!(rsa_oaep_decrypt(&[], b"ct").is_err());
        assert!(rsa_oaep_decrypt(&priv_der, &[]).is_err());
        assert!(rsa_oaep_decrypt(b"not-der", &[0u8; 128]).is_err());
        assert!(rsa_oaep_decrypt(&pub_der, &[0u8; 128]).is_err());

        assert!(rsa_modulus_bytes(&[], true).is_err());
        assert!(rsa_modulus_bytes(&[], false).is_err());
        assert!(rsa_modulus_bytes(b"not-der", true).is_err());
        assert!(rsa_modulus_bytes(&pub_der, true).is_err());
        assert!(rsa_modulus_bytes(&priv_der, false).is_err());

        // Message too long for 1024-bit RSA-OAEP-SHA256 (max = 128 - 66 = 62 bytes)
        assert!(rsa_oaep_encrypt(&pub_der, &[0x11u8; 63]).is_err());

        // Corrupted, truncated, and wrong-key ciphertext
        let mut ct = rsa_oaep_encrypt(&pub_der, b"secret").unwrap();
        assert!(rsa_oaep_decrypt(&other_priv_der, &ct).is_err());
        assert!(rsa_oaep_decrypt(&priv_der, &ct[..ct.len() - 1]).is_err());
        ct[0] ^= 0x01;
        assert!(rsa_oaep_decrypt(&priv_der, &ct).is_err());
    }

    #[test]
    fn x25519_roundtrip_and_rfc7748_vectors() {
        // Generated keypairs agree on shared secret
        let (alice_priv, alice_pub) = generate_x25519_keypair().unwrap();
        let (bob_priv, bob_pub) = generate_x25519_keypair().unwrap();
        assert_eq!(alice_priv.len(), 32);
        assert_eq!(alice_pub.len(), 32);
        assert_eq!(x25519_public(&alice_priv).unwrap(), alice_pub);
        assert_eq!(x25519_public(&bob_priv).unwrap(), bob_pub);

        let shared_ab = x25519_shared(&alice_priv, &bob_pub).unwrap();
        let shared_ba = x25519_shared(&bob_priv, &alice_pub).unwrap();
        assert_eq!(shared_ab.len(), 32);
        assert_eq!(shared_ab, shared_ba);
        assert!(shared_ab.iter().any(|&b| b != 0));

        // RFC 7748 Section 6.1 test vector
        let rfc_alice_priv =
            decode_hex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a");
        let rfc_alice_pub =
            decode_hex("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a");
        let rfc_bob_priv =
            decode_hex("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb");
        let rfc_bob_pub =
            decode_hex("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f");
        let rfc_shared =
            decode_hex("4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742");

        assert_eq!(x25519_public(&rfc_alice_priv).unwrap(), rfc_alice_pub);
        assert_eq!(x25519_public(&rfc_bob_priv).unwrap(), rfc_bob_pub);
        assert_eq!(
            x25519_shared(&rfc_alice_priv, &rfc_bob_pub).unwrap(),
            rfc_shared
        );
        assert_eq!(
            x25519_shared(&rfc_bob_priv, &rfc_alice_pub).unwrap(),
            rfc_shared
        );
    }

    #[test]
    fn x25519_invalid_inputs_and_all_zero_shared_secret() {
        assert!(x25519_public(&[]).is_err());
        assert!(x25519_public(&[0u8; 31]).is_err());
        assert!(x25519_public(&[0u8; 33]).is_err());

        let (priv_key, pub_key) = generate_x25519_keypair().unwrap();
        assert!(x25519_shared(&[0u8; 31], &pub_key).is_err());
        assert!(x25519_shared(&priv_key, &[0u8; 31]).is_err());
        assert!(x25519_shared(&priv_key, &[0u8; 33]).is_err());

        // Low-order points yield an all-zero shared secret and must be rejected.
        let zero_point = [0u8; 32];
        assert!(x25519_shared(&priv_key, &zero_point).is_err());

        let mut one_point = [0u8; 32];
        one_point[0] = 1;
        assert!(x25519_shared(&priv_key, &one_point).is_err());

        // Order-8 point on Curve25519:
        // e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800
        let low_order_point =
            decode_hex("e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800");
        assert!(x25519_shared(&priv_key, &low_order_point).is_err());
    }
}

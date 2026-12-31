//! Self-contained public-key signature primitives for the circuit sandbox.
//!
//! Provides library-backed primitives for:
//! - **Schnorr (BIP-340 / secp256k1)** via `k256::schnorr`:
//!   - 32-byte private keys, 32-byte x-only public keys, 64-byte signatures.
//!   - Key generation, public-key derivation, signing with `OsRng` auxiliary
//!     randomness, and boolean verification.
//! - **DSA (FIPS 186-4 with SHA-256)** via `dsa`:
//!   - Standardized parameter sets: `DSA_2048_224` (`L=2048, N=224`),
//!     `DSA_2048_256` (`L=2048, N=256`), and `DSA_3072_256` (`L=3072, N=256`).
//!   - PKCS#8 DER private keys and SPKI DER public keys.
//!   - Fixed-width big-endian `(r || s)` signature encoding (`56` bytes for
//!     `N=224`, `64` bytes for `N=256`).
//!   - Key generation, public-key extraction, signing with `OsRng`, and
//!     boolean verification.

use dsa::{
    BigUint, Components, KeySize, Signature as DsaSignature, SigningKey as DsaSigningKey,
    VerifyingKey as DsaVerifyingKey,
    pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey},
    signature::{Verifier, hazmat::RandomizedPrehashSigner},
};
use k256::schnorr::{
    Signature as SchnorrSignature, SigningKey as SchnorrSigningKey,
    VerifyingKey as SchnorrVerifyingKey,
};
use rand::{RngCore, rngs::OsRng};
use sha2::{Digest, Sha256};

/// Length of a BIP-340 Schnorr private key in bytes.
pub const SCHNORR_PRIVATE_KEY_LEN: usize = 32;
/// Length of a BIP-340 Schnorr x-only public key in bytes.
pub const SCHNORR_PUBLIC_KEY_LEN: usize = 32;
/// Length of a BIP-340 Schnorr signature in bytes.
pub const SCHNORR_SIGNATURE_LEN: usize = 64;

/// Standardized FIPS 186-4 DSA parameter sets supported by this module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DsaParameterSet {
    /// L = 2048-bit prime `p`, N = 224-bit subgroup `q` (56-byte `r || s` signature).
    Dsa2048_224,
    /// L = 2048-bit prime `p`, N = 256-bit subgroup `q` (64-byte `r || s` signature).
    Dsa2048_256,
    /// L = 3072-bit prime `p`, N = 256-bit subgroup `q` (64-byte `r || s` signature).
    Dsa3072_256,
}

impl DsaParameterSet {
    /// Returns the `(L, N)` bit sizes for this parameter set.
    pub const fn bit_sizes(self) -> (u32, u32) {
        match self {
            Self::Dsa2048_224 => (2048, 224),
            Self::Dsa2048_256 => (2048, 256),
            Self::Dsa3072_256 => (3072, 256),
        }
    }

    /// Returns the fixed-width `r || s` signature size in bytes.
    pub const fn signature_bytes(self) -> usize {
        let (_, n) = self.bit_sizes();
        2 * (n as usize / 8)
    }

    const fn to_key_size(self) -> KeySize {
        match self {
            Self::Dsa2048_224 => KeySize::DSA_2048_224,
            Self::Dsa2048_256 => KeySize::DSA_2048_256,
            Self::Dsa3072_256 => KeySize::DSA_3072_256,
        }
    }

    fn from_components(components: &Components) -> Result<Self, String> {
        let l = components.p().bits() as u32;
        let n = components.q().bits() as u32;
        match (l, n) {
            (2048, 224) => Ok(Self::Dsa2048_224),
            (2048, 256) => Ok(Self::Dsa2048_256),
            (3072, 256) => Ok(Self::Dsa3072_256),
            _ => Err(format!(
                "unsupported DSA parameter sizes: L={l}, N={n}; supported sets are (2048, 224), (2048, 256), and (3072, 256)"
            )),
        }
    }
}

/// Generates a BIP-340 / secp256k1 Schnorr keypair using OS randomness.
///
/// Returns `(private_key_32_bytes, x_only_public_key_32_bytes)`.
pub fn generate_schnorr_keypair() -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut rng = OsRng;
    let signing_key = SchnorrSigningKey::random(&mut rng);
    let private_bytes = signing_key.to_bytes().to_vec();
    let public_bytes = signing_key.verifying_key().to_bytes().to_vec();
    Ok((private_bytes, public_bytes))
}

/// Derives the 32-byte BIP-340 x-only public key from a 32-byte Schnorr private key.
pub fn schnorr_public_key(private_key: &[u8]) -> Result<Vec<u8>, String> {
    if private_key.len() != SCHNORR_PRIVATE_KEY_LEN {
        return Err(format!(
            "invalid Schnorr private key length: expected {SCHNORR_PRIVATE_KEY_LEN} bytes, got {}",
            private_key.len()
        ));
    }

    let signing_key = SchnorrSigningKey::from_bytes(private_key)
        .map_err(|_| "invalid Schnorr private key: scalar out of range [1, n-1]".to_string())?;
    Ok(signing_key.verifying_key().to_bytes().to_vec())
}

/// Signs `message` using BIP-340 / secp256k1 Schnorr with 32 bytes of `OsRng` auxiliary randomness.
///
/// Returns a 64-byte `(r || s)` signature.
pub fn schnorr_sign(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, String> {
    if private_key.len() != SCHNORR_PRIVATE_KEY_LEN {
        return Err(format!(
            "invalid Schnorr private key length: expected {SCHNORR_PRIVATE_KEY_LEN} bytes, got {}",
            private_key.len()
        ));
    }

    let signing_key = SchnorrSigningKey::from_bytes(private_key)
        .map_err(|_| "invalid Schnorr private key: scalar out of range [1, n-1]".to_string())?;

    let mut aux_rand = [0u8; 32];
    OsRng.fill_bytes(&mut aux_rand);

    let signature = signing_key
        .sign_raw(message, &aux_rand)
        .map_err(|e| format!("Schnorr signing failed: {e}"))?;

    Ok(signature.to_bytes().to_vec())
}

/// Verifies a 64-byte BIP-340 / secp256k1 Schnorr signature against a 32-byte x-only public key.
///
/// Rejects malformed key or signature encodings with `Err`, and returns `Ok(true)` / `Ok(false)`
/// for cryptographic verification.
pub fn schnorr_verify(
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<bool, String> {
    if public_key.len() != SCHNORR_PUBLIC_KEY_LEN {
        return Err(format!(
            "invalid Schnorr public key length: expected {SCHNORR_PUBLIC_KEY_LEN} bytes, got {}",
            public_key.len()
        ));
    }
    if signature.len() != SCHNORR_SIGNATURE_LEN {
        return Err(format!(
            "invalid Schnorr signature length: expected {SCHNORR_SIGNATURE_LEN} bytes, got {}",
            signature.len()
        ));
    }

    let verifying_key = SchnorrVerifyingKey::from_bytes(public_key)
        .map_err(|_| "invalid Schnorr x-only public key: not a valid secp256k1 point".to_string())?;
    let sig = SchnorrSignature::try_from(signature)
        .map_err(|_| "invalid Schnorr signature encoding: r or s out of range".to_string())?;

    Ok(verifying_key.verify_raw(message, &sig).is_ok())
}

/// Generates a FIPS 186-4 DSA keypair for `params` using OS randomness.
///
/// Returns `(private_pkcs8_der, public_spki_der)`.
pub fn generate_dsa_keypair(params: DsaParameterSet) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut rng = OsRng;
    let components = Components::generate(&mut rng, params.to_key_size());
    let signing_key = DsaSigningKey::generate(&mut rng, components);

    let private_der = signing_key
        .to_pkcs8_der()
        .map_err(|e| format!("failed to encode DSA private key as PKCS#8 DER: {e}"))?
        .as_bytes()
        .to_vec();

    let public_der = signing_key
        .verifying_key()
        .to_public_key_der()
        .map_err(|e| format!("failed to encode DSA public key as SPKI DER: {e}"))?
        .as_bytes()
        .to_vec();

    Ok((private_der, public_der))
}

/// Extracts the SPKI DER public key from a PKCS#8 DER DSA private key.
pub fn dsa_public_key(private_der: &[u8]) -> Result<Vec<u8>, String> {
    if private_der.is_empty() {
        return Err("DSA private key DER must not be empty".to_string());
    }

    let signing_key = DsaSigningKey::from_pkcs8_der(private_der)
        .map_err(|e| format!("invalid DSA PKCS#8 private key DER: {e}"))?;
    let _ = DsaParameterSet::from_components(signing_key.verifying_key().components())?;

    let public_der = signing_key
        .verifying_key()
        .to_public_key_der()
        .map_err(|e| format!("failed to encode DSA public key as SPKI DER: {e}"))?
        .as_bytes()
        .to_vec();

    Ok(public_der)
}

/// Returns the fixed-width `r || s` signature length in bytes for a DSA key
/// (`private = true` for PKCS#8 DER, `private = false` for SPKI DER).
pub fn dsa_signature_len(key_der: &[u8], private: bool) -> Result<usize, String> {
    if key_der.is_empty() {
        return Err("DSA key DER must not be empty".to_string());
    }

    let params = if private {
        let signing_key = DsaSigningKey::from_pkcs8_der(key_der)
            .map_err(|e| format!("invalid DSA PKCS#8 private key DER: {e}"))?;
        DsaParameterSet::from_components(signing_key.verifying_key().components())?
    } else {
        let verifying_key = DsaVerifyingKey::from_public_key_der(key_der)
            .map_err(|e| format!("invalid DSA SPKI public key DER: {e}"))?;
        DsaParameterSet::from_components(verifying_key.components())?
    };

    Ok(params.signature_bytes())
}

/// Signs `message` using DSA (SHA-256) with `OsRng` nonce generation under a PKCS#8 DER private key.
///
/// Returns a fixed-width big-endian `r || s` signature (`56` bytes for `DSA_2048_224`,
/// `64` bytes for `DSA_2048_256` and `DSA_3072_256`).
pub fn dsa_sign(private_der: &[u8], message: &[u8]) -> Result<Vec<u8>, String> {
    if private_der.is_empty() {
        return Err("DSA private key DER must not be empty".to_string());
    }

    let signing_key = DsaSigningKey::from_pkcs8_der(private_der)
        .map_err(|e| format!("invalid DSA PKCS#8 private key DER: {e}"))?;
    let params = DsaParameterSet::from_components(signing_key.verifying_key().components())?;
    let component_len = params.signature_bytes() / 2;

    let mut rng = OsRng;
    let signature = signing_key
        .sign_prehash_with_rng(&mut rng, &Sha256::digest(message))
        .map_err(|e| format!("DSA signing failed: {e}"))?;

    encode_dsa_fixed_signature(&signature, component_len)
}

/// Verifies a fixed-width `r || s` DSA (SHA-256) signature against an SPKI DER public key.
///
/// Rejects malformed keys or invalid signature lengths/encodings with `Err`, and returns
/// `Ok(true)` / `Ok(false)` for cryptographic verification.
pub fn dsa_verify(
    public_der: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<bool, String> {
    if public_der.is_empty() {
        return Err("DSA public key DER must not be empty".to_string());
    }

    let verifying_key = DsaVerifyingKey::from_public_key_der(public_der)
        .map_err(|e| format!("invalid DSA SPKI public key DER: {e}"))?;
    let params = DsaParameterSet::from_components(verifying_key.components())?;
    let expected_len = params.signature_bytes();

    if signature.len() != expected_len {
        return Err(format!(
            "invalid DSA signature length: expected {expected_len} bytes, got {}",
            signature.len()
        ));
    }

    let component_len = expected_len / 2;
    let r = BigUint::from_bytes_be(&signature[..component_len]);
    let s = BigUint::from_bytes_be(&signature[component_len..]);
    let q = verifying_key.components().q();

    if r >= *q || s >= *q {
        return Err("invalid DSA signature: r or s is >= q".to_string());
    }

    let dsa_sig = DsaSignature::from_components(r, s)
        .map_err(|_| "invalid DSA signature: r and s must be non-zero".to_string())?;

    Ok(verifying_key
        .verify(message, &dsa_sig)
        .is_ok())
}

fn encode_dsa_fixed_signature(
    signature: &DsaSignature,
    component_len: usize,
) -> Result<Vec<u8>, String> {
    let r_bytes = signature.r().to_bytes_be();
    let s_bytes = signature.s().to_bytes_be();
    if r_bytes.len() > component_len || s_bytes.len() > component_len {
        return Err(format!(
            "DSA signature component exceeds {component_len} bytes"
        ));
    }

    let mut out = vec![0u8; component_len * 2];
    out[component_len - r_bytes.len()..component_len].copy_from_slice(&r_bytes);
    out[component_len * 2 - s_bytes.len()..].copy_from_slice(&s_bytes);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::OpType;

    fn decode_hex(hex: &str) -> Vec<u8> {
        assert_eq!(hex.len() % 2, 0);
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn schnorr_roundtrip_and_derived_public_key() {
        let (priv_key, pub_key) = generate_schnorr_keypair().expect("schnorr keygen");
        assert_eq!(priv_key.len(), SCHNORR_PRIVATE_KEY_LEN);
        assert_eq!(pub_key.len(), SCHNORR_PUBLIC_KEY_LEN);
        assert_eq!(schnorr_public_key(&priv_key).unwrap(), pub_key);

        for msg in [
            b"".as_slice(),
            b"hello bip-340 schnorr".as_slice(),
            &[0xa5u8; 256],
        ] {
            let sig = schnorr_sign(&priv_key, msg).expect("schnorr sign");
            assert_eq!(sig.len(), SCHNORR_SIGNATURE_LEN);
            assert!(schnorr_verify(&pub_key, msg, &sig).unwrap());

            let mut tampered_msg = msg.to_vec();
            tampered_msg.push(0x00);
            assert!(!schnorr_verify(&pub_key, &tampered_msg, &sig).unwrap());

            let mut tampered_sig = sig.clone();
            tampered_sig[63] ^= 0x01;
            assert!(!schnorr_verify(&pub_key, msg, &tampered_sig).unwrap());
        }
    }

    #[test]
    fn schnorr_bip340_known_vectors() {
        // BIP-340 Test Vector 0
        let sk0 = decode_hex("0000000000000000000000000000000000000000000000000000000000000003");
        let pk0 = decode_hex("F9308A019258C31049344F85F89D5229B531C845836F99B08601F113BCE036F9");
        let msg0 = decode_hex("0000000000000000000000000000000000000000000000000000000000000000");
        let aux0 = decode_hex("0000000000000000000000000000000000000000000000000000000000000000");
        let sig0 = decode_hex(
            "E907831F80848D1069A5371B402410364BDF1C5F8307B0084C55F1CE2DCA821525F66A4A85EA8B71E482A74F382D2CE5EBEEE8FDB2172F477DF4900D310536C0",
        );

        assert_eq!(schnorr_public_key(&sk0).unwrap(), pk0);
        assert!(schnorr_verify(&pk0, &msg0, &sig0).unwrap());

        let signing_key0 = SchnorrSigningKey::from_bytes(&sk0).unwrap();
        let aux0_arr: [u8; 32] = aux0.try_into().unwrap();
        assert_eq!(signing_key0.sign_raw(&msg0, &aux0_arr).unwrap().to_bytes().as_slice(), sig0.as_slice());

        // BIP-340 Test Vector 1 (secret key has odd Y, requires internal negation)
        let sk1 = decode_hex("B7E151628AED2A6ABF7158809CF4F3C762E7160F38B4DA56A784D9045190CFEF");
        let pk1 = decode_hex("DFF1D77F2A671C5F36183726DB2341BE58FEAE1DA2DECED843240F7B502BA659");
        let msg1 = decode_hex("243F6A8885A308D313198A2E03707344A4093822299F31D0082EFA98EC4E6C89");
        let aux1 = decode_hex("0000000000000000000000000000000000000000000000000000000000000001");
        let sig1 = decode_hex(
            "6896BD60EEAE296DB48A229FF71DFE071BDE413E6D43F917DC8DCF8C78DE33418906D11AC976ABCCB20B091292BFF4EA897EFCB639EA871CFA95F6DE339E4B0A",
        );

        assert_eq!(schnorr_public_key(&sk1).unwrap(), pk1);
        assert!(schnorr_verify(&pk1, &msg1, &sig1).unwrap());

        let signing_key1 = SchnorrSigningKey::from_bytes(&sk1).unwrap();
        let aux1_arr: [u8; 32] = aux1.try_into().unwrap();
        assert_eq!(signing_key1.sign_raw(&msg1, &aux1_arr).unwrap().to_bytes().as_slice(), sig1.as_slice());

        // BIP-340 Test Vector 5 (verification failure: public key not on curve)
        let pk5 = decode_hex("EEFDEA4CDB677750A420FEE807EACF21EB9898AE79B9768766E4FAA04A2D4A34");
        let msg5 = decode_hex("243F6A8885A308D313198A2E03707344A4093822299F31D0082EFA98EC4E6C89");
        let sig5 = decode_hex(
            "6CFF5C3BA86C69EA4B7376F31A9BCB4F74C1976089B2D9963DA2E5543E17776969E89B4C5564D00349106B8497785DD7D1D713A8AE82B32FA79D5F7FC407D39B",
        );
        assert!(schnorr_verify(&pk5, &msg5, &sig5).is_err());

        // BIP-340 Test Vector 6 (verification failure: R has odd Y)
        let pk6 = decode_hex("DFF1D77F2A671C5F36183726DB2341BE58FEAE1DA2DECED843240F7B502BA659");
        let msg6 = decode_hex("243F6A8885A308D313198A2E03707344A4093822299F31D0082EFA98EC4E6C89");
        let sig6 = decode_hex(
            "FFF97BD5755EEEA420453A14355235D382F6472F8568A18B2F057A14602975563CC27944640AC607CD107AE10923D9EF7A73C643E166BE5EBEAFA34B1AC553E2",
        );
        assert!(!schnorr_verify(&pk6, &msg6, &sig6).unwrap());
    }

    #[test]
    fn schnorr_invalid_inputs() {
        assert!(schnorr_public_key(&[]).is_err());
        assert!(schnorr_public_key(&[0u8; 31]).is_err());
        assert!(schnorr_public_key(&[0u8; 32]).is_err());
        assert!(schnorr_public_key(&[0xffu8; 32]).is_err());

        assert!(schnorr_sign(&[], b"hi").is_err());
        assert!(schnorr_sign(&[0u8; 32], b"hi").is_err());

        let (_, pub_key) = generate_schnorr_keypair().unwrap();
        assert!(schnorr_verify(&[], b"hi", &[0u8; 64]).is_err());
        assert!(schnorr_verify(&[0u8; 31], b"hi", &[0u8; 64]).is_err());
        assert!(schnorr_verify(&pub_key, b"hi", &[0u8; 63]).is_err());
        assert!(schnorr_verify(&pub_key, b"hi", &[0u8; 65]).is_err());
        assert!(schnorr_verify(&pub_key, b"hi", &[0u8; 64]).is_err());
    }

    #[test]
    fn dsa_roundtrip_and_fixed_width_encoding() {
        let (priv_der, pub_der) =
            generate_dsa_keypair(DsaParameterSet::Dsa2048_256).expect("DSA 2048/256 keygen");
        assert_eq!(dsa_public_key(&priv_der).unwrap(), pub_der);
        assert_eq!(dsa_signature_len(&priv_der, true).unwrap(), 64);
        assert_eq!(dsa_signature_len(&pub_der, false).unwrap(), 64);
        exercise_signature_nodes(
            OpType::Dsa { key_bytes: priv_der.len() as u16, signature_bytes: 64, verify: false },
            OpType::Dsa { key_bytes: pub_der.len() as u16, signature_bytes: 64, verify: true },
            &priv_der, &pub_der,
        );

        for msg in [
            b"".as_slice(),
            b"hello fips 186-4 dsa".as_slice(),
            &[0x5au8; 256],
        ] {
            let sig = dsa_sign(&priv_der, msg).expect("DSA sign");
            assert_eq!(sig.len(), 64);
            assert!(dsa_verify(&pub_der, msg, &sig).unwrap());

            let mut tampered_msg = msg.to_vec();
            tampered_msg.push(0x01);
            assert!(!dsa_verify(&pub_der, &tampered_msg, &sig).unwrap());

            let mut tampered_sig = sig.clone();
            tampered_sig[63] ^= 0x01;
            assert!(!dsa_verify(&pub_der, msg, &tampered_sig).unwrap());
        }
    }

    #[test]
    fn dsa_rfc6979_signer_interop() {
        use dsa::signature::Signer;

        let (priv_der, pub_der) =
            generate_dsa_keypair(DsaParameterSet::Dsa2048_224).expect("DSA 2048/224 keygen");
        assert_eq!(dsa_signature_len(&priv_der, true).unwrap(), 56);
        assert_eq!(dsa_signature_len(&pub_der, false).unwrap(), 56);

        let signing_key = DsaSigningKey::from_pkcs8_der(&priv_der).unwrap();
        let message = b"deterministic rfc6979 dsa-2048-224 vector";
        let lib_sig = signing_key.try_sign(message).unwrap();
        let fixed_sig = encode_dsa_fixed_signature(&lib_sig, 28).unwrap();
        assert_eq!(fixed_sig.len(), 56);
        assert!(dsa_verify(&pub_der, message, &fixed_sig).unwrap());

        // Cross-verify our randomized signature with the dsa crate Verifier directly
        let our_sig = dsa_sign(&priv_der, message).unwrap();
        assert_eq!(our_sig.len(), 56);
        let parsed = DsaSignature::from_components(
            BigUint::from_bytes_be(&our_sig[..28]),
            BigUint::from_bytes_be(&our_sig[28..]),
        )
        .unwrap();
        let verifying_key = DsaVerifyingKey::from_public_key_der(&pub_der).unwrap();
        assert!(verifying_key.verify(message, &parsed).is_ok());
    }

    fn exercise_signature_nodes(sign_op: OpType, verify_op: OpType, private: &[u8], public: &[u8]) {
        let mut circuit = crate::node::Circuit::new("signatures".into());
        circuit.try_add_node("sign".into(), sign_op, 24).unwrap();
        circuit.try_add_node("verify".into(), verify_op, 24).unwrap();
        let sign = circuit.nodes[0].clone();
        let verify = circuit.nodes[1].clone();
        circuit.set_port_data(sign.inputs[0], b"abc".to_vec()).unwrap();
        circuit.set_port_data(sign.inputs[1], private.to_vec()).unwrap();
        circuit.set_port_data(verify.inputs[0], b"abc".to_vec()).unwrap();
        circuit.set_port_data(verify.inputs[1], public.to_vec()).unwrap();
        circuit.add_connection(sign.outputs[0], verify.inputs[2]);
        let signature = circuit.pull_data(sign.outputs[0]).unwrap();
        assert_eq!(circuit.pull_data(sign.outputs[0]).unwrap(), signature);
        assert_eq!(circuit.pull_data(verify.outputs[0]).unwrap(), vec![1]);
        circuit.set_port_data(verify.inputs[0], b"xyz".to_vec()).unwrap();
        assert_eq!(circuit.pull_data(verify.outputs[0]).unwrap(), vec![0]);
        circuit.set_port_data(sign.inputs[0], b"xyz".to_vec()).unwrap();
        assert_ne!(circuit.pull_data(sign.outputs[0]).unwrap(), signature);
        assert_eq!(circuit.pull_data(verify.outputs[0]).unwrap(), vec![1]);
        circuit.set_port_data(sign.inputs[1], vec![0; private.len()]).unwrap();
        assert!(circuit.pull_data(verify.outputs[0]).is_err());
        circuit.set_port_data(sign.inputs[1], private.to_vec()).unwrap();
        assert_eq!(circuit.pull_data(verify.outputs[0]).unwrap(), vec![1]);
    }

    #[test]
    fn schnorr_circuit_sign_verify_and_recovery() {
        let (private, public) = generate_schnorr_keypair().unwrap();
        exercise_signature_nodes(OpType::SchnorrSign, OpType::SchnorrVerify, &private, &public);
    }

    #[test]
    fn dsa_invalid_inputs() {
        assert!(dsa_public_key(&[]).is_err());
        assert!(dsa_public_key(b"not-der").is_err());
        assert!(dsa_signature_len(&[], true).is_err());
        assert!(dsa_signature_len(&[], false).is_err());
        assert!(dsa_sign(&[], b"msg").is_err());
        assert!(dsa_sign(b"not-der", b"msg").is_err());
        assert!(dsa_verify(&[], b"msg", &[0u8; 64]).is_err());
        assert!(dsa_verify(b"not-der", b"msg", &[0u8; 64]).is_err());

        let (priv_der, pub_der) = generate_dsa_keypair(DsaParameterSet::Dsa2048_256).unwrap();
        assert!(dsa_public_key(&pub_der).is_err());
        assert!(dsa_sign(&pub_der, b"msg").is_err());
        assert!(dsa_verify(&priv_der, b"msg", &[0u8; 64]).is_err());
        assert!(dsa_verify(&pub_der, b"msg", &[0u8; 63]).is_err());
        assert!(dsa_verify(&pub_der, b"msg", &[0u8; 65]).is_err());
        assert!(dsa_verify(&pub_der, b"msg", &[0u8; 64]).is_err());
        assert!(dsa_verify(&pub_der, b"msg", &[0xffu8; 64]).is_err());
    }
}

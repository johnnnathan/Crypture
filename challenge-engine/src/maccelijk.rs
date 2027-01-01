use crate::traits::{Challenge, ValidationResult};
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::Aes128;
use wasm_bindgen::prelude::*;

const BLOCK: usize = 16;

/// MACcelijk is CBC-MAC with "something different at the end": the last block
/// goes through the inverse block cipher. It is deliberately insecure.
///
///   S_0 = 0,  S_i = B_K(M_i xor S_(i-1)) for i < l,  T = B_K^-1(M_l xor S_(l-1))
pub struct ChallengeStruct {
    pub ciphertext: String, // Required by build.rs; this challenge has no ciphertext.
    key: [u8; BLOCK],
}

fn decode(hex_text: &str, name: &str) -> Result<Vec<u8>, String> {
    let clean: String = hex_text.split_whitespace().collect();
    hex::decode(clean).map_err(|_| format!("{name} must be hexadecimal, two digits per byte."))
}

fn xor(state: &mut [u8; BLOCK], block: &[u8]) {
    for (s, b) in state.iter_mut().zip(block) {
        *s ^= b;
    }
}

impl ChallengeStruct {
    /// MACcelijk has no padding, so only whole, non-empty blocks are allowed.
    fn mac(&self, message: &[u8]) -> Result<[u8; BLOCK], String> {
        if message.is_empty() || message.len() % BLOCK != 0 {
            return Err(format!(
                "The message must be one or more whole blocks of {BLOCK} bytes ({} hex digits).",
                BLOCK * 2
            ));
        }
        let cipher = Aes128::new(&self.key.into());
        let last = message.len() / BLOCK - 1;
        let mut state = [0u8; BLOCK];
        for (i, block) in message.chunks(BLOCK).enumerate() {
            xor(&mut state, block);
            let mut buffer = state.into();
            if i < last {
                cipher.encrypt_block(&mut buffer);
            } else {
                cipher.decrypt_block(&mut buffer);
            }
            state = buffer.into();
        }
        Ok(state)
    }

    pub fn mac_hex(&self, message_hex: &str) -> Result<String, String> {
        Ok(hex::encode(self.mac(&decode(message_hex, "The message")?)?))
    }

    /// `queried_hex` is the message already sent to the MAC oracle, or empty.
    /// Its tag was handed out, so repeating it is not a forgery.
    pub fn verify_forgery(
        &self,
        message_hex: &str,
        tag_hex: &str,
        queried_hex: &str,
    ) -> Result<ValidationResult, String> {
        let message = decode(message_hex, "The message")?;
        let tag = decode(tag_hex, "The tag")?;
        let expected = self.mac(&message)?;
        if tag.len() != BLOCK {
            return Err(format!("The tag must be {BLOCK} bytes ({} hex digits).", BLOCK * 2));
        }

        let valid = tag == expected;
        let (correct, message) = if !valid {
            (false, "VFY rejected the tag.")
        } else if message == decode(queried_hex, "The queried message")? {
            (false, "The tag is valid, but the oracle already gave you a tag for this message. A forgery needs a new message.")
        } else {
            (true, "🎉 Forgery accepted! VFY says the tag is valid for a message you never asked the oracle about.")
        };
        Ok(ValidationResult { correct, message: message.into() })
    }
}

impl Challenge for ChallengeStruct {
    fn generate(seed: u64) -> Self {
        let mut key = [0u8; BLOCK];
        let mut state = seed ^ 0x4D41_4363_656C_696A;
        for byte in key.iter_mut() {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *byte = (state >> 32) as u8;
        }
        Self { ciphertext: String::new(), key }
    }

    /// Any valid forgery is accepted; this is one that needs no oracle query.
    fn expected_answer(&self) -> String {
        format!("{}{}|{}", "11".repeat(BLOCK), "00".repeat(BLOCK), "11".repeat(BLOCK))
    }

    /// Generic entry point: "message|tag" in hexadecimal.
    fn check(&self, submission: &str) -> ValidationResult {
        let result = match submission.split_once('|') {
            Some((message, tag)) => self.verify_forgery(message, tag, ""),
            None => Err("Submit the forgery as message|tag.".into()),
        };
        result.unwrap_or_else(|message| ValidationResult { correct: false, message })
    }
}

#[wasm_bindgen]
pub fn compute_maccelijk_mac(seed: u64, message_hex: &str) -> Result<String, JsValue> {
    ChallengeStruct::generate(seed).mac_hex(message_hex).map_err(|e| JsValue::from_str(&e))
}

#[wasm_bindgen]
pub fn verify_maccelijk_forgery(
    seed: u64,
    message_hex: &str,
    tag_hex: &str,
    queried_hex: &str,
) -> Result<JsValue, JsValue> {
    let result = ChallengeStruct::generate(seed)
        .verify_forgery(message_hex, tag_hex, queried_hex)
        .map_err(|e| JsValue::from_str(&e))?;
    Ok(serde_wasm_bindgen::to_value(&result).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZERO: &str = "00000000000000000000000000000000";
    const M1: &str = "00112233445566778899aabbccddeeff";

    fn xor_hex(a: &str, b: &str) -> String {
        let (a, b) = (hex::decode(a).unwrap(), hex::decode(b).unwrap());
        hex::encode(a.iter().zip(&b).map(|(x, y)| x ^ y).collect::<Vec<u8>>())
    }

    #[test]
    fn follows_the_definition() {
        let challenge = ChallengeStruct::generate(1337);
        let cipher = Aes128::new(&challenge.key.into());
        // One block is only decrypted, so encrypting the tag gives it back.
        let mut block = challenge.mac(&hex::decode(M1).unwrap()).unwrap().into();
        cipher.encrypt_block(&mut block);
        assert_eq!(hex::encode(block), M1);
        // With a zero last block, the final decryption undoes the encryption before it.
        assert_eq!(challenge.mac_hex(&format!("{M1}{ZERO}")).unwrap(), M1);
    }

    #[test]
    fn one_query_forgery_is_accepted() {
        let challenge = ChallengeStruct::generate(1337);
        // Two zero blocks cancel out, so the tag is plain CBC-MAC of M1 ...
        let query = format!("{M1}{ZERO}{ZERO}");
        let tag = challenge.mac_hex(&query).unwrap();
        // ... which can be extended with a block that brings back the same state.
        let forgery = format!("{M1}{}{ZERO}{ZERO}", xor_hex(M1, &tag));
        assert!(challenge.verify_forgery(&forgery, &tag, &query).unwrap().correct);
    }

    #[test]
    fn replays_wrong_tags_and_malformed_input_are_rejected() {
        let challenge = ChallengeStruct::generate(1337);
        let tag = challenge.mac_hex(M1).unwrap();
        assert!(!challenge.verify_forgery(M1, &tag, M1).unwrap().correct);
        assert!(!challenge.verify_forgery(M1, &M1.to_uppercase(), "").unwrap().correct);
        assert!(challenge.verify_forgery(M1, "00", "").is_err());
        assert!(challenge.mac_hex("").is_err());
        assert!(challenge.mac_hex("0011").is_err());
        assert!(challenge.mac_hex("zz").is_err());
    }

    #[test]
    fn a_new_seed_gives_a_new_key() {
        let macs = [1337, 1338].map(|seed| ChallengeStruct::generate(seed).mac_hex(M1).unwrap());
        assert_ne!(macs[0], macs[1]);
        let challenge = ChallengeStruct::generate(1337);
        assert!(challenge.check(&challenge.expected_answer()).correct);
    }
}

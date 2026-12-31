use serde::{Serialize, Deserialize};
use rand::{Rng, random};
use std::collections::HashSet;
use wasm_bindgen::prelude::*;
use hmac::Mac;
use sha2::Digest;
use sha3::digest::{ExtendableOutput, Update, XofReader};
use crate::symmetric::{self, AesGcmAlgorithm, BlockCipherAlgorithm, BlockMode, PaddingMode};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum OpType {
    Input,
    Xor,
    And,
    Or,
    Not,
    Add,
    Concat,
    ShiftLeft,
    ShiftRight,
    RotateLeft,
    RotateRight,
    SBox(Vec<u8>),
    Caesar,
    Vigenere,
    CaesarText { shift: u8, decrypt: bool },
    VigenereText { key: crate::classical::VigenereKey, decrypt: bool },
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Sha3_224,
    Sha3_256,
    Sha3_384,
    Sha3_512,
    Shake128 { output_bytes: u16 },
    Shake256 { output_bytes: u16 },
    HmacSha256 { key_bytes: u16 },
    HmacSha256Verify { key_bytes: u16 },
    BlockCipher { algorithm: BlockCipherAlgorithm, mode: BlockMode, padding: PaddingMode, decrypt: bool },
    AesGcm { algorithm: AesGcmAlgorithm, aad_bytes: u16, decrypt: bool },
    RsaOaep { modulus_bytes: u16, key_bytes: u16, decrypt: bool },
    X25519Public,
    X25519Shared,
    SchnorrPublic,
    SchnorrSign,
    SchnorrVerify,
    Dsa { key_bytes: u16, signature_bytes: u16, verify: bool },
}
impl OpType {
    pub fn validate_for_width(&self, base_width: u16) -> Result<(), String> {
        match self {
            OpType::RsaOaep { modulus_bytes, key_bytes, .. } => {
                if base_width % 8 != 0 {
                    return Err("RSA plaintext size must be a whole number of bytes.".into());
                }
                if ![256, 384, 512].contains(modulus_bytes) {
                    return Err("RSA key size must be 2048, 3072, or 4096 bits.".into());
                }
                if !(1..=8191).contains(key_bytes) {
                    return Err("RSA DER key size must be between 1 and 8191 bytes.".into());
                }
                if usize::from(base_width / 8) > usize::from(*modulus_bytes) - 66 {
                    return Err("Message is too long for RSA-OAEP with SHA-256 and this key size.".into());
                }
            }
            OpType::SchnorrSign | OpType::SchnorrVerify | OpType::Dsa { .. } => {
                if base_width % 8 != 0 {
                    return Err("Signature message size must be a whole number of bytes.".into());
                }
                if let OpType::Dsa { key_bytes, signature_bytes, .. } = self {
                    if !(1..=8191).contains(key_bytes) || ![56, 64].contains(signature_bytes) {
                        return Err("DSA needs a DER key of 1 to 8191 bytes and a 56- or 64-byte signature.".into());
                    }
                }
            }
            OpType::BlockCipher { algorithm, mode, padding, .. } => {
                if base_width % 8 != 0 {
                    return Err("Message size must be a whole number of bytes.".into());
                }
                let bytes = usize::from(base_width / 8);
                let block = algorithm.block_len();
                if *mode == BlockMode::Ctr && *padding != PaddingMode::None {
                    return Err("CTR does not use padding.".into());
                }
                if *mode != BlockMode::Ctr && *padding == PaddingMode::None
                    && (bytes == 0 || bytes % block != 0) {
                    return Err(format!("Without padding, message size must be a positive multiple of {block} bytes."));
                }
                if *padding == PaddingMode::Pkcs7 && (bytes / block + 1) * block > 8191 {
                    return Err("Padded ciphertext exceeds the maximum port size of 8191 bytes.".into());
                }
            }
            OpType::AesGcm { aad_bytes, .. } => {
                if base_width % 8 != 0 || *aad_bytes > 8191 {
                    return Err("Message and associated-data sizes must be whole numbers of at most 8191 bytes.".into());
                }
            }
            OpType::CaesarText { .. } | OpType::VigenereText { .. } => {
                if base_width % 8 != 0 {
                    return Err("Text width must be a whole number of bytes.".into());
                }
            }
            OpType::Add | OpType::Concat | OpType::ShiftLeft | OpType::ShiftRight
            | OpType::RotateLeft | OpType::RotateRight => {
                if base_width == 0 || base_width % 8 != 0 {
                    return Err("Operation width must be a positive whole number of bytes.".into());
                }
                if matches!(self, OpType::Concat) && base_width.checked_mul(2).is_none() {
                    return Err("Concatenation output exceeds the maximum port width.".into());
                }
            }
            OpType::Md5
            | OpType::Sha1
            | OpType::Sha256
            | OpType::Sha512
            | OpType::Sha3_224
            | OpType::Sha3_256
            | OpType::Sha3_384
            | OpType::Sha3_512 => {
                if base_width % 8 != 0 {
                    return Err(format!(
                        "Hash input width must be byte-aligned (multiple of 8 bits), got {base_width}."
                    ));
                }
            }
            OpType::Shake128 { output_bytes } | OpType::Shake256 { output_bytes } => {
                if base_width % 8 != 0 {
                    return Err(format!(
                        "Hash input width must be byte-aligned (multiple of 8 bits), got {base_width}."
                    ));
                }
                if !(1..=8191).contains(output_bytes) {
                    return Err(format!(
                        "SHAKE output_bytes must be between 1 and 8191, got {output_bytes}."
                    ));
                }
            }
            OpType::HmacSha256 { key_bytes } | OpType::HmacSha256Verify { key_bytes } => {
                if base_width % 8 != 0 {
                    return Err(format!(
                        "HMAC message width must be byte-aligned (multiple of 8 bits), got {base_width}."
                    ));
                }
                if *key_bytes > 8191 {
                    return Err(format!(
                        "HMAC key_bytes must be between 0 and 8191, got {key_bytes}."
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn get_spec(&self, base_width: u16) -> (Vec<u16>, Vec<u16>) {
        match self {
            OpType::Input => (vec![], vec![base_width]),
            OpType::Xor | OpType::And | OpType::Or => (vec![base_width, base_width], vec![base_width]),
            OpType::Not => (vec![base_width], vec![base_width]),
            OpType::Add => (vec![base_width, base_width], vec![base_width]),
            OpType::Concat => (vec![base_width, base_width], vec![base_width * 2]),
            OpType::ShiftLeft | OpType::ShiftRight | OpType::RotateLeft | OpType::RotateRight =>
                (vec![base_width, 16], vec![base_width]),
            OpType::SBox(_) => (vec![8], vec![8]),
            OpType::Caesar => (vec![base_width, 8], vec![base_width]),
            OpType::Vigenere => (vec![base_width, base_width, 16], vec![base_width]),
            OpType::CaesarText { .. } | OpType::VigenereText { .. } =>
                (vec![base_width], vec![base_width]),
            OpType::Md5 => (vec![base_width], vec![128]),
            OpType::Sha1 => (vec![base_width], vec![160]),
            OpType::Sha256 => (vec![base_width], vec![256]),
            OpType::Sha512 => (vec![base_width], vec![512]),
            OpType::Sha3_224 => (vec![base_width], vec![224]),
            OpType::Sha3_256 => (vec![base_width], vec![256]),
            OpType::Sha3_384 => (vec![base_width], vec![384]),
            OpType::Sha3_512 => (vec![base_width], vec![512]),
            OpType::Shake128 { output_bytes } | OpType::Shake256 { output_bytes } => {
                let out_bits = output_bytes
                    .checked_mul(8)
                    .expect("SHAKE output_bytes must be <= 8191");
                (vec![base_width], vec![out_bits])
            }
            OpType::HmacSha256 { key_bytes } => {
                let key_bits = key_bytes
                    .checked_mul(8)
                    .expect("HMAC key_bytes must be <= 8191");
                (vec![base_width, key_bits], vec![256])
            }
            OpType::HmacSha256Verify { key_bytes } => {
                let key_bits = key_bytes
                    .checked_mul(8)
                    .expect("HMAC key_bytes must be <= 8191");
                (vec![base_width, key_bits, 256], vec![8])
            }
            OpType::BlockCipher { algorithm, mode, padding, decrypt } => {
                let block_bytes = algorithm.block_len();
                let plain_bytes = usize::from(base_width / 8);
                let cipher_bytes = if *padding == PaddingMode::Pkcs7 {
                    (plain_bytes / block_bytes + 1) * block_bytes
                } else {
                    plain_bytes
                };
                let cipher_width = (cipher_bytes * 8) as u16;
                let mut inputs = vec![if *decrypt { cipher_width } else { base_width }, (algorithm.key_len() * 8) as u16];
                if mode.requires_iv() { inputs.push((block_bytes * 8) as u16); }
                (inputs, vec![if *decrypt { base_width } else { cipher_width }])
            }
            OpType::AesGcm { algorithm, aad_bytes, decrypt } => {
                let mut inputs = vec![base_width, (algorithm.key_len() * 8) as u16, 96, aad_bytes * 8];
                if *decrypt { inputs.push(128); }
                let mut outputs = vec![base_width];
                if !decrypt { outputs.push(128); }
                (inputs, outputs)
            }
            OpType::RsaOaep { modulus_bytes, key_bytes, decrypt } => {
                let ciphertext_width = modulus_bytes * 8;
                let key_width = key_bytes * 8;
                (vec![if *decrypt { ciphertext_width } else { base_width }, key_width],
                 vec![if *decrypt { base_width } else { ciphertext_width }])
            }
            OpType::X25519Public => (vec![256], vec![256]),
            OpType::X25519Shared => (vec![256, 256], vec![256]),
            OpType::SchnorrPublic => (vec![256], vec![256]),
            OpType::SchnorrSign => (vec![base_width, 256], vec![512]),
            OpType::SchnorrVerify => (vec![base_width, 256, 512], vec![8]),
            OpType::Dsa { key_bytes, signature_bytes, verify } => {
                let mut inputs = vec![base_width, key_bytes * 8];
                if *verify { inputs.push(signature_bytes * 8); }
                (inputs, vec![if *verify { 8 } else { signature_bytes * 8 }])
            }
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Port {
    pub id: u32,
    pub width: u16,
    pub data: Vec<u8>,
    #[serde(default = "valid_port_default")]
    pub valid: bool,
}

fn valid_port_default() -> bool { true }

impl Port {
    // Constructor
    pub fn new(id: u32, width: u16) -> Self {
        Self {
            id,
            width,
            data: vec![0u8; (width as usize + 7) / 8],
            valid: true,
        }
    }

    // Getters
    pub fn get_data(&self) -> &Vec<u8> { &self.data }
    pub fn get_width(&self) -> u16 { self.width }

    // Setters
    pub fn set_data(&mut self, new_data: Vec<u8>) {
        let expected_bytes = (self.width as usize + 7) / 8;
        if new_data.len() == expected_bytes {
            self.data = new_data;
            self.valid = true;
        } else {
            eprintln!("Width mismatch: expected {} bytes, got {}", expected_bytes, new_data.len());
        }
    }

    pub fn fill_random(&mut self) {
        let mut rng = rand::thread_rng();
        let bytes_needed = (self.width as usize + 7) / 8;
        let mut random_bytes = vec![0u8; bytes_needed];
        rng.fill(&mut random_bytes[..]);
        
        if self.width % 8 != 0 {
            if let Some(last) = random_bytes.last_mut() {
                let mask = (1 << (self.width % 8)) - 1;
                *last &= mask;
            }
        }
        self.data = random_bytes;
    }
}



#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Node {
    pub id: u32,
    pub name: String,
    pub op_type: OpType,
    pub inputs: Vec<u32>,
    pub outputs: Vec<u32>,
    pub internals: Option<Vec<Node>>,
    #[serde(skip)]
    randomized_cache: Option<(Vec<u8>, Vec<u8>, Vec<u8>)>,
}
impl Node {
    pub fn new_xor(id: u32, width: u16) -> Self {
        Node {
            id,
            name: "XOR".to_string(),
            op_type: OpType::Xor,
            inputs: Vec::new(),
            outputs: Vec::new(),
            internals: None,
            randomized_cache: None,
        }
    }

    pub fn get_name(&self) -> &String {
        &self.name
    }
    pub fn get_input_ports(&self) -> &Vec<u32> {
        &self.inputs
    }
    pub fn get_output_ports(&self) -> &Vec<u32> {
        &self.outputs
    }
    pub fn get_optype(&self) -> &OpType {
        return &self.op_type;
    }

}

#[derive(Serialize, Deserialize, Clone)]
pub struct Circuit {
    pub name: String,
    pub nodes: Vec<Node>,
    pub ports: Vec<Port>,
    pub connections: Vec<(u32, u32)>, 
    next_port_id: u32,
}

impl Circuit {


    
    pub fn new(name: String) -> Self{
        Self {
            name,
            nodes: Vec::new(),
            ports: Vec::new(),
            connections: Vec::new(),
            next_port_id: 0,
        }
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap()
    }

    pub fn from_json(data: &str) -> Self {
        serde_json::from_str(data).unwrap()
    }

    fn add_port(&mut self, port: Port){
        self.ports.push(port);
    }
    pub fn try_add_node(&mut self, name: String, op: OpType, width: u16) -> Result<(), String> {
        op.validate_for_width(width)?;
        self.add_node(name, op, width);
        Ok(())
    }

    pub fn add_node(&mut self, name: String, op: OpType, width: u16) {
        let node_id = match self.nodes.iter().map(|node| node.id).max() {
            Some(id) => id.checked_add(1).expect("Circuit node IDs exhausted"),
            None => 0,
        };
        let (in_widths, out_widths) = op.get_spec(width);

        let mut input_ids = Vec::new();
        for w in in_widths {
            let p_id = self.generate_port_id();
            self.add_port(Port::new(p_id, w));
            input_ids.push(p_id);
        }

        let mut output_ids = Vec::new();
        for w in out_widths {
            let p_id = self.generate_port_id();
            let mut port = Port::new(p_id, w);
            if matches!(op, OpType::AesGcm { decrypt: true, .. }
                | OpType::BlockCipher { decrypt: true, padding: PaddingMode::Pkcs7, .. }
                | OpType::RsaOaep { .. } | OpType::X25519Public | OpType::X25519Shared
                | OpType::SchnorrPublic | OpType::SchnorrSign | OpType::SchnorrVerify | OpType::Dsa { .. }) {
                port.valid = false;
            }
            self.add_port(port);
            output_ids.push(p_id);
        }

        self.nodes.push(Node {
            id: node_id,
            name,
            op_type: op,
            inputs: input_ids,
            outputs: output_ids,
            internals: None,
            randomized_cache: None,
        });
    }

        fn generate_port_id(&mut self) -> u32 {
            let id = self.next_port_id;
            self.next_port_id += 1;
            id
        }

    pub fn add_connection(&mut self, from_port: u32, to_port: u32){
        if !self.connections.contains(&(from_port, to_port)) {
            self.connections.push((from_port,to_port));
            self.invalidate_sensitive_from_port(to_port);
            if self.ports.iter().any(|port| port.id == from_port && !port.valid) {
                if let Some(port) = self.get_port_mut(to_port) {
                    port.data.fill(0);
                    port.valid = false;
                }
                if let Some(index) = self.nodes.iter().position(|node| node.inputs.contains(&to_port)) {
                    self.clear_node_outputs(index);
                }
            }
        }
        
    }

    pub fn get_port_data(&self, id: u32) -> Option<Vec<u8>> {
        self.ports.iter().find(|p| p.id == id && p.valid).map(|p| p.data.clone())
    }

    pub fn get_port_mut(&mut self, id: u32) -> Option<&mut Port> {
        self.ports.iter_mut().find(|p| p.id == id)
    }

    pub fn set_port_data(&mut self, port_id: u32, data: Vec<u8>) -> Result<(), String> {
        let port = self.get_port_mut(port_id).ok_or_else(|| format!("Port {port_id} not found."))?;
        if data.len() != (usize::from(port.width) + 7) / 8 {
            return Err(format!("Port {port_id} requires {} bytes.", (usize::from(port.width) + 7) / 8));
        }
        port.set_data(data);
        self.invalidate_sensitive_from_port(port_id);
        Ok(())
    }

    pub fn set_source_data(&mut self, port_id: u32, data: Vec<u8>) -> Result<(), String> {
        if !self.nodes.iter().any(|node| node.op_type == OpType::Input && node.outputs.contains(&port_id)) {
            return Err("The port is not a data node output.".into());
        }
        let bits = data.len().checked_mul(8)
            .and_then(|bits| u16::try_from(bits).ok())
            .filter(|bits| *bits > 0)
            .ok_or("Enter between 1 and 8191 bytes.")?;
        for (_, target) in self.connections.iter().filter(|(source, _)| *source == port_id) {
            let port = self.ports.iter().find(|port| port.id == *target)
                .ok_or("Connected input port no longer exists.")?;
            if port.width != bits {
                return Err(format!("Disconnect the wire to port {target} before changing the data size; it expects {} bits.", port.width));
            }
        }
        let port = self.get_port_mut(port_id).ok_or("Data output port no longer exists.")?;
        port.width = bits;
        port.data = data;
        port.valid = true;
        self.invalidate_sensitive_from_port(port_id);
        Ok(())
    }

    fn get_node(&self, idx: usize) -> &Node {
        return &self.nodes[idx];
    }

    fn get_node_blueprint(&self, node_idx: usize) -> (OpType, Vec<u32>, Vec<u32>) {
        let node = self.get_node(node_idx);
        (node.get_optype().clone(), node.get_input_ports().clone(), node.get_output_ports().clone())
    }

    fn op_xor(&mut self, inputs: &[u32], outputs: &[u32]) {
        let val0 = self.get_port_data(inputs[0]);
        let val1 = self.get_port_data(inputs[1]);

        if let (Some(mut v0), Some(v1)) = (val0, val1) {
            v0.iter_mut().zip(v1.iter()).for_each(|(a, b)| *a ^= b);
            if let Some(out_port) = self.get_port_mut(outputs[0]) {
                out_port.set_data(v0);
            }
        }
    }

    fn op_bitwise(&mut self, inputs: &[u32], outputs: &[u32], op: OpType) {
        let Some(mut value) = self.get_port_data(inputs[0]) else { return };
        match op {
            OpType::Not => value.iter_mut().for_each(|byte| *byte = !*byte),
            OpType::And | OpType::Or => {
                let Some(other) = self.get_port_data(inputs[1]) else { return };
                for (left, right) in value.iter_mut().zip(other) {
                    if op == OpType::And { *left &= right; } else { *left |= right; }
                }
            }
            _ => unreachable!(),
        }
        if let Some(port) = self.get_port_mut(outputs[0]) {
            if port.width % 8 != 0 {
                if let Some(last) = value.last_mut() {
                    *last &= (1u8 << (port.width % 8)) - 1;
                }
            }
            port.set_data(value);
        }
    }

    fn op_bytes(&mut self, inputs: &[u32], outputs: &[u32], op: OpType) {
        let Some(mut left) = self.get_port_data(inputs[0]) else { return };
        let Some(right) = self.get_port_data(inputs[1]) else { return };
        match op {
            OpType::Concat => left.extend(right),
            OpType::Add => {
                let mut carry = 0u16;
                for (a, b) in left.iter_mut().zip(right.iter()).rev() {
                    let sum = u16::from(*a) + u16::from(*b) + carry;
                    *a = sum as u8;
                    carry = sum >> 8;
                }
            }
            OpType::ShiftLeft | OpType::ShiftRight | OpType::RotateLeft | OpType::RotateRight => {
                let width = left.len() * 8;
                let count = u16::from_be_bytes([right[0], right[1]]) as usize;
                let rotate = matches!(op, OpType::RotateLeft | OpType::RotateRight);
                let count = if rotate { count % width } else { count.min(width) };
                let mut result = vec![0u8; left.len()];
                for dest in 0..width {
                    let src = match op {
                        OpType::ShiftLeft => (dest + count < width).then_some(dest + count),
                        OpType::ShiftRight => dest.checked_sub(count),
                        OpType::RotateLeft => Some((dest + count) % width),
                        OpType::RotateRight => Some((dest + width - count) % width),
                        _ => unreachable!(),
                    };
                    if let Some(src) = src {
                        result[dest / 8] |= ((left[src / 8] >> (7 - src % 8)) & 1) << (7 - dest % 8);
                    }
                }
                left = result;
            }
            _ => unreachable!(),
        }
        if let Some(port) = self.get_port_mut(outputs[0]) {
            port.set_data(left);
        }
    }

    fn op_sbox(&mut self, inputs: &[u32], outputs: &[u32], table: &[u8]) {
        if let Some(in_data) = self.get_port_data(inputs[0]) {
            let bytes = in_data.clone();
            if let Some(&input_val) = bytes.get(0) {
                let index = input_val as usize;

                if let Some(&output_val) = table.get(index) {
                    let result = vec![output_val];
                    
                    if let Some(out_port) = self.get_port_mut(outputs[0]) {
                        out_port.set_data(result);
                    }
                }
            }
        }
    }

    fn op_caesar(&mut self, inputs: &[u32], outputs: &[u32]) {
        let val_data = self.get_port_data(inputs[0]);
        let val_shift = self.get_port_data(inputs[1]);

        if let (Some(v_d), Some(v_s)) = (val_data, val_shift) {
            let data_byte = v_d.clone()[0];
            let shift_byte = v_s.clone()[0];

            let result_byte = data_byte.wrapping_add(shift_byte);
            let result = vec![result_byte];

            if let Some(out_port) = self.get_port_mut(outputs[0]) {
                out_port.set_data(result);
            }
        }
    }
    fn op_vigenere(&mut self, inputs: &[u32], outputs: &[u32]) {
        let val_data = self.get_port_data(inputs[0]);
        let val_key = self.get_port_data(inputs[1]);
        let val_len = self.get_port_data(inputs[2]); 

        if let (Some(v_d), Some(v_k), Some(v_l)) = (val_data, val_key, val_len) {
            // Convert the 2 bytes from the 16-bit port into a u16 length
            let effective_len = if v_l.len() >= 2 {
                u16::from_le_bytes([v_l[0], v_l[1]]) as usize
            } else {
                v_k.len() // Fallback to full width
            };

            // Divide by zero check 
            let safe_len = effective_len.clamp(1, v_k.len());

            let result_bytes: Vec<u8> = v_d.iter().enumerate()
                .map(|(i, &byte)| {
                    let shift = v_k[i % safe_len]; 
                    byte.wrapping_add(shift)
                })
                .collect();

            if let Some(out_port) = self.get_port_mut(outputs[0]) {
                out_port.set_data(result_bytes);
            }
        }
    }

    fn op_hash<D: Digest>(&mut self, inputs: &[u32], outputs: &[u32]) {
        let Some(msg) = self.get_port_data(inputs[0]) else { return };
        let digest = D::digest(&msg);
        if let Some(out_port) = self.get_port_mut(outputs[0]) {
            out_port.set_data(digest.to_vec());
        }
    }

    fn op_shake<X>(&mut self, inputs: &[u32], outputs: &[u32], output_bytes: u16)
    where
        X: Default + Update + ExtendableOutput,
    {
        let Some(msg) = self.get_port_data(inputs[0]) else { return };
        let mut hasher = X::default();
        hasher.update(&msg);
        let mut reader = hasher.finalize_xof();
        let mut out = vec![0u8; output_bytes as usize];
        reader.read(&mut out);
        if let Some(out_port) = self.get_port_mut(outputs[0]) {
            out_port.set_data(out);
        }
    }

    fn op_hmac_sha256(&mut self, inputs: &[u32], outputs: &[u32]) {
        let Some(msg) = self.get_port_data(inputs[0]) else { return };
        let Some(key) = self.get_port_data(inputs[1]) else { return };
        let mut mac = <hmac::Hmac<sha2::Sha256> as Mac>::new_from_slice(&key)
            .expect("HMAC accepts any key length");
        Mac::update(&mut mac, &msg);
        let result = mac.finalize().into_bytes();
        if let Some(out_port) = self.get_port_mut(outputs[0]) {
            out_port.set_data(result.to_vec());
        }
    }

    fn op_hmac_sha256_verify(&mut self, inputs: &[u32], outputs: &[u32]) {
        let Some(msg) = self.get_port_data(inputs[0]) else { return };
        let Some(key) = self.get_port_data(inputs[1]) else { return };
        let Some(tag) = self.get_port_data(inputs[2]) else { return };
        let mut mac = <hmac::Hmac<sha2::Sha256> as Mac>::new_from_slice(&key)
            .expect("HMAC accepts any key length");
        Mac::update(&mut mac, &msg);
        let valid = if mac.verify_slice(&tag).is_ok() { 1u8 } else { 0u8 };
        if let Some(out_port) = self.get_port_mut(outputs[0]) {
            out_port.set_data(vec![valid]);
        }
    }

    fn op_symmetric(&mut self, op: &OpType, inputs: &[u32], outputs: &[u32]) -> Result<(), String> {
        let values = inputs.iter().map(|id| {
            self.get_port_data(*id).ok_or_else(|| format!("Input port {id} not found."))
        }).collect::<Result<Vec<_>, _>>()?;
        let result = match op {
            OpType::BlockCipher { algorithm, mode, padding, decrypt } => {
                let iv = if mode.requires_iv() { Some(values[2].as_slice()) } else { None };
                let output = if *decrypt {
                    symmetric::decrypt_mode(*algorithm, *mode, *padding, &values[1], iv, &values[0])
                } else {
                    symmetric::encrypt_mode(*algorithm, *mode, *padding, &values[1], iv, &values[0])
                }.map_err(|error| error.to_string())?;
                vec![output]
            }
            OpType::AesGcm { algorithm, decrypt, .. } => {
                if *decrypt {
                    vec![symmetric::aes_gcm_decrypt(*algorithm, &values[1], &values[2], &values[3], &values[0], &values[4])
                        .map_err(|error| error.to_string())?]
                } else {
                    let output = symmetric::aes_gcm_encrypt(*algorithm, &values[1], &values[2], &values[3], &values[0])
                        .map_err(|error| error.to_string())?;
                    vec![output.ciphertext, output.tag.to_vec()]
                }
            }
            _ => return Err("Not a symmetric cipher operation.".into()),
        };
        for (port_id, data) in outputs.iter().zip(result) {
            let port = self.get_port_mut(*port_id).ok_or_else(|| format!("Output port {port_id} not found."))?;
            if data.len() != usize::from(port.width / 8) {
                return Err("Decrypted message length does not match the configured message size.".into());
            }
            port.set_data(data);
        }
        Ok(())
    }

    fn op_public_key(&mut self, node_idx: usize, op: &OpType, inputs: &[u32], outputs: &[u32]) -> Result<(), String> {
        let values = inputs.iter().map(|id| {
            self.get_port_data(*id).ok_or_else(|| format!("Input port {id} has no valid value."))
        }).collect::<Result<Vec<_>, _>>()?;
        let randomized = matches!(op, OpType::RsaOaep { decrypt: false, .. }
            | OpType::SchnorrSign | OpType::Dsa { verify: false, .. });
        let cached = if randomized {
            self.nodes[node_idx].randomized_cache.as_ref().and_then(|(message, key, output)| {
                (message == &values[0] && key == &values[1]).then(|| output.clone())
            })
        } else {
            None
        };
        let result = if let Some(output) = cached {
            output
        } else { match op {
            OpType::RsaOaep { modulus_bytes, decrypt, .. } => {
                if crate::public_key::rsa_modulus_bytes(&values[1], *decrypt)? != usize::from(*modulus_bytes) {
                    return Err("RSA key size does not match the selected modulus size.".into());
                }
                if *decrypt {
                    crate::public_key::rsa_oaep_decrypt(&values[1], &values[0])?
                } else {
                    crate::public_key::rsa_oaep_encrypt(&values[1], &values[0])?
                }
            }
            OpType::X25519Public => crate::public_key::x25519_public(&values[0])?,
            OpType::X25519Shared => crate::public_key::x25519_shared(&values[0], &values[1])?,
            OpType::SchnorrPublic => crate::public_signatures::schnorr_public_key(&values[0])?,
            OpType::SchnorrSign => crate::public_signatures::schnorr_sign(&values[1], &values[0])?,
            OpType::SchnorrVerify => vec![u8::from(crate::public_signatures::schnorr_verify(&values[1], &values[0], &values[2])?)],
            OpType::Dsa { signature_bytes, verify, .. } => {
                if crate::public_signatures::dsa_signature_len(&values[1], !*verify)? != usize::from(*signature_bytes) {
                    return Err("DSA signature size does not match the supplied key.".into());
                }
                if *verify {
                    vec![u8::from(crate::public_signatures::dsa_verify(&values[1], &values[0], &values[2])?)]
                } else {
                    crate::public_signatures::dsa_sign(&values[1], &values[0])?
                }
            }
            _ => return Err("Not a public-key operation.".into()),
        }};
        let port = self.get_port_mut(outputs[0]).ok_or("Output port not found.")?;
        if result.len() != usize::from(port.width / 8) {
            return Err("Result length does not match the configured output size.".into());
        }
        port.set_data(result.clone());
        if randomized {
            self.nodes[node_idx].randomized_cache = Some((values[0].clone(), values[1].clone(), result));
        }
        Ok(())
    }

    fn clear_node_outputs(&mut self, node_idx: usize) {
        let mut pending = vec![node_idx];
        let mut seen = HashSet::new();
        while let Some(index) = pending.pop() {
            if !seen.insert(index) { continue; }
            self.nodes[index].randomized_cache = None;
            let outputs = self.nodes[index].outputs.clone();
            let targets: Vec<u32> = self.connections.iter()
                .filter_map(|(from, to)| outputs.contains(from).then_some(*to))
                .collect();
            for id in outputs.iter().chain(&targets) {
                if let Some(port) = self.get_port_mut(*id) {
                    port.data.fill(0);
                    port.valid = false;
                }
            }
            pending.extend(self.nodes.iter().enumerate()
                .filter_map(|(i, node)| node.inputs.iter().any(|id| targets.contains(id)).then_some(i)));
        }
    }

    fn invalidate_sensitive_from_port(&mut self, port_id: u32) {
        let mut pending: Vec<usize> = self.nodes.iter().enumerate()
            .filter_map(|(i, node)| (node.inputs.contains(&port_id) || node.outputs.contains(&port_id)).then_some(i))
            .collect();
        let mut seen = HashSet::new();
        while let Some(index) = pending.pop() {
            if !seen.insert(index) { continue; }
            if matches!(self.nodes[index].op_type,
                OpType::AesGcm { decrypt: true, .. }
                | OpType::BlockCipher { decrypt: true, padding: PaddingMode::Pkcs7, .. }
                | OpType::RsaOaep { .. } | OpType::X25519Public | OpType::X25519Shared
                | OpType::SchnorrPublic | OpType::SchnorrSign | OpType::SchnorrVerify | OpType::Dsa { .. }) {
                self.clear_node_outputs(index);
                continue;
            }
            let outputs = &self.nodes[index].outputs;
            let targets: Vec<u32> = self.connections.iter()
                .filter_map(|(from, to)| outputs.contains(from).then_some(*to))
                .collect();
            pending.extend(self.nodes.iter().enumerate()
                .filter_map(|(i, node)| node.inputs.iter().any(|id| targets.contains(id)).then_some(i)));
        }
    }

    pub fn run_node(&mut self, node_idx: usize) -> Result<(), String> {

        let (optype, inputs, outputs) = self.get_node_blueprint(node_idx);
        match optype {
            OpType::Input => {}
            OpType::Xor => self.op_xor(&inputs, &outputs),
            OpType::And | OpType::Or | OpType::Not => self.op_bitwise(&inputs, &outputs, optype),
            OpType::Add | OpType::Concat | OpType::ShiftLeft | OpType::ShiftRight
            | OpType::RotateLeft | OpType::RotateRight => self.op_bytes(&inputs, &outputs, optype),
            OpType::SBox(table) => self.op_sbox(&inputs, &outputs, &table),
            OpType::Caesar => self.op_caesar(&inputs, &outputs),
            OpType::Vigenere => self.op_vigenere(&inputs, &outputs),
            OpType::CaesarText { shift, decrypt } => {
                if let Some(data) = self.get_port_data(inputs[0]) {
                    let result = if decrypt {
                        crate::classical::caesar_decrypt_bytes(&data, i32::from(shift))
                    } else {
                        crate::classical::caesar_encrypt_bytes(&data, i32::from(shift))
                    };
                    if let Some(port) = self.get_port_mut(outputs[0]) { port.set_data(result); }
                }
            }
            OpType::VigenereText { key, decrypt } => {
                if let Some(data) = self.get_port_data(inputs[0]) {
                    let result = key.transform(&data, decrypt);
                    if let Some(port) = self.get_port_mut(outputs[0]) { port.set_data(result); }
                }
            }
            OpType::Md5 => self.op_hash::<md5::Md5>(&inputs, &outputs),
            OpType::Sha1 => self.op_hash::<sha1::Sha1>(&inputs, &outputs),
            OpType::Sha256 => self.op_hash::<sha2::Sha256>(&inputs, &outputs),
            OpType::Sha512 => self.op_hash::<sha2::Sha512>(&inputs, &outputs),
            OpType::Sha3_224 => self.op_hash::<sha3::Sha3_224>(&inputs, &outputs),
            OpType::Sha3_256 => self.op_hash::<sha3::Sha3_256>(&inputs, &outputs),
            OpType::Sha3_384 => self.op_hash::<sha3::Sha3_384>(&inputs, &outputs),
            OpType::Sha3_512 => self.op_hash::<sha3::Sha3_512>(&inputs, &outputs),
            OpType::Shake128 { output_bytes } => self.op_shake::<sha3::Shake128>(&inputs, &outputs, output_bytes),
            OpType::Shake256 { output_bytes } => self.op_shake::<sha3::Shake256>(&inputs, &outputs, output_bytes),
            OpType::HmacSha256 { .. } => self.op_hmac_sha256(&inputs, &outputs),
            OpType::HmacSha256Verify { .. } => self.op_hmac_sha256_verify(&inputs, &outputs),
            OpType::BlockCipher { .. } | OpType::AesGcm { .. } => {
                if let Err(error) = self.op_symmetric(&optype, &inputs, &outputs) {
                    self.clear_node_outputs(node_idx);
                    return Err(format!("{}: {error}", self.nodes[node_idx].name));
                }
            }
            OpType::RsaOaep { .. } | OpType::X25519Public | OpType::X25519Shared
            | OpType::SchnorrPublic | OpType::SchnorrSign | OpType::SchnorrVerify | OpType::Dsa { .. } => {
                if let Err(error) = self.op_public_key(node_idx, &optype, &inputs, &outputs) {
                    self.clear_node_outputs(node_idx);
                    return Err(format!("{}: {error}", self.nodes[node_idx].name));
                }
            }
        }
        Ok(())
    }

    pub fn run_node_by_id(&mut self, node_id: u32) -> Result<(), String> {
        if let Some(idx) = self.nodes.iter().position(|n| n.id == node_id){
            self.run_node(idx)?;
        }
        Ok(())
    }

    pub fn propagate_connections(&mut self) {
        let paths: Vec<(u32, u32)> = self.connections.clone();

        for (from_id, to_id) in paths {
            if let Some(data) = self.get_port_data(from_id) {
                if let Some(to_port) = self.get_port_mut(to_id) {
                    to_port.set_data(data);
                }
            }
        }
    }
    pub fn remove_connection(&mut self, from_id: u32, to_id: u32) {
        self.connections.retain(|&(f, t)| f != from_id || t != to_id);
        if let Some(port) = self.get_port_mut(to_id) {
            if !port.valid {
                port.data.fill(0);
                port.valid = true;
            }
        }
        self.invalidate_sensitive_from_port(to_id);
    }
    pub fn remove_port(&mut self, port_id: u32) {
        // Remove the port itself
        self.ports.retain(|p| p.id != port_id);
        
        // Remove connections using this port
        self.connections.retain(|(from, to)| *from != port_id && *to != port_id);
        
        // Update nodes to remove the reference to this port ID
        for node in &mut self.nodes {
            node.inputs.retain(|&id| id != port_id);
            node.outputs.retain(|&id| id != port_id);
        }
    }

    pub fn remove_node(&mut self, node_id: u32) {
        if let Some(pos) = self.nodes.iter().position(|n| n.id == node_id) {
            for port_id in self.nodes[pos].outputs.clone() {
                self.invalidate_sensitive_from_port(port_id);
            }
            let node = self.nodes.remove(pos);
            
            let mut ports_to_remove = node.inputs;
            ports_to_remove.extend(node.outputs);

            let disconnected: Vec<u32> = self.connections.iter()
                .filter_map(|(from, to)| (ports_to_remove.contains(from) && !ports_to_remove.contains(to)).then_some(*to))
                .collect();
            self.connections.retain(|(from, to)| {
                !ports_to_remove.contains(from) && !ports_to_remove.contains(to)
            });

            self.ports.retain(|p| !ports_to_remove.contains(&p.id));
            for id in disconnected {
                if let Some(port) = self.get_port_mut(id) {
                    if !port.valid {
                        port.data.fill(0);
                        port.valid = true;
                    }
                }
            }
        }
    }

    pub fn pull_data(&mut self, port_id: u32) -> Result<Vec<u8>, String> {
        let mut visited = HashSet::new();
        self.pull_recursive(port_id, &mut visited)
    }

    fn pull_recursive(&mut self, port_id: u32, visited: &mut HashSet<u32>) -> Result<Vec<u8>, String> {
        if !visited.insert(port_id) {
            return self.get_port_data(port_id).ok_or_else(|| format!("Port {port_id} has no valid value."));
        }

        if let Some(source_id) = self.find_connection_source(port_id) {
            let source_data = self.pull_recursive(source_id, visited)?;
            
            if let Some(this_port) = self.get_port_mut(port_id) {
                this_port.set_data(source_data.clone());
            }
            return Ok(source_data);
        }

        if let Some(node_idx) = self.find_node_idx_by_output(port_id) {
            self.run_node_demand_driven(node_idx, visited)?;
        }

        self.get_port_data(port_id).ok_or_else(|| format!("Port {port_id} has no valid value."))
    }

    fn run_node_demand_driven(&mut self, node_idx: usize, visited: &mut HashSet<u32>) -> Result<(), String> {
        // Get the IDs for the inputs of this node
        let input_ids = self.nodes[node_idx].inputs.clone();
        
        for in_id in input_ids {
            if let Err(error) = self.pull_recursive(in_id, visited) {
                self.clear_node_outputs(node_idx);
                return Err(error);
            }
        }

        // Execute node
        self.run_node(node_idx)
    }

    // Helper: Find which node owns this port as an output
    fn find_node_idx_by_output(&self, port_id: u32) -> Option<usize> {
        self.nodes.iter().position(|n| n.outputs.contains(&port_id))
    }

    // Helper: Find which port is connected to this input port
    fn find_connection_source(&self, to_port_id: u32) -> Option<u32> {
        self.connections.iter()
            .find(|(_, to)| *to == to_port_id)
            .map(|(from, _)| *from)
    }

    pub fn iterate(&mut self) -> Result<(), String> {
        // Find all ports that are outputs of nodes
        let output_port_ids: Vec<u32> = self.nodes
            .iter()
            .flat_map(|n| n.outputs.clone())
            .collect();

        for port_id in output_port_ids {
            self.pull_data(port_id)?;
        }
        Ok(())
    }
    pub fn run_rounds(&mut self, rounds: usize) -> Result<(), String> {
        for _ in 0..rounds {
            self.iterate()?;
        }
        Ok(())
    }

}


#[wasm_bindgen]
pub struct CircuitWasm {
    inner: Circuit,
}

#[wasm_bindgen]
impl CircuitWasm {
    #[wasm_bindgen(constructor)]
    pub fn new(name: String) -> Self {
        Self {
            inner: Circuit::new(name),
        }
    }

    pub fn add_node(&mut self, name: String, op_js: JsValue, width: u16) -> Result<(), JsValue> {
        let op: OpType = serde_wasm_bindgen::from_value(op_js)
            .map_err(|err| JsValue::from_str(&format!("Invalid OpType format: {err}")))?;
        self.inner
            .try_add_node(name, op, width)
            .map_err(|err| JsValue::from_str(&err))
    }

    pub fn generate_x25519_keypair(&self) -> Result<JsValue, JsValue> {
        let pair = crate::public_key::generate_x25519_keypair()
            .map_err(|error| JsValue::from_str(&error))?;
        serde_wasm_bindgen::to_value(&pair).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn generate_schnorr_keypair(&self) -> Result<JsValue, JsValue> {
        let pair = crate::public_signatures::generate_schnorr_keypair()
            .map_err(|error| JsValue::from_str(&error))?;
        serde_wasm_bindgen::to_value(&pair).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn generate_dsa_keypair(&self) -> Result<JsValue, JsValue> {
        let pair = crate::public_signatures::generate_dsa_keypair(
            crate::public_signatures::DsaParameterSet::Dsa2048_256
        ).map_err(|error| JsValue::from_str(&error))?;
        serde_wasm_bindgen::to_value(&pair).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn add_connection(&mut self, from_id: u32, to_id: u32) -> Result<(), JsValue> {
        let source = self.inner.ports.iter().find(|port| port.id == from_id)
            .ok_or_else(|| JsValue::from_str("Source port not found."))?;
        let target = self.inner.ports.iter().find(|port| port.id == to_id)
            .ok_or_else(|| JsValue::from_str("Input port not found."))?;
        if source.width != target.width {
            return Err(JsValue::from_str(&format!(
                "Cannot connect {}-bit output to {}-bit input.", source.width, target.width
            )));
        }
        if self.inner.connections.iter().any(|(from, to)| *to == to_id && *from != from_id) {
            return Err(JsValue::from_str("This input already has a wire. Remove it before connecting another."));
        }
        self.inner.add_connection(from_id, to_id);
        Ok(())
    }

    pub fn set_source_data(&mut self, port_id: u32, data: Vec<u8>) -> Result<(), JsValue> {
        self.inner.set_source_data(port_id, data).map_err(|error| JsValue::from_str(&error))
    }

    pub fn remove_connection(&mut self, from_id: u32, to_id: u32) {
        self.inner.remove_connection(from_id, to_id);
    }

    pub fn remove_node(&mut self, node_id: u32) {
        self.inner.remove_node(node_id);
    }

    // Return Vec<u8> (Uint8Array in JS)
    pub fn pull_data(&mut self, port_id: u32) -> Result<Vec<u8>, JsValue> {
        self.inner.pull_data(port_id).map_err(|error| JsValue::from_str(&error))
    }

    pub fn set_port_data(&mut self, port_id: u32, data: Vec<u8>) -> Result<(), JsValue> {
        self.inner.set_port_data(port_id, data).map_err(|error| JsValue::from_str(&error))
    }

    pub fn iterate(&mut self) -> Result<(), JsValue> {
        self.inner.iterate().map_err(|error| JsValue::from_str(&error))
    }

    pub fn run_rounds(&mut self, rounds: usize) -> Result<(), JsValue> {
        self.inner.run_rounds(rounds).map_err(|error| JsValue::from_str(&error))
    }

    pub fn to_json(&self) -> String {
        self.inner.to_json()
    }
}

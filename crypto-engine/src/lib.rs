mod node;
mod classical;
mod public_key;
mod public_signatures;
pub mod symmetric;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::{Circuit, OpType, Node, Port};

    // Helper to create a name string easily
    fn name(n: &str) -> String {
        n.to_string()
    }

    #[test]
    fn test_xor_operation() {
        let mut circuit = Circuit::new(name("Test Circuit"));

        // Add node
        circuit.add_node(name("MyXOR"), OpType::Xor, 8);
        
        let (in0_id, in1_id, out_id) = {
            let node = &circuit.nodes[0];
            (node.inputs[0], node.inputs[1], node.outputs[0])
        };

        let data1 = vec![0b10100000]; 
        let data2 = vec![0b11000000];

        circuit.get_port_mut(in0_id).unwrap().set_data(data1);
        circuit.get_port_mut(in1_id).unwrap().set_data(data2);

        circuit.run_node(0).unwrap();

        let expected = vec![0b01100000];
        let actual = circuit.get_port_data(out_id).unwrap();
        
        assert_eq!(actual, expected);
    }

    #[test]
    fn test_logic_gates() {
        for (op, expected) in [(OpType::And, 0x80), (OpType::Or, 0xee)] {
            let mut circuit = Circuit::new(name("Logic"));
            circuit.add_node(name("Gate"), op, 8);
            let node = circuit.nodes[0].clone();
            circuit.get_port_mut(node.inputs[0]).unwrap().set_data(vec![0xaa]);
            circuit.get_port_mut(node.inputs[1]).unwrap().set_data(vec![0xc4]);
            assert_eq!(circuit.pull_data(node.outputs[0]).unwrap(), vec![expected]);
        }

        let mut circuit = Circuit::new(name("NOT"));
        circuit.add_node(name("Gate"), OpType::Not, 12);
        let node = circuit.nodes[0].clone();
        circuit.get_port_mut(node.inputs[0]).unwrap().set_data(vec![0xaa, 0x03]);
        assert_eq!(circuit.pull_data(node.outputs[0]).unwrap(), vec![0x55, 0x0c]);
    }

    #[test]
    fn test_byte_operations() {
        let cases = [
            (OpType::Add, vec![0xff, 0xff], vec![0, 1], vec![0, 0]),
            (OpType::Concat, vec![0x12, 0x34], vec![0xab, 0xcd], vec![0x12, 0x34, 0xab, 0xcd]),
            (OpType::ShiftLeft, vec![0x81, 0x02], vec![0, 4], vec![0x10, 0x20]),
            (OpType::ShiftRight, vec![0x81, 0x02], vec![0, 4], vec![0x08, 0x10]),
            (OpType::ShiftRight, vec![0x81, 0x02], vec![0, 16], vec![0, 0]),
            (OpType::RotateLeft, vec![0x81, 0x02], vec![0, 4], vec![0x10, 0x28]),
            (OpType::RotateRight, vec![0x81, 0x02], vec![0, 4], vec![0x28, 0x10]),
            (OpType::RotateRight, vec![0x81, 0x02], vec![0, 16], vec![0x81, 0x02]),
        ];
        for (op, a, b, expected) in cases {
            let mut circuit = Circuit::new(name("Byte operation"));
            circuit.try_add_node(name("op"), op.clone(), 16).unwrap();
            let node = circuit.nodes[0].clone();
            circuit.get_port_mut(node.inputs[0]).unwrap().set_data(a);
            circuit.get_port_mut(node.inputs[1]).unwrap().set_data(b);
            assert_eq!(circuit.pull_data(node.outputs[0]).unwrap(), expected, "{op:?}");
        }
        let mut circuit = Circuit::new(name("Widths"));
        assert!(circuit.try_add_node(name("zero"), OpType::RotateLeft, 0).is_err());
        assert!(circuit.try_add_node(name("odd"), OpType::Add, 9).is_err());
        assert!(circuit.try_add_node(name("overflow"), OpType::Concat, 32768).is_err());
    }

    #[test]
    fn test_data_source_propagation_and_width_changes() {
        let mut circuit = Circuit::new(name("Data"));
        circuit.add_node(name("Source"), OpType::Input, 8);
        circuit.add_node(name("Gate"), OpType::Xor, 8);
        let source = circuit.nodes[0].outputs[0];
        let input = circuit.nodes[1].inputs[0];
        let output = circuit.nodes[1].outputs[0];
        circuit.set_source_data(source, vec![0x42]).unwrap();
        circuit.add_connection(source, input);
        assert_eq!(circuit.pull_data(output).unwrap(), vec![0x42]);

        assert!(circuit.set_source_data(source, vec![1, 2]).is_err());
        assert_eq!(circuit.pull_data(source).unwrap(), vec![0x42]);
        assert_eq!(circuit.connections, vec![(source, input)]);
        circuit.remove_connection(source, input);
        circuit.set_source_data(source, vec![1, 2]).unwrap();
        assert_eq!(circuit.get_port_data(source), Some(vec![1, 2]));
        assert!(circuit.set_source_data(source, vec![]).is_err());
        assert!(circuit.set_source_data(source, vec![0; 8192]).is_err());
        assert!(circuit.set_source_data(input, vec![1]).is_err());
        let mut restored = Circuit::from_json(&circuit.to_json());
        assert_eq!(restored.pull_data(source).unwrap(), vec![1, 2]);
    }

    #[test]
    fn test_text_cipher_nodes_and_key_validation() {
        let cases = [
            (OpType::CaesarText { shift: 3, decrypt: false }, b"Attack!".as_slice(), b"Dwwdfn!".as_slice()),
            (OpType::CaesarText { shift: 3, decrypt: true }, b"Dwwdfn!", b"Attack!"),
            (OpType::VigenereText { key: "LEMON".to_string().try_into().unwrap(), decrypt: false }, b"Attack at dawn!", b"Lxfopv ef rnhr!"),
            (OpType::VigenereText { key: "LEMON".to_string().try_into().unwrap(), decrypt: true }, b"Lxfopv ef rnhr!", b"Attack at dawn!"),
        ];
        for (op, input, expected) in cases {
            let mut circuit = Circuit::new(name("Classical"));
            circuit.try_add_node(name("Cipher"), op, (input.len() * 8) as u16).unwrap();
            let node = circuit.nodes[0].clone();
            circuit.get_port_mut(node.inputs[0]).unwrap().set_data(input.to_vec());
            assert_eq!(circuit.pull_data(node.outputs[0]).unwrap(), expected);
        }
        assert!(serde_json::from_str::<OpType>(
            r#"{"VigenereText":{"key":"bad key","decrypt":false}}"#
        ).is_err());
    }

    #[test]
    fn test_circuit_serialization_cycle() {
        let mut circuit = Circuit::new(name("SerialTest"));
        circuit.add_node(name("XOR_1"), OpType::Xor, 8);

        let json_data = circuit.to_json();
        let deserialized_circuit = Circuit::from_json(&json_data);

        assert_eq!(circuit.name, deserialized_circuit.name);
        assert_eq!(circuit.nodes.len(), deserialized_circuit.nodes.len());
        assert_eq!(circuit.ports.len(), deserialized_circuit.ports.len());
    }

    #[test]
    fn test_propagate_between_nodes() {
        let mut circuit = Circuit::new(name("Propagation Test"));

        circuit.add_node(name("XOR_0"), OpType::Xor, 8); 
        circuit.add_node(name("XOR_1"), OpType::Xor, 8); 

        circuit.add_connection(2, 3);

        let val_a = vec![0b11000000];
        let val_b = vec![0b10100000];
        circuit.get_port_mut(0).unwrap().set_data(val_a);
        circuit.get_port_mut(1).unwrap().set_data(val_b);

        let val_c = vec![0b01110000];
        circuit.get_port_mut(4).unwrap().set_data(val_c);

        circuit.run_node(0).unwrap();
        circuit.propagate_connections(); 
        circuit.run_node(1).unwrap();

        let final_output = circuit.get_port_data(5).unwrap();
        let expected = vec![0b00010000];
        assert_eq!(final_output, expected);
    }

    #[test]
    fn test_node_removal_cleanup() {
        let mut circuit = Circuit::new(name("Cleanup Test"));

        circuit.add_node(name("N1"), OpType::Xor, 8); 
        let out_port = circuit.nodes[0].outputs[0];
        
        circuit.add_node(name("N2"), OpType::Xor, 8); 
        let in_port = circuit.nodes[1].inputs[0];

        circuit.add_connection(out_port, in_port);

        let node_id_to_remove = circuit.nodes[0].id;
        circuit.remove_node(node_id_to_remove);

        assert_eq!(circuit.nodes.len(), 1);
        assert_eq!(circuit.connections.len(), 0);
        assert_eq!(circuit.ports.len(), 3); 
    }

    #[test]
    fn test_adding_node_after_removal_keeps_ids_unique() {
        let mut circuit = Circuit::new(name("Node IDs"));
        circuit.add_node(name("First"), OpType::Xor, 8);
        circuit.add_node(name("Second"), OpType::Xor, 8);
        let first = circuit.nodes[0].id;
        let second = circuit.nodes[1].id;

        circuit.remove_node(first);
        circuit.add_node(name("Third"), OpType::Xor, 8);
        let third = circuit.nodes[1].id;
        assert_ne!(third, second);

        let mut circuit = Circuit::from_json(&circuit.to_json());
        circuit.remove_node(second);
        assert_eq!(circuit.nodes.len(), 1);
        assert_eq!(circuit.nodes[0].id, third);
    }

    #[test]
    fn test_removed_connection_stops_propagating() {
        let mut circuit = Circuit::new(name("Disconnect"));
        circuit.add_node(name("Source"), OpType::Xor, 8);
        circuit.add_node(name("Target"), OpType::Xor, 8);
        let source = circuit.nodes[0].outputs[0];
        let target = circuit.nodes[1].inputs[0];
        let source_input = circuit.nodes[0].inputs[0];
        circuit.add_connection(source, target);
        circuit.get_port_mut(source_input).unwrap().set_data(vec![3]);
        assert_eq!(circuit.pull_data(target).unwrap(), vec![3]);

        circuit.remove_connection(source, target);
        circuit.get_port_mut(target).unwrap().set_data(vec![7]);
        assert_eq!(circuit.pull_data(target).unwrap(), vec![7]);
        assert!(circuit.connections.is_empty());
    }

    #[test]
    fn test_circular_feedback_loop() {
        let mut circuit = Circuit::new(name("Feedback Loop"));
        
        circuit.add_node(name("A"), OpType::Xor, 8); 
        circuit.add_node(name("B"), OpType::Xor, 8); 

        circuit.add_connection(2, 3);
        circuit.add_connection(5, 1);

        circuit.get_port_mut(0).unwrap().set_data(vec![0xAA]);
        circuit.get_port_mut(4).unwrap().set_data(vec![0x55]);

        for _ in 0..5 {
            circuit.run_node(0).unwrap();
            circuit.run_node(1).unwrap();
            circuit.propagate_connections();
        }

        assert!(circuit.get_port_data(2).is_some());
        assert!(circuit.get_port_data(5).is_some());
    }
    
    #[test]
    fn test_massive_fan_out() {
        let mut circuit = Circuit::new(name("Fan Out"));
        
        circuit.add_node(name("Source"), OpType::Xor, 16); 
        let source_out_id = circuit.nodes[0].outputs[0]; 
        
        let mut target_input_ids = Vec::new();

        for i in 0..10 {
            circuit.add_node(format!("Target_{}", i), OpType::Xor, 16);
            let last_idx = circuit.nodes.len() - 1;
            let in_id = circuit.nodes[last_idx].inputs[0];
            
            target_input_ids.push(in_id);
            circuit.add_connection(source_out_id, in_id);
        }

        let secret_data = vec![0xDE, 0xAD];
        circuit.get_port_mut(source_out_id).unwrap().set_data(secret_data.clone());

        circuit.propagate_connections();

        for id in target_input_ids {
            let actual_data = circuit.get_port_data(id).expect("Target port should exist");
            assert_eq!(actual_data, secret_data);
        }
    }

    #[test]
    fn test_demand_driven_auto_compute() {
        let mut circuit = Circuit::new(name("AutoCompute"));

        circuit.add_node(name("Stage1"), OpType::Xor, 8); 
        circuit.add_node(name("Stage2"), OpType::Xor, 8); 
        circuit.add_connection(2, 3);

        circuit.get_port_mut(0).unwrap().set_data(vec![0x01]);
        circuit.get_port_mut(1).unwrap().set_data(vec![0x02]);
        circuit.get_port_mut(4).unwrap().set_data(vec![0x04]);

        let final_result = circuit.pull_data(5).unwrap();

        assert_eq!(final_result, vec![0x07]);
        
        let intermediate = circuit.get_port_data(2).unwrap();
        assert_eq!(intermediate, vec![0x03]);
    }

    #[test]
    fn test_diamond_dependency() {
        let mut circuit = Circuit::new(name("Diamond"));

        circuit.add_node(name("A"), OpType::Xor, 8);
        circuit.add_node(name("B"), OpType::Xor, 8);

        circuit.add_connection(2, 3);
        circuit.add_connection(2, 4);

        circuit.get_port_mut(0).unwrap().set_data(vec![0x55]);
        circuit.get_port_mut(1).unwrap().set_data(vec![0xAA]);

        let result = circuit.pull_data(5).unwrap();
        assert_eq!(result, vec![0x00]);
    }

    #[test]
    fn test_pull_recursion_safety() {
        let mut circuit = Circuit::new(name("LoopSafe"));

        circuit.add_node(name("SelfLooper"), OpType::Xor, 8); 
        circuit.add_connection(2, 0);

        circuit.get_port_mut(1).unwrap().set_data(vec![0x01]);

        let result = circuit.pull_data(2).unwrap();
        
        // Ensure result exists and has correct byte length (8 bits = 1 byte)
        assert!(result.len() == 1);
    }

    #[test]
    fn test_iterate_with_pull_logic() {
        let mut circuit = Circuit::new(name("IterateTest"));

        circuit.add_node(name("N0"), OpType::Xor, 8); 
        circuit.add_node(name("N1"), OpType::Xor, 8); 
        circuit.add_node(name("N2"), OpType::Xor, 8); 

        circuit.add_connection(2, 3);
        circuit.add_connection(5, 6);

        circuit.get_port_mut(0).unwrap().set_data(vec![0x10]);
        circuit.get_port_mut(1).unwrap().set_data(vec![0x01]);

        circuit.iterate().unwrap();

        let result = circuit.get_port_data(8).unwrap();
        assert_eq!(result, vec![0x11]);
    }

    #[test]
    fn test_dynamic_caesar_op() {
        let mut circuit = Circuit::new(name("DynamicCaesar"));
        
        circuit.add_node(name("C1"), OpType::Caesar, 8);
        
        let in_data = 0;
        let in_shift = 1;
        let out_port = 2;

        circuit.get_port_mut(in_data).unwrap().set_data(vec![65]); // 'A'
        circuit.get_port_mut(in_shift).unwrap().set_data(vec![5]);

        let result = circuit.pull_data(out_port).unwrap();
        
        assert_eq!(result[0], 70); // 'F'
    }

    #[test]
    fn test_vigenere_as_universal_shift() {
        let mut circuit = Circuit::new("Universal".into());
        // Spec: [base, base, 16] -> [base]
        circuit.add_node("V1".into(), OpType::Vigenere, 40);

        let (in_p, key_p, len_p) = (0, 1, 2); // IDs 0, 1, 2 are inputs; 3 is output

        // 1. Data (5 bytes)
        circuit.get_port_mut(in_p).unwrap().set_data(b"HELLO".to_vec());
        
        // 2. Key (Must be 5 bytes to match base_width 40)
        circuit.get_port_mut(key_p).unwrap().set_data(vec![1, 1, 1, 1, 1]); 
        
        // 3. Length (2 bytes for u16)
        circuit.get_port_mut(len_p).unwrap().set_data(vec![1, 0]); // Length = 1

        let result = circuit.pull_data(3).unwrap(); // Output ID is now 3
        assert_eq!(String::from_utf8_lossy(&result), "IFMMP");
    }

    #[test]
    fn test_big_data_processing() {
        let mut circuit = Circuit::new("BigDataEngine".into());
        let bit_width: u16 = 10000; 
        let byte_width = (bit_width / 8) as usize;
        
        circuit.add_node("Vigenere_1".into(), OpType::Vigenere, bit_width);

        let (in_p, key_p, len_p, out_p) = (0, 1, 2, 3);

        let mut in_port = Port::new(in_p, bit_width);
        in_port.fill_random();
        let original_bytes = in_port.get_data().clone();
        
        // Key must match bit_width (1250 bytes)
        let mut key_vec = vec![0u8; byte_width];
        key_vec[0] = 5; // Set first byte to 5
        
        // Set Length to 1 so it cycles that '5' across the whole 1250 bytes
        let len_vec = 1u16.to_le_bytes().to_vec();

        circuit.get_port_mut(in_p).unwrap().set_data(original_bytes.clone());
        circuit.get_port_mut(key_p).unwrap().set_data(key_vec);
        circuit.get_port_mut(len_p).unwrap().set_data(len_vec);

        let result_bytes = circuit.pull_data(out_p).unwrap();

        for (i, &byte) in result_bytes.iter().enumerate() {
            assert_eq!(byte, original_bytes[i].wrapping_add(5));
        }
    }

    #[test]
    fn test_proper_vigenere_repetition() {
        let mut circuit = Circuit::new("RepetitionTest".into());
        circuit.add_node("V1".into(), OpType::Vigenere, 40);

        let (in_p, key_p, len_p, out_p) = (0, 1, 2, 3);

        circuit.get_port_mut(in_p).unwrap().set_data(b"HELLO".to_vec());
        
        // Key: [1, 2, 0, 0, 0] (5 bytes)
        // Length: 2
        // H+1, E+2, L+1, L+2, O+1
        circuit.get_port_mut(key_p).unwrap().set_data(vec![1, 2, 0, 0, 0]); 
        circuit.get_port_mut(len_p).unwrap().set_data(vec![2, 0]); 

        let result = circuit.pull_data(out_p).unwrap();
        
        // H(72)+1=73(I), E(69)+2=71(G), L(76)+1=77(M), L(76)+2=78(N), O(79)+1=80(P)
        assert_eq!(String::from_utf8_lossy(&result), "IGMNP");
    }

    fn hex_to_bytes(hex: &str) -> Vec<u8> {
        assert_eq!(hex.len() % 2, 0);
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn test_rsa_oaep_nodes_cache_ciphertext_and_report_errors() {
        let (private, public) = crate::public_key::generate_rsa_keypair(2048).unwrap();
        let mut circuit = Circuit::new(name("RSA"));
        circuit.try_add_node(name("Encrypt"), OpType::RsaOaep {
            modulus_bytes: 256, key_bytes: public.len() as u16, decrypt: false,
        }, 40).unwrap();
        circuit.try_add_node(name("Decrypt"), OpType::RsaOaep {
            modulus_bytes: 256, key_bytes: private.len() as u16, decrypt: true,
        }, 40).unwrap();
        let enc = circuit.nodes[0].clone();
        let dec = circuit.nodes[1].clone();
        circuit.set_port_data(enc.inputs[0], b"hello".to_vec()).unwrap();
        circuit.set_port_data(enc.inputs[1], public.clone()).unwrap();
        circuit.set_port_data(dec.inputs[1], private.clone()).unwrap();
        circuit.add_connection(enc.outputs[0], dec.inputs[0]);
        let ciphertext = circuit.pull_data(enc.outputs[0]).unwrap();
        assert_eq!(circuit.pull_data(enc.outputs[0]).unwrap(), ciphertext);
        assert_eq!(circuit.pull_data(dec.outputs[0]).unwrap(), b"hello");
        circuit.try_add_node(name("Wrong size"), OpType::RsaOaep {
            modulus_bytes: 256, key_bytes: private.len() as u16, decrypt: true,
        }, 32).unwrap();
        let wrong_size = circuit.nodes[2].clone();
        circuit.set_port_data(wrong_size.inputs[0], ciphertext.clone()).unwrap();
        circuit.set_port_data(wrong_size.inputs[1], private).unwrap();
        assert!(circuit.pull_data(wrong_size.outputs[0]).unwrap_err().contains("length"));
        assert!(!circuit.ports.iter().find(|port| port.id == wrong_size.outputs[0]).unwrap().valid);
        circuit.try_add_node(name("Wrong modulus"), OpType::RsaOaep {
            modulus_bytes: 384, key_bytes: public.len() as u16, decrypt: false,
        }, 40).unwrap();
        let wrong_modulus = circuit.nodes[3].clone();
        circuit.set_port_data(wrong_modulus.inputs[1], public).unwrap();
        assert!(circuit.pull_data(wrong_modulus.outputs[0]).unwrap_err().contains("key size"));
        circuit.set_port_data(enc.inputs[0], b"hello".to_vec()).unwrap();
        assert_ne!(circuit.pull_data(enc.outputs[0]).unwrap(), ciphertext);
        assert_eq!(circuit.pull_data(dec.outputs[0]).unwrap(), b"hello");
        circuit.set_port_data(enc.inputs[0], b"world".to_vec()).unwrap();
        assert!(!circuit.ports.iter().find(|port| port.id == dec.outputs[0]).unwrap().valid);
        assert_eq!(circuit.pull_data(dec.outputs[0]).unwrap(), b"world");
        circuit.remove_connection(enc.outputs[0], dec.inputs[0]);
        circuit.set_port_data(dec.inputs[0], vec![0; 256]).unwrap();
        assert!(circuit.pull_data(dec.outputs[0]).is_err());
        assert!(!circuit.ports.iter().find(|port| port.id == dec.outputs[0]).unwrap().valid);
        assert!(circuit.try_add_node(name("Too long"), OpType::RsaOaep {
            modulus_bytes: 256, key_bytes: 294, decrypt: false,
        }, 191 * 8).is_err());
    }

    #[test]
    fn test_x25519_nodes_derive_matching_shared_secrets() {
        let (alice_private, _) = crate::public_key::generate_x25519_keypair().unwrap();
        let (bob_private, _) = crate::public_key::generate_x25519_keypair().unwrap();
        let mut circuit = Circuit::new(name("ECDH"));
        for op in [OpType::X25519Public, OpType::X25519Public, OpType::X25519Shared, OpType::X25519Shared] {
            circuit.try_add_node(name("X25519"), op, 8).unwrap();
        }
        let alice_public = circuit.nodes[0].clone();
        let bob_public = circuit.nodes[1].clone();
        let alice_shared = circuit.nodes[2].clone();
        let bob_shared = circuit.nodes[3].clone();
        circuit.set_port_data(alice_public.inputs[0], alice_private.clone()).unwrap();
        circuit.set_port_data(bob_public.inputs[0], bob_private.clone()).unwrap();
        circuit.set_port_data(alice_shared.inputs[0], alice_private).unwrap();
        circuit.set_port_data(bob_shared.inputs[0], bob_private).unwrap();
        circuit.add_connection(bob_public.outputs[0], alice_shared.inputs[1]);
        circuit.add_connection(alice_public.outputs[0], bob_shared.inputs[1]);
        assert_eq!(circuit.pull_data(alice_shared.outputs[0]).unwrap(),
            circuit.pull_data(bob_shared.outputs[0]).unwrap());
        circuit.remove_connection(bob_public.outputs[0], alice_shared.inputs[1]);
        circuit.set_port_data(alice_shared.inputs[1], vec![0; 32]).unwrap();
        assert!(circuit.pull_data(alice_shared.outputs[0]).is_err());
        assert!(!circuit.ports.iter().find(|port| port.id == alice_shared.outputs[0]).unwrap().valid);
    }

    #[test]
    fn test_block_cipher_nodes_and_padding_errors() {
        use crate::symmetric::{self, BlockCipherAlgorithm as Alg, BlockMode as Mode, PaddingMode as Pad};
        let mut circuit = Circuit::new(name("Block"));
        let encrypt = OpType::BlockCipher { algorithm: Alg::Aes128, mode: Mode::Ecb, padding: Pad::None, decrypt: false };
        circuit.try_add_node(name("Encrypt"), encrypt, 128).unwrap();
        let node = circuit.nodes[0].clone();
        circuit.get_port_mut(node.inputs[0]).unwrap().set_data(hex_to_bytes("00112233445566778899aabbccddeeff"));
        circuit.get_port_mut(node.inputs[1]).unwrap().set_data(hex_to_bytes("000102030405060708090a0b0c0d0e0f"));
        assert_eq!(circuit.pull_data(node.outputs[0]).unwrap(), hex_to_bytes("69c4e0d86a7b0430d8cdb78070b4c55a"));

        let decrypt = OpType::BlockCipher { algorithm: Alg::Aes128, mode: Mode::Cbc, padding: Pad::Pkcs7, decrypt: true };
        circuit.try_add_node(name("Decrypt"), decrypt.clone(), 15 * 8).unwrap();
        let node = circuit.nodes[1].clone();
        let key = [0; 16];
        let iv = [0; 16];
        let ciphertext = symmetric::encrypt_mode(Alg::Aes128, Mode::Cbc, Pad::Pkcs7, &key, Some(&iv), b"fifteen bytes!!").unwrap();
        circuit.get_port_mut(node.inputs[0]).unwrap().set_data(ciphertext);
        assert_eq!(circuit.pull_data(node.outputs[0]).unwrap(), b"fifteen bytes!!");
        let invalid = symmetric::encrypt_mode(Alg::Aes128, Mode::Cbc, Pad::None, &key, Some(&iv), &[0; 16]).unwrap();
        circuit.get_port_mut(node.inputs[0]).unwrap().set_data(invalid);
        assert!(circuit.pull_data(node.outputs[0]).is_err());
        let output = circuit.ports.iter().find(|port| port.id == node.outputs[0]).unwrap();
        assert!(!output.valid);
        assert_eq!(output.data, vec![0; 15]);
        let short = symmetric::encrypt_mode(Alg::Aes128, Mode::Cbc, Pad::Pkcs7, &key, Some(&iv), b"x").unwrap();
        circuit.get_port_mut(node.inputs[0]).unwrap().set_data(short);
        assert!(circuit.pull_data(node.outputs[0]).unwrap_err().contains("length"));
        assert!(circuit.try_add_node(name("Bad"), OpType::BlockCipher {
            algorithm: Alg::Aes128, mode: Mode::Ctr, padding: Pad::Pkcs7, decrypt: false
        }, 128).is_err());
        assert!(circuit.try_add_node(name("Too big"), decrypt, 8191 * 8).is_err());
    }

    #[test]
    fn test_gcm_nodes_propagate_authentication_failures() {
        use crate::symmetric::{self, AesGcmAlgorithm as Alg};
        let mut circuit = Circuit::new(name("GCM"));
        circuit.try_add_node(name("Decrypt"), OpType::AesGcm {
            algorithm: Alg::Aes128Gcm, aad_bytes: 3, decrypt: true,
        }, 128).unwrap();
        circuit.try_add_node(name("Downstream"), OpType::Not, 128).unwrap();
        let cipher = circuit.nodes[0].clone();
        let downstream = circuit.nodes[1].clone();
        circuit.add_connection(cipher.outputs[0], downstream.inputs[0]);
        let key = [0; 16];
        let nonce = [0; 12];
        let plaintext = [0x42; 16];
        let encrypted = symmetric::aes_gcm_encrypt(Alg::Aes128Gcm, &key, &nonce, b"aad", &plaintext).unwrap();
        for (port, data) in cipher.inputs.iter().zip([
            encrypted.ciphertext.clone(), key.to_vec(), nonce.to_vec(), b"aad".to_vec(), encrypted.tag.to_vec()
        ]) {
            circuit.get_port_mut(*port).unwrap().set_data(data);
        }
        assert_eq!(circuit.pull_data(downstream.outputs[0]).unwrap(), vec![!0x42; 16]);
        let mut bad_tag = encrypted.tag;
        bad_tag[0] ^= 1;
        circuit.set_port_data(cipher.inputs[4], bad_tag.to_vec()).unwrap();
        assert!(!circuit.ports.iter().find(|port| port.id == cipher.outputs[0]).unwrap().valid);
        assert!(!circuit.ports.iter().find(|port| port.id == downstream.outputs[0]).unwrap().valid);
        assert!(circuit.pull_data(downstream.outputs[0]).unwrap_err().to_lowercase().contains("auth"));
        for id in [cipher.outputs[0], downstream.outputs[0]] {
            let port = circuit.ports.iter().find(|port| port.id == id).unwrap();
            assert!(!port.valid);
            assert_eq!(port.data, vec![0; 16]);
        }
        circuit.remove_connection(cipher.outputs[0], downstream.inputs[0]);
        assert_eq!(circuit.pull_data(downstream.outputs[0]).unwrap(), vec![0xff; 16]);
        circuit.add_connection(cipher.outputs[0], downstream.inputs[0]);
        circuit.get_port_mut(cipher.inputs[4]).unwrap().set_data(encrypted.tag.to_vec());
        assert_eq!(circuit.pull_data(downstream.outputs[0]).unwrap(), vec![!0x42; 16]);
        circuit.add_connection(cipher.outputs[0], cipher.inputs[0]);
        assert!(circuit.pull_data(cipher.outputs[0]).is_err());
        assert!(!circuit.ports.iter().find(|port| port.id == cipher.outputs[0]).unwrap().valid);
    }

    #[test]
    fn test_symmetric_node_variants_round_trip() {
        use crate::symmetric::{AesGcmAlgorithm as Gcm, BlockCipherAlgorithm as Alg, BlockMode as Mode, PaddingMode as Pad};
        for algorithm in [Alg::Aes128, Alg::Aes192, Alg::Aes256, Alg::Des, Alg::DoubleDes] {
            for mode in [Mode::Ecb, Mode::Cbc, Mode::Ctr, Mode::Pcbc] {
                for padding in [Pad::None, Pad::Pkcs7] {
                    if mode == Mode::Ctr && padding == Pad::Pkcs7 { continue; }
                    let size = if padding == Pad::Pkcs7 { algorithm.block_len() + 1 }
                        else if mode == Mode::Ctr { 5 } else { algorithm.block_len() * 2 };
                    let message = vec![0x42; size];
                    let mut circuit = Circuit::new(name("Round trip"));
                    for decrypt in [false, true] {
                        circuit.try_add_node(name("Cipher"), OpType::BlockCipher {
                            algorithm, mode, padding, decrypt,
                        }, (size * 8) as u16).unwrap();
                    }
                    let enc = circuit.nodes[0].clone();
                    let dec = circuit.nodes[1].clone();
                    circuit.get_port_mut(enc.inputs[0]).unwrap().set_data(message.clone());
                    circuit.add_connection(enc.outputs[0], dec.inputs[0]);
                    assert_eq!(circuit.pull_data(dec.outputs[0]).unwrap(), message, "{algorithm:?} {mode:?} {padding:?}");
                }
            }
        }
        for algorithm in [Gcm::Aes128Gcm, Gcm::Aes192Gcm, Gcm::Aes256Gcm] {
            let mut circuit = Circuit::new(name("GCM round trip"));
            for decrypt in [false, true] {
                circuit.try_add_node(name("GCM"), OpType::AesGcm { algorithm, aad_bytes: 3, decrypt }, 40).unwrap();
            }
            let enc = circuit.nodes[0].clone();
            let dec = circuit.nodes[1].clone();
            circuit.get_port_mut(enc.inputs[0]).unwrap().set_data(b"hello".to_vec());
            circuit.get_port_mut(enc.inputs[3]).unwrap().set_data(b"aad".to_vec());
            circuit.get_port_mut(dec.inputs[3]).unwrap().set_data(b"aad".to_vec());
            circuit.add_connection(enc.outputs[0], dec.inputs[0]);
            circuit.add_connection(enc.outputs[1], dec.inputs[4]);
            assert_eq!(circuit.pull_data(dec.outputs[0]).unwrap(), b"hello", "{algorithm:?}");
        }
    }

    fn run_hash_kat(op: OpType, msg: &[u8]) -> Vec<u8> {
        let mut circuit = Circuit::new(name("HashKAT"));
        let width = (msg.len() * 8) as u16;
        circuit.try_add_node(name("H"), op, width).unwrap();
        let in_port = circuit.nodes[0].inputs[0];
        let out_port = circuit.nodes[0].outputs[0];
        circuit.get_port_mut(in_port).unwrap().set_data(msg.to_vec());
        circuit.pull_data(out_port).unwrap()
    }

    #[test]
    fn test_fixed_hash_known_answer_vectors() {
        let cases: Vec<(OpType, &[u8], &str)> = vec![
            (OpType::Md5, b"", "d41d8cd98f00b204e9800998ecf8427e"),
            (OpType::Md5, b"abc", "900150983cd24fb0d6963f7d28e17f72"),
            (OpType::Sha1, b"", "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
            (OpType::Sha1, b"abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
            (OpType::Sha256, b"", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            (OpType::Sha256, b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            (OpType::Sha512, b"", "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"),
            (OpType::Sha512, b"abc", "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"),
            (OpType::Sha3_224, b"", "6b4e03423667dbb73b6e15454f0eb1abd4597f9a1b078e3f5b5a6bc7"),
            (OpType::Sha3_224, b"abc", "e642824c3f8cf24ad09234ee7d3c766fc9a3a5168d0c94ad73b46fdf"),
            (OpType::Sha3_256, b"", "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"),
            (OpType::Sha3_256, b"abc", "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"),
            (OpType::Sha3_384, b"", "0c63a75b845e4f7d01107d852e4c2485c51a50aaaa94fc61995e71bbee983a2ac3713831264adb47fb6bd1e058d5f004"),
            (OpType::Sha3_384, b"abc", "ec01498288516fc926459f58e2c6ad8df9b473cb0fc08c2596da7cf0e49be4b298d88cea927ac7f539f1edf228376d25"),
            (OpType::Sha3_512, b"", "a69f73cca23a9ac5c8b567dc185a756e97c982164fe25859e0d1dcc1475c80a615b2123af1f5f94c11e3e9402c3ac558f500199d95b6d3e301758586281dcd26"),
            (OpType::Sha3_512, b"abc", "b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0"),
        ];

        for (op, msg, expected_hex) in cases {
            assert_eq!(run_hash_kat(op.clone(), msg), hex_to_bytes(expected_hex), "failed for {op:?}");
        }
    }

    #[test]
    fn test_shake_variable_output_known_answer_vectors() {
        assert_eq!(
            run_hash_kat(OpType::Shake128 { output_bytes: 16 }, b""),
            hex_to_bytes("7f9c2ba4e88f827d616045507605853e")
        );
        assert_eq!(
            run_hash_kat(OpType::Shake128 { output_bytes: 32 }, b"abc"),
            hex_to_bytes("5881092dd818bf5cf8a3ddb793fbcba74097d5c526a6d35f97b83351940f2cc8")
        );
        assert_eq!(
            run_hash_kat(OpType::Shake256 { output_bytes: 32 }, b""),
            hex_to_bytes("46b9dd2b0ba88d13233b3feb743eeb243fcd52ea62b81b82b50c27646ed5762f")
        );
        assert_eq!(
            run_hash_kat(OpType::Shake256 { output_bytes: 16 }, b"abc"),
            hex_to_bytes("483366601360a8771c6863080cc4114d")
        );
        assert_eq!(
            run_hash_kat(OpType::Shake256 { output_bytes: 32 }, b"abc"),
            hex_to_bytes("483366601360a8771c6863080cc4114d8db44530f8f1e1ee4f94ea37e78b5739")
        );
    }

    #[test]
    fn test_hmac_sha256_known_answer_vectors() {
        let cases: Vec<(&[u8], &[u8], &str)> = vec![
            (
                b"Hi There",
                &[0x0bu8; 20],
                "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
            ),
            (
                b"what do ya want for nothing?",
                b"Jefe",
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
            ),
            (
                b"",
                b"",
                "b613679a0814d9ec772f95d778c35fc5ff1697c493715653c6c712144292c5ad",
            ),
        ];

        for (msg, key, expected_hex) in cases {
            let mut circuit = Circuit::new(name("HmacKAT"));
            circuit
                .try_add_node(
                    name("HMAC"),
                    OpType::HmacSha256 {
                        key_bytes: key.len() as u16,
                    },
                    (msg.len() * 8) as u16,
                )
                .unwrap();
            let msg_port = circuit.nodes[0].inputs[0];
            let key_port = circuit.nodes[0].inputs[1];
            let out_port = circuit.nodes[0].outputs[0];
            assert_eq!(circuit.ports.iter().find(|p| p.id == msg_port).unwrap().width, (msg.len() * 8) as u16);
            assert_eq!(circuit.ports.iter().find(|p| p.id == key_port).unwrap().width, (key.len() * 8) as u16);
            circuit.get_port_mut(msg_port).unwrap().set_data(msg.to_vec());
            circuit.get_port_mut(key_port).unwrap().set_data(key.to_vec());
            assert_eq!(circuit.pull_data(out_port).unwrap(), hex_to_bytes(expected_hex));
        }
    }

    #[test]
    fn test_hash_and_hmac_validation_boundaries() {
        let mut circuit = Circuit::new(name("Validation"));
        assert!(circuit.try_add_node(name("BadShake0"), OpType::Shake128 { output_bytes: 0 }, 8).is_err());
        assert!(circuit.try_add_node(name("BadShakeMax"), OpType::Shake256 { output_bytes: 8192 }, 8).is_err());
        assert!(circuit.try_add_node(name("BadHmacMax"), OpType::HmacSha256 { key_bytes: 8192 }, 8).is_err());
        assert!(circuit.try_add_node(name("BadHmacVerifyMax"), OpType::HmacSha256Verify { key_bytes: 8192 }, 8).is_err());
        assert!(circuit.try_add_node(name("Unaligned"), OpType::Sha256, 12).is_err());

        assert!(circuit.try_add_node(name("OkShakeMin"), OpType::Shake128 { output_bytes: 1 }, 0).is_ok());
        assert!(circuit.try_add_node(name("OkShakeMax"), OpType::Shake256 { output_bytes: 8191 }, 8).is_ok());
        assert!(circuit.try_add_node(name("OkHmacMin"), OpType::HmacSha256 { key_bytes: 0 }, 0).is_ok());
        assert!(circuit.try_add_node(name("OkHmacMax"), OpType::HmacSha256 { key_bytes: 8191 }, 8).is_ok());
        assert!(circuit.try_add_node(name("OkHmacVerifyMin"), OpType::HmacSha256Verify { key_bytes: 0 }, 0).is_ok());
        assert!(circuit.try_add_node(name("OkHmacVerifyMax"), OpType::HmacSha256Verify { key_bytes: 8191 }, 8).is_ok());
    }

    #[test]
    fn test_hmac_sha256_verify_valid_and_invalid_tags() {
        let valid_cases: Vec<(&[u8], &[u8], &str)> = vec![
            (
                b"Hi There",
                &[0x0bu8; 20],
                "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
            ),
            (
                b"",
                b"",
                "b613679a0814d9ec772f95d778c35fc5ff1697c493715653c6c712144292c5ad",
            ),
        ];

        for (msg, key, expected_hex) in valid_cases {
            let mut circuit = Circuit::new(name("HmacVerify"));
            circuit
                .try_add_node(
                    name("Verify"),
                    OpType::HmacSha256Verify {
                        key_bytes: key.len() as u16,
                    },
                    (msg.len() * 8) as u16,
                )
                .unwrap();

            let msg_port = circuit.nodes[0].inputs[0];
            let key_port = circuit.nodes[0].inputs[1];
            let tag_port = circuit.nodes[0].inputs[2];
            let out_port = circuit.nodes[0].outputs[0];

            assert_eq!(circuit.ports.iter().find(|p| p.id == tag_port).unwrap().width, 256);
            assert_eq!(circuit.ports.iter().find(|p| p.id == out_port).unwrap().width, 8);

            let valid_tag = hex_to_bytes(expected_hex);
            circuit.get_port_mut(msg_port).unwrap().set_data(msg.to_vec());
            circuit.get_port_mut(key_port).unwrap().set_data(key.to_vec());
            circuit.get_port_mut(tag_port).unwrap().set_data(valid_tag.clone());
            assert_eq!(circuit.pull_data(out_port).unwrap(), vec![1]);

            let mut invalid_tag = valid_tag;
            invalid_tag[0] ^= 0x01;
            circuit.get_port_mut(tag_port).unwrap().set_data(invalid_tag);
            assert_eq!(circuit.pull_data(out_port).unwrap(), vec![0]);
        }
    }
}

# Circuit operation inventory

The lessons introduce more concepts than the sandbox currently supports. This inventory groups those concepts into possible future circuit operations; a lesson mentioning an algorithm does not mean the sandbox implements it. See the linked lessons for their explanations.

## Available now

- **Data Input:** supplies bytes entered as hexadecimal, binary, octal, decimal bytes, UTF-8 text, or Base64.
- **XOR, AND, OR, and NOT:** combine or invert bits. Choose their byte width in the palette before adding them.
- **Bit and byte operations:** modular addition, equal-width concatenation, left and right shifts, and left and right rotations. These interpret data as big-endian bytes; shift and rotation counts use a two-byte big-endian input. Addition wraps at the selected width.
- **S-Box:** substitutes one byte using the AES table.
- **Caesar and Vigenere:** educational text nodes encrypt and decrypt ASCII letters while preserving case and other bytes. Vigenere advances its key only for letters. Older byte-based shift nodes remain available separately.
- **Symmetric ciphers:** AES-128/192/256, DES, and double DES with ECB, CBC, CTR, or PCBC; AES-GCM is also available with authentication. DES, double DES, ECB, and PCBC are educational, not recommended for protecting data.
- **Hash functions:** MD5, SHA-1, SHA-256, SHA-512, SHA3-224/256/384/512, and SHAKE128/256.
- **Message authentication:** HMAC-SHA-256 tag generation and verification. The verification node outputs `01` for a valid tag and `00` otherwise.
- **Public-key operations:** RSA-OAEP encryption and decryption, X25519 key agreement, BIP-340 Schnorr signatures, and DSA signatures.

A data node accepts between 1 and 8191 bytes and changes its output width to fit its value. Wires require matching port widths, and an existing wire must be removed before a value can be changed to an incompatible size. Logic gate, text cipher, and hash-node sizes can be chosen when adding a node; the older byte-shift cipher nodes have fixed widths.

For text cipher, hash, and HMAC nodes, choose the message size before adding the node. Text ciphers also need a direction and a shift or alphabetic key. SHAKE needs an output size, and HMAC needs a key size; these settings apply to new nodes only. Zero-byte messages and HMAC keys are supported, and the inspector shows those ports as empty. Classical ciphers, MD5, and SHA-1 are included for historical lessons, not for new security-sensitive uses.

For symmetric nodes, set the plaintext size even when decrypting. ECB, CBC, and PCBC can use no padding or PKCS#7; without padding, the size must be a nonzero multiple of the cipher's block size. CTR does not use padding. PKCS#7 decryption reports an error if the padding or resulting size is wrong. GCM uses a 12-byte nonce, a 16-byte tag, and optionally associated data; authentication failures are shown instead of plaintext. Never reuse a nonce with the same GCM key.

The public-key palette can generate RSA, X25519, Schnorr, and DSA pairs as data nodes or accept manually supplied keys. RSA uses SPKI DER public keys and unencrypted PKCS#8 DER private keys; select the modulus size, exact DER key length, and plaintext length when adding a node. Encryption results remain stable until an input or its wiring changes. X25519 uses 32-byte keys and rejects non-contributory peers; its shared secret should be passed through a suitable key-derivation function before use as a key. RSA generation requires HTTPS or localhost. This sandbox displays key material and is for learning, not for real private keys.

Schnorr uses BIP-340 on secp256k1: 32-byte private and x-only public keys and 64-byte signatures. DSA uses SHA-256, PKCS#8 DER private keys, SPKI DER public keys, and fixed-width concatenated signature components (`r || s`): 56 bytes for 2048/224 keys or 64 bytes for 2048/256 and 3072/256 keys. Generated DSA keys use 2048/256; generating parameters can take a while, but runs in a worker and can be cancelled by clearing the canvas. For imported keys, enter their exact DER length and the corresponding signature size before adding a node. Verification produces `01` for a valid signature and `00` for an invalid one; malformed keys or signature encodings produce an error. Randomized signatures remain stable until an input or its wiring changes. DSA is included for historical study, not recommended for new systems.

## Building blocks to consider

- **Representations:** additional base conversions and text encodings. See [data representation](../frontend/app/chapters/info/data.js).
- **Cipher structures and AES internals:** substitution-permutation and Feistel networks; finite-field arithmetic, ShiftRows, MixColumns, AddRoundKey, RotWord, SubWord, and round constants. See [AES theory](../frontend/app/chapters/aes/theory.js) and [block cipher practice](../frontend/app/chapters/blocks/practice.js).
- **Hash internals:** word operations, compression, SHA-256's choose and majority functions, and sponge absorb/squeeze steps. See [hash theory](../frontend/app/chapters/hash/theory.js) and [sponge theory](../frontend/app/chapters/hash/theory_sponge.js).
- **Formatting:** PKCS#7, message-length and sponge padding, and elliptic-curve point encoding. See [block cipher theory](../frontend/app/chapters/blocks/theory.js), [hash theory](../frontend/app/chapters/hash/theory.js), and [elliptic-curve practice](../frontend/app/chapters/ecc/practice.js).
- **Arithmetic:** modular arithmetic, exponentiation, greatest common divisors, modular inverses, Euler's totient, the Chinese remainder theorem, and elliptic-curve point operations. See [RSA theory](../frontend/app/chapters/rsa/theory.js) and [elliptic-curve theory](../frontend/app/chapters/ecc/theory.js).

## Complete algorithms and constructions to consider

- **Hash constructions:** Merkle-Damgard and sponge construction demonstrations. See [hash theory](../frontend/app/chapters/hash/theory.js) and [sponge theory](../frontend/app/chapters/hash/theory_sponge.js).
- **Other symmetric constructions:** stream ciphers, pseudorandom generators, and Ascon. See [XOR theory](../frontend/app/chapters/xor/theory.js) and [sponge theory](../frontend/app/chapters/hash/theory_sponge.js).
- **Message authentication:** additional MAC algorithms. See the [MAC lab](../frontend/app/chapters/aes/ctf4.js).
- **Public-key algorithms:** textbook RSA, RSA-KEM, finite-field Diffie-Hellman, other ECDH variants, and ElGamal. See [RSA theory](../frontend/app/chapters/rsa/theory.js) and [discrete logarithm theory](../frontend/app/chapters/dlog/theory.js).

These are candidates for later stages, not a promise that each concept should become a standalone node. Complete algorithms need clearly defined inputs, outputs, sizes, and test vectors. Historical algorithms should be labeled as educational rather than recommended for protecting real data.

# The circuit engine

The circuit engine powers the sandbox's cryptographic circuits. It models a circuit as operations connected by wires: each operation has input and output ports that hold bytes. The browser presents the diagram, while the engine stores the circuit and calculates its values.

The engine is written in Rust under [`crypto-engine/`](../crypto-engine/) and built into WebAssembly so the browser can run it. It is separate from the [challenge engine](challenge-engine.md): a circuit experiment and a seeded CTF puzzle solve different problems, even when both demonstrate the same cryptographic idea.

## How a circuit runs

Most circuit behavior is in [`src/node.rs`](../crypto-engine/src/node.rs). It defines the available operations, their ports and widths, and how nodes and connections form a circuit. The current operations include data input, logic gates, substitution, byte-based shifts, hashes, and HMAC-SHA-256. The [operation inventory](circuit-operations.md) maps lesson concepts to the current sandbox and possible future additions.

The separate [`src/symmetric.rs`](../crypto-engine/src/symmetric.rs) module provides AES, DES, double DES, block modes, and AES-GCM for the sandbox. Decryption reports invalid padding, unexpected plaintext length, or failed authentication instead of returning a result. The circuit propagates those errors to dependent nodes and clears affected outputs; the inspector shows the error rather than displaying stale plaintext.

[`src/public_key.rs`](../crypto-engine/src/public_key.rs) supplies RSA-OAEP and X25519 operations. The browser generates RSA key pairs, while the engine generates X25519 pairs; generated keys become data nodes. RSA-OAEP encryption is randomized, so the circuit retains its result while its inputs are unchanged rather than encrypting again whenever the inspector refreshes. Invalid keys, failed decryption, and non-contributory X25519 peers are reported as errors and invalidate dependent outputs.

[`src/public_signatures.rs`](../crypto-engine/src/public_signatures.rs) supplies BIP-340 Schnorr and DSA signing and verification. The circuit also retains randomized signatures until their inputs or wiring change. DSA uses SHA-256 and DER-encoded keys; generation of its parameters runs in a browser worker because it can be slow. Signature verification outputs one byte and reports malformed inputs as errors.

When the browser asks for an output, the engine follows its connections back through the circuit to obtain the inputs it needs, then evaluates the operations along the way. It supports repeated rounds for feedback and uses recursion guards for cycles. Operation ports have fixed widths; a data input changes its output width to fit its value. Wires require matching widths, and an input accepts one wire. If a data-size change conflicts with a connected input, the change is rejected until the wire is removed.

The same file exposes a browser-facing interface to the circuit. [`main.js`](../frontend/app/main.js) starts the engine, and [`sandbox.js`](../frontend/app/sandbox.js) uses it as learners add, connect, and remove operations. The inspector reads and changes values through that interface. The visible editor and engine keep their separate states in sync when a node or wire is removed or the canvas is cleared.

## Where to make changes

To **change how an existing operation behaves**, start in `src/node.rs`. Check both its calculation and its input/output widths, then update the tests in [`src/lib.rs`](../crypto-engine/src/lib.rs). If its presentation or inputs change, check the sandbox and any lessons that use it as well.

To **add an operation**:

1. In `src/node.rs`, add the operation to the available types, define the number and width of its ports, and implement its calculation alongside the existing operations.
2. Make it available through the browser-facing circuit interface. To let learners add it in the sandbox, update the palette in [`index.html`](../frontend/app/index.html) and the operation metadata and placement logic in [`sandbox.js`](../frontend/app/sandbox.js).
3. Add focused circuit tests in `src/lib.rs`, run them, and rebuild the browser bundle with `./tools/build_crypto_engine.sh`. Then try creating and connecting the new operation in the sandbox.

The rebuild copies generated browser files into the frontend. Edit the Rust source rather than the generated `pkg/` or frontend bundle; see [the tooling guide](tools.md) for the full build flow.

## Checking changes

Run `bash tools/test_engine.sh` from the repository root. It runs the circuit engine's Rust tests, including calculations, propagation, serialization, cycles, and node removal. Also run the browser tests when changing how the sandbox and circuit interact.

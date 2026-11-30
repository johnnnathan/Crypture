# The circuit engine

The circuit engine powers the sandbox's cryptographic circuits. It models a circuit as operations connected by wires: each operation has input and output ports that hold bytes. The browser presents the diagram, while the engine stores the circuit and calculates its values.

The engine is written in Rust under [`crypto-engine/`](../crypto-engine/) and built into WebAssembly so the browser can run it. It is separate from the [challenge engine](challenge-engine.md): a circuit experiment and a seeded CTF puzzle solve different problems, even when both demonstrate the same cryptographic idea.

## How a circuit runs

Most circuit behavior is in [`src/node.rs`](../crypto-engine/src/node.rs). It defines the available operations, their ports and widths, and how nodes and connections form a circuit. The current operations include XOR, substitution, Caesar, and Vigenere.

When the browser asks for an output, the engine follows its connections back through the circuit to obtain the inputs it needs, then evaluates the operations along the way. It supports repeated rounds for feedback and uses recursion guards for cycles. Ports have fixed widths: a value with the wrong number of bytes is rejected rather than replacing the existing value.

The same file exposes a browser-facing interface to the circuit. [`main.js`](../frontend/app/main.js) starts the engine, and [`sandbox.js`](../frontend/app/sandbox.js) uses it as learners add and connect operations. The inspector reads and changes values through that interface. The visible editor and the engine are separate pieces of state: the Rust circuit has removal operations, but they are not currently exposed to the browser, so removing a visible node or wire does not remove it from the engine.

## Where to make changes

To **change how an existing operation behaves**, start in `src/node.rs`. Check both its calculation and its input/output widths, then update the tests in [`src/lib.rs`](../crypto-engine/src/lib.rs). If its presentation or inputs change, check the sandbox and any lessons that use it as well.

To **add an operation**:

1. In `src/node.rs`, add the operation to the available types, define the number and width of its ports, and implement its calculation alongside the existing operations.
2. Make it available through the browser-facing circuit interface. To let learners add it in the sandbox, update the palette in [`index.html`](../frontend/app/index.html) and the operation metadata and placement logic in [`sandbox.js`](../frontend/app/sandbox.js).
3. Add focused circuit tests in `src/lib.rs`, run them, and rebuild the browser bundle with `./tools/build_crypto_engine.sh`. Then try creating and connecting the new operation in the sandbox.

The rebuild copies generated browser files into the frontend. Edit the Rust source rather than the generated `pkg/` or frontend bundle; see [the tooling guide](tools.md) for the full build flow.

## Checking changes

Run `bash tools/test_engine.sh` from the repository root. It runs the circuit engine's Rust tests, including calculations, propagation, serialization, cycles, and node removal. These tests do not verify that the browser editor and circuit remain synchronized, so check the sandbox manually when changing their interaction.

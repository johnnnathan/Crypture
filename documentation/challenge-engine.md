# The challenge engine

The challenge engine creates puzzles and checks learners' answers. It contains two separate implementations: Rust challenges compiled for the browser, and Python challenges that can run in the browser or through the development server. Both use a seed, a number that allows the same challenge to be recreated for generation, interaction, and answer checking.

The lesson page is responsible for presenting a challenge and accepting an answer; the engine is responsible for generating the puzzle and evaluating the answer. Some challenges also provide interactive operations, such as asking an oracle about a ciphertext. See [the frontend guide](frontend.md) for the page side of this interaction.

## Rust challenges: from source to a lesson

Most challenge files are in [`challenge-engine/src/`](../challenge-engine/src/). [`traits.rs`](../challenge-engine/src/traits.rs) describes the shared expectations: generate a challenge from a seed, know the expected answer, and check a submission. Individual challenge files contain the actual puzzle behavior and may expose additional interactive operations.

During a build, [`build.rs`](../challenge-engine/build.rs) finds challenge files and creates the basic browser-facing generation and checking functions. [`lib.rs`](../challenge-engine/src/lib.rs) makes the modules available to the crate. The build script in [`tools/`](../tools/build_challenge_engine.sh) compiles the engine to WebAssembly and copies the result to the frontend. A lesson can then import those generated functions and use them directly; the [Caesar lesson](../frontend/app/chapters/caesar/ctf.js) is an example.

To **change a Rust challenge**, edit its source file, update its lesson if the presentation or interaction also changes, and run `./tools/build_challenge_engine.sh`. To **add one**, follow an existing challenge and the shared trait, register its module in `lib.rs`, and rebuild. The automatic build expects each non-helper challenge file to define `ChallengeStruct` with a `ciphertext` field; helper-only files must use the `h_` prefix. Add separate browser-facing operations when a puzzle needs more than basic generation and answer checking. JavaScript must pass Rust's 64-bit seeds as big integers, for example `0n` rather than `0`.

## Python challenges: discovery and delivery

Python challenge files live in [`challenge-engine/python/challenges/`](../challenge-engine/python/challenges/). [`base.py`](../challenge-engine/python/base.py) provides the common challenge behavior. [`registry.py`](../challenge-engine/python/registry.py) discovers challenge classes and recreates the requested challenge from its ID and seed.

For browser use, [`build_python_challenge_engine.sh`](../tools/build_python_challenge_engine.sh) makes a list of challenge files and copies the Python engine into the frontend. When a Python challenge is first used, `python-engine.js` starts Pyodide and loads those files. [`pyodide_bridge.py`](../challenge-engine/python/pyodide_bridge.py) receives the browser's requests, finds the challenge, calls it, and returns a result. The development server in [`server.py`](../challenge-engine/python/server.py) offers a separate HTTP interface; static deployments do not run that server.

To **change a Python challenge**, edit its source under `challenges/` and run `./tools/build_python_challenge_engine.sh` so the browser receives the updated copy. To **add one**, follow an existing challenge: give it a unique ID, generate the same puzzle for the same seed, and define its expected answer. Rebuild to include the new file in the generated list, then connect it to a lesson. Each request recreates the challenge, so an implementation cannot rely on instance state persisting between calls.

The browser helpers do not all return results the same way: loading a challenge returns its data and throws on bridge errors, while submitting an answer normally returns correctness and a message and can return an error field. The general-purpose method caller unwraps successful results and throws on bridge errors. Account for these differences when connecting a lesson.

## Important limitations

These are educational challenges, not a secure way to keep answers secret. The default Python payload only removes the flag; other attributes must be excluded explicitly if a page does not need them. More importantly, both Python dispatch paths allow public methods such as the answer method to be called, and browser-side code is visible to the learner. Filtering a payload does not make validation trustworthy.

Two challenges exist in both languages, and the versions are not interchangeable. The padding-oracle lesson uses the [Rust version](../challenge-engine/src/aes_padding_oracle.rs), which runs real AES-CBC; the [Python version](../challenge-engine/python/challenges/padding_oracle.py) only simulates CBC with XOR. The MACcelijk lesson uses the [Rust version](../challenge-engine/src/maccelijk.rs), which follows the construction in the lesson with AES-128; the [Python version](../challenge-engine/python/challenges/maccelijk.py) computes an ordinary HMAC and no lesson uses it.

The SHA-1 lesson uses the published SHAttered collision, stored in [`h_sha1_materials.rs`](../challenge-engine/src/h_sha1_materials.rs). Its bytes cannot be changed or regenerated: a test checks that both prefixes still have the same SHA-1 digest.

## Checking changes

Rust challenge tests are alongside the implementations, including tests for the bit-flipping, Caesar, and mini-DES challenges. Run them with:

```bash
(cd challenge-engine && cargo test)
```

The general `tools/test_engine.sh` script tests only the circuit engine, not these challenges. [`test_challenge.py`](../challenge-engine/python/challenges/test_challenge.py) is an example challenge, not an automated Python test suite. The browser tests solve each challenge that has a flag, a forgery, or a collision to submit, using only what its page shows (for the DES key search, only submitting the flag is tested), so update `TestChallengeSolutions` when a puzzle changes. They do not run a real Pyodide challenge flow. For either backend, also rebuild and try the relevant lesson.

# Crypture project handoff

This guide is a starting point for a new contributor or AI assistant taking over the project. It describes the repository as inspected on the `feature/sandbox-operations` branch at commit `cc590ed`. Check the current branch, worktree, and linked source before making changes; the project may have moved on. The ideas below are proposals, not features that have already been approved.

## What Crypture is

Crypture is a browser-based learning environment for cryptography. A learner can read illustrated lessons, answer exercises, work through interactive challenges, and experiment in a visual circuit sandbox. The aim is to connect explanations with things a learner can manipulate and observe.

The project is primarily a static JavaScript application backed by two Rust engines compiled to WebAssembly. Some challenges are written in Python and run in the browser through Pyodide; there is also a local FastAPI server. The browser-delivered application exposes its code and challenge logic to learners. It is an educational environment, not a trusted assessment service or a place to use real private keys.

## Recent work and current direction

The most recent work expanded the circuit sandbox rather than introducing a new course or assessment system:

- The editor and engine were synchronized when deleting nodes and wires or clearing the canvas. Data nodes gained editable values, and operation sizes became configurable where appropriate.
- The sandbox gained bit and byte operations, classical ciphers, symmetric encryption, hashes, HMAC, and several public-key operations. The exact list and limitations are in the [circuit inventory](circuit-operations.md).
- RSA-OAEP, X25519, BIP-340 Schnorr, and DSA were the latest additions. A learner can generate demonstration key pairs as data nodes or supply keys manually. DSA key generation runs in a worker so the page remains usable, and clearing the canvas cancels it. Randomized encryption and signatures remain stable across repeated evaluation until an input or its wiring changes.
- The user preferred established libraries to hand-written cryptographic implementations and wanted historical algorithms clearly identified as educational. Private keys are visible in the circuit and its JSON, so the interface warns against using real keys.
- Startup was improved earlier: the sandbox becomes available when its circuit engine is ready, lessons need both Rust engines, and Pyodide loads only when a Python challenge is first requested.
- Documentation was rewritten to explain behaviors and interactions in natural language. The user specifically preferred this over a catalog of function and variable names.

At the end of that work the user chose to stop adding public-key variants for now. The remaining items in the inventory are **possible future work**, not an agreed next task. The two sandbox commits were later merged into `main` through pull request #21, together with the RSA practice challenge and typeset lesson formulas. The user requested sole contributor attribution for the latest commit.

The last reported validation for commit `cc590ed` was 56 passing circuit-engine Rust tests and 22 passing browser tests, plus a successful WebAssembly build. These are historical results, not a fresh run for a future change. No application tests were rerun while preparing this documentation handoff.

## How the parts interact

### Browser application and lessons

[`frontend/app/main.js`](../frontend/app/main.js) starts the two Rust engines and switches between the menu, lessons, and sandbox. The sandbox can open independently once the circuit engine is ready. [`frontend/app/python-engine.js`](../frontend/app/python-engine.js) loads Pyodide on demand, shares an in-flight initialization, and permits retry after initialization failure.

[`frontend/app/exercises.js`](../frontend/app/exercises.js) collects lesson groups. The current course covers introductory representations, XOR, Caesar, block ciphers, AES, hashes, Schnorr, elliptic curves, discrete logarithms, and RSA; debug mode also includes test pages. Each topic's `index.js` connects its pages to the course.

[`frontend/app/chapter-engine.js`](../frontend/app/chapter-engine.js) turns lesson definitions into navigable pages with text, mathematical notation, tables, media, custom interactive sections, and question groups. Exercises can show hints, check answers, and display feedback; [`exercise-kit.js`](../frontend/app/exercise-kit.js) contains common input and feedback helpers. To add a lesson, follow an existing chapter in [`frontend/app/chapters/`](../frontend/app/chapters/), register it in the appropriate topic index, and test the rendered page as well as its answer checks. The [frontend guide](frontend.md) explains the authoring flow and the limits of the JSON authoring tool.

### Circuit sandbox

[`frontend/app/sandbox.js`](../frontend/app/sandbox.js) manages the visual nodes, wires, palette, key generation, and user actions. [`frontend/app/inspector.js`](../frontend/app/inspector.js) displays node ports, permits editing unconnected inputs, and surfaces evaluation errors. [`frontend/app/index.html`](../frontend/app/index.html) contains the palette controls.

[`crypto-engine/src/node.rs`](../crypto-engine/src/node.rs) is the circuit's source of truth: it holds the nodes, fixed-width ports and connections, evaluates dependencies on demand, and passes results to the browser. The individual primitive implementations live in neighboring modules, including [`symmetric.rs`](../crypto-engine/src/symmetric.rs), [`public_key.rs`](../crypto-engine/src/public_key.rs), and [`public_signatures.rs`](../crypto-engine/src/public_signatures.rs).

When adding an operation, keep its engine definition, input/output widths, validation, evaluation, frontend palette, inspector labels, and tests consistent. Connected port widths must match; data nodes cannot resize while an incompatible wire remains. An error must invalidate affected outputs rather than leave an old result visible. Operations with random output must not silently produce a new value merely because the inspector asks for the result again. See the [engine guide](crypto-engine.md) for the extension flow and [inventory](circuit-operations.md) for current operation formats.

### Challenge engines

The Rust challenge engine under [`challenge-engine/src/`](../challenge-engine/src/) is compiled to WebAssembly. Python challenges live under [`challenge-engine/python/challenges/`](../challenge-engine/python/challenges/); the Python registry discovers them and the browser bridge invokes them through Pyodide. A separate local FastAPI route also calls Python challenges. Challenge instances are recreated from their seed for calls, so instance changes are not durable across requests. The [challenge guide](challenge-engine.md) explains how to add one and how the response formats differ.

The browser version ships its challenge code to the learner. Client-side checks are useful for practice and feedback but cannot establish answer secrecy or prevent a learner from modifying results. A future graded or multi-user system would need a separate trust and privacy design rather than assuming these checks provide one.

## Confirmed limitations and practical improvement candidates

These are ordered suggestions, not a committed roadmap. Validate the referenced behavior against the current branch before implementation and ask the project owner when a choice affects learner experience or scope.

### 1. Make existing learning paths reliable

**Observed:** The RSA practice page used to request a Python challenge that did not exist; [`rsa_private_key.py`](../challenge-engine/python/challenges/rsa_private_key.py) now provides it. The challenge accepts any seed, but [`practice.js`](../frontend/app/chapters/rsa/practice.js) passes a fixed one, so varying the numbers between visits remains possible future work. Other lessons and interactions have not all been checked end to end.

**Suggested work:** Inventory visible pages and their required engines; identify unavailable activities and decide with the owner whether to implement, replace, or clearly mark each one unavailable. Keep errors actionable and avoid presenting an unavailable exercise as complete. Add a regression for each resolved issue, including the actual learner-facing loading and error state. Do not claim all course content works based only on startup tests.

### 2. Add durable learner progress

**Observed:** Lesson pages and exercise state are held in the running browser session; the inspected frontend has no saved progress or resume feature. Learners get immediate feedback, but there is no documented completion dashboard or saved attempt history.

**Suggested work:** Define completion rules for each kind of exercise, stable lesson/exercise identifiers, and what should count as a completed chapter. Start with opt-in browser-local progress and a visible resume/reset control; handle unavailable or full storage without losing the lesson itself. Version stored records so changed lessons can be migrated or safely reset. Do not store sandbox key material or answers by default. Test a correct answer, page reload, reset, storage failure, and a changed content version. Multi-device sync and accounts are separate product decisions.

### 3. Turn individual lessons into a guided journey

**Observed:** Topics are organized in folders with previous/next navigation, hints, and per-question feedback. The project does not currently document a prerequisite-aware learning path, course-level objectives, or a progress-based next-step recommendation.

**Suggested work:** Add short objectives and prerequisite links to lesson metadata, then display a recommended next lesson and a course overview without blocking free exploration. Start with one topic and define useful feedback for both correct and incorrect answers. Test navigation, missing metadata, and the behavior of direct links. Ask whether the owner wants a linear course, independent modules, or both before enforcing any order.

### 4. Bridge explanations and sandbox experiments

**Observed:** Lessons and the sandbox exist, but the inspected architecture does not provide a general mechanism for a lesson to open a prebuilt, guided circuit. The sandbox's JSON view displays circuit data, including any private-key material.

**Suggested work:** Prototype a small set of explicit, safe example circuits using demonstration data, such as comparing two hashes of different messages or signing and verifying a message. Explain what to change and what the learner should observe. If import/export or shareable examples are introduced, define a validated, versioned format, handle malformed or incompatible data, and warn clearly before exporting any keys. Test example loading, operation errors, and the privacy warning. Do not silently persist or upload circuits.

### 5. Strengthen testing and repeatable builds

**Observed:** [`tools/test_engine.sh`](../tools/test_engine.sh) runs only circuit-engine tests. [Rust CI](../.github/workflows/rust.yml) runs those and the challenge-engine Rust tests; the separate [browser CI workflow](../.github/workflows/server_test.yml) builds bundles and runs Playwright. [`test_python_challenges.py`](../tools/test_python_challenges.py) covers the Python registry, bridge, RSA challenge, and unknown challenges, and also runs in the browser workflow. The existing Python example challenge is not an automated Python test suite. Browser tests solve the challenges and check several drills and simulators, but simulate the Python runtime in some cases and do not cover every lesson.

**Suggested work:** Extend the Python challenge tests to the other challenges and their response shapes. Add a real-Pyodide integration smoke test where the environment permits, and retain deterministic mock-based tests for failure and retry paths. Add a small number of full learner journeys and operation-specific browser regressions rather than only testing the landing page. Report network-dependent or skipped tests explicitly.

### 6. Improve accessibility, portability, and authoring

**Observed:** The UI has responsive layout checks and uses interactive controls, but the inspected material does not establish a comprehensive accessibility audit. Pyodide is loaded from a CDN, and Python challenge assets use root-relative URLs, so offline use and hosting under a subdirectory are not supported out of the box. The authoring page exports JSON, which cannot preserve JavaScript callbacks used by checks and custom interactions.

**Suggested work:** Audit the keyboard flow, visible focus, screen-reader labels, status announcements, color contrast, and reduced-motion behavior across the menu, lesson questions, and sandbox wiring. Add representative automated checks and manual keyboard/screen-reader scenarios. Separately decide whether offline/subpath deployment is a requirement before changing asset loading. For authoring, document or build a safe workflow that preserves interactive behavior rather than implying JSON alone can represent it.

### 7. Expand the sandbox selectively

**Observed:** The [circuit inventory](circuit-operations.md) lists additional concepts and named algorithms mentioned in lessons that do not yet have sandbox nodes. A lesson mentioning a concept is not proof that the sandbox supports it.

**Suggested work:** Pick additions based on an actual lesson and learner outcome rather than implementing the entire inventory at once. Agree the exact variant, inputs, outputs, byte sizes, error cases, and how the new node helps a learner before coding. Prefer established libraries, use demonstration keys, label historical constructions appropriately, and add known-answer and browser tests. In particular, do not treat the public-key options previously discussed as an approved commitment: the user chose to stop that expansion.

## Setup, tests, and operational cautions

The [README](../README.md) contains prerequisites and setup commands; the [tools guide](tools.md) explains build and deployment modes. Important points for a new assistant:

- Check `git status --short --branch` before editing. Do not revert unrelated work or assume generated artifacts are checked in.
- The local project map, [`local/AGENTS.md`](../local/AGENTS.md), is Git-ignored and may not exist in another checkout. When present it says not to automatically run `tools/install.sh`, `tools/setup.sh`, or `tools/run_server.sh`; ask the owner before running them. The server script also overwrites `frontend/app/config.js`.
- Do not hand-edit `target/`, `pkg/`, copied frontend engine packages, or the generated Python challenge manifest. Use the existing individual build scripts when a rebuild is needed, and inspect their side effects first.
- The local server serves the frontend and a FastAPI route; the Docker/static deployment serves browser assets without FastAPI. Python-in-browser requires the Pyodide CDN and challenge files.
- The documented focused commands are `bash tools/test_engine.sh`, `(cd challenge-engine && cargo test)`, and `python tools/test_server.py`. Browser tests require Playwright Chromium, built frontend assets, and an HTTP server on port 8000. Only run or install what the requested change needs.

## Further reading

- [Frontend guide](frontend.md): navigation, lesson authoring, sandbox UI, and current frontend limitations.
- [Circuit engine guide](crypto-engine.md): circuit execution and how to extend operations.
- [Circuit operation inventory](circuit-operations.md): exact available operations and unimplemented candidates.
- [Challenge engine guide](challenge-engine.md): Rust and Python challenge lifecycle.
- [Tooling guide](tools.md): builds, tests, local server, and deployment.
- [README](../README.md): project overview and developer setup.

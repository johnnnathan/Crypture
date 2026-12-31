# The browser application

The frontend is what a learner sees: the menu, lessons, exercises, and the circuit sandbox. It runs in the browser without a separate frontend build system. Most of its pages live in [`frontend/app/`](../frontend/app/); the actual cryptographic simulations and challenges come from the two engines described in the other guides.

## What happens when someone opens the site

[`index.html`](../frontend/app/index.html) provides the initial page and loads [`main.js`](../frontend/app/main.js). The latter starts the circuit engine and Rust challenge engine together. These are Rust programs built for the browser using WebAssembly.

The sandbox becomes available as soon as the circuit engine is ready; lessons become available once both Rust engines have started. The menu reports an error if a core engine fails, but a working circuit engine still allows access to the sandbox if the challenge engine fails.

Starting the application does not contact any other site: [`fonts.css`](../frontend/app/style/fonts.css) loads the interface fonts from copies that [`fetch_fonts.sh`](../tools/fetch_fonts.sh) downloads during setup. Keep it that way when adding assets, because a stylesheet or script that waits for an unreachable site can stop the application from starting. If the font files are missing, the browser uses its own monospace font.

Python challenges start a browser-based Python environment called Pyodide only when first needed, so its download and initialization do not delay the menu or other lessons. The first Python challenge may show a loading message while it starts. Pyodide is downloaded from a CDN and loads its challenge files from paths starting at the site's root, so offline use and hosting under a subdirectory need additional work. Concurrent Python requests share the same initialization; if setup fails, a later request can retry. A failed module download may require a page reload.

The RSA practice page asks a Python challenge for toy key parameters and has it check the learner's private exponent. The page passes a fixed seed, so every learner currently sees the same numbers. If Python cannot load the challenge or check an answer, the page reports the error rather than substituting local values.

Once the engines have started, [`exercises.js`](../frontend/app/exercises.js) collects the available lesson groups. [`chapter-engine.js`](../frontend/app/chapter-engine.js) builds the menu and creates each lesson screen when it is first opened. This separation lets lesson authors focus mostly on content while the chapter engine supplies the common navigation and layout.

## How a lesson works

Lessons are grouped by subject under [`chapters/`](../frontend/app/chapters/). A subject's `index.js` gathers its pages in the order they should appear. For example, the [Caesar index](../frontend/app/chapters/caesar/index.js) combines a theory page, practice page, and challenge page. `exercises.js` combines those subject groups into the full course.

Each page describes a sequence of blocks: text, formulas, tables, media, exercises, or custom interactive content. The chapter engine turns those descriptions into a screen. Simple exercises can check a learner's answer directly; [`exercise-kit.js`](../frontend/app/exercise-kit.js) contains shared helpers for interpreting answers and showing feedback.

Exercises are numbered automatically, from 1 upward through each lesson; do not put numbers in their titles. For an exercise with new values on each press of **Randomize Values**, use `createDynamicExercise` from `exercise-kit.js`: its `generateData` function returns the exercise text and a check that belongs to the same values. Text and number boxes accept up to 256 characters unless an exercise sets `maxlength`, and number boxes accept whole numbers only unless it supplies its own `parse` function.

Write mathematics as `$...$` in LaTeX notation, or `$$...$$` for a centered formula. [`math.js`](../frontend/app/math.js) typesets it after a page is built, when an exercise is randomized, and in answer feedback. It uses KaTeX, which [`fetch_katex.sh`](../tools/fetch_katex.sh) downloads during setup. Text inside `<code>` and `<pre>` is left alone; use `<sub>` and `<sup>` there. In JavaScript strings a LaTeX command needs two backslashes, as in `$\\varphi(n)$`: a single backslash is silently dropped. A custom block that inserts math later must call `renderMath` on the new content itself. If KaTeX is missing, lessons still open but show the formulas as written; run `./tools/fetch_katex.sh` to install it.

More involved exercises can use a custom block and connect it to a challenge. For example, the [Caesar challenge page](../frontend/app/chapters/caesar/ctf.js) asks the Rust challenge engine for a generated puzzle and sends the learner's answer back for checking. Other pages use [`python-engine.js`](../frontend/app/python-engine.js) to talk to Python challenges. See [the challenge guide](challenge-engine.md) for how those two paths work.

## Where to make changes

- **Change an existing lesson or answer check:** start with the relevant subject under `chapters/`. Its `index.js` points to the pages learners see.
- **Add a page to an existing subject:** follow a neighboring page, add the new page to that subject's `index.js`, and give it a distinct ID. Open it in the application to check its content and navigation.
- **Add a new subject:** create its page modules and an `index.js` that collects them, then register that group in `exercises.js`. The chapter engine handles the shared list and page layout.
- **Change a layout or add a new kind of block:** work in `chapter-engine.js`; changes there can affect every lesson. For reusable answer handling or feedback, look at `exercise-kit.js`.
- **Add an interactive challenge:** implement or reuse a challenge in the appropriate engine, rebuild its browser files, and connect a lesson to it. A simple answer check can live in an exercise block; interactions that wait for Python or other asynchronous work need their own interface, such as a custom block.

[`author.html`](../frontend/app/author.html) can preview lesson layouts and export a starting point. Its export uses JSON, which cannot retain functions: restore answer checks and other interactive callbacks in the resulting module before using it as a working lesson.

Custom blocks are initialized before the page's own mounting work finishes, and the chapter engine does not wait for asynchronous mounting. If a block needs elements to exist when it starts, include them in its initial HTML or explicitly arrange the work so they exist first.

## The sandbox

The sandbox is a separate interactive editor where learners connect operations into circuits. Learners can click a palette item to add it or drag it onto the canvas. [`sandbox.js`](../frontend/app/sandbox.js) manages the visible nodes and wires and asks the circuit engine to calculate results. [`inspector.js`](../frontend/app/inspector.js) displays and changes port values, while [`logger.js`](../frontend/app/logger.js) displays activity. To add an operation to the sandbox, both the engine and the browser interface need changes; [the circuit guide](crypto-engine.md) explains the path.

The Data Input node accepts 1 to 8191 bytes as hexadecimal, binary, octal, decimal bytes, UTF-8 text, or Base64 in its inspector. The value determines its output width. Set the size of logic gates and bit or byte operations in the palette before adding them. Shift and rotation nodes read their bit count from a two-byte big-endian input. Wires require ports of the same width, and changing a connected value to an incompatible size is rejected rather than disconnecting the wire. The [operation inventory](circuit-operations.md) lists lesson concepts and what the sandbox currently provides.

The palette's hash section lets learners set a message length, SHAKE output length, and HMAC key length before adding a node. A zero-byte message or key is represented by an empty port. The settings do not resize nodes that have already been added.

The classical text cipher section offers Caesar and Vigenere encryption and decryption for demonstration. Choose the message length and shift or alphabetic key before adding a node. These operations change ASCII letters, preserve case and other bytes, and are not suitable for protecting data.

The symmetric cipher section adds AES, DES, double DES, and AES-GCM nodes. Choose the cipher, direction, plaintext size, and relevant mode settings before adding one; GCM also uses an associated-data size. Keys, IVs, nonces, and tags are separate ports. Decryption failures appear in the inspector and prevent affected results from being passed down the circuit. The [operation inventory](circuit-operations.md) explains size and padding requirements and the educational-only options.

The public-key section provides RSA-OAEP, X25519, BIP-340 Schnorr, and DSA nodes. Generate a key pair to add private and public data nodes, or enter keys manually. RSA key generation uses the browser and requires HTTPS or localhost. DSA key generation runs separately so the page remains responsive; clearing the canvas cancels it. Set the message size before adding signature nodes and, for DSA, the exact key and signature sizes. Private keys are visible in the circuit, so use the sandbox only with demonstration keys.

Removing a node or wire, or clearing the canvas, also updates the underlying circuit. Removing a node removes its attached wires.

## Checking changes

There is no frontend JavaScript unit-test suite. [`tools/test_server.py`](../tools/test_server.py) checks core startup, deferred Python initialization using a simulated runtime, chapter layouts, the challenges' intended solutions, the randomized drills and calculation questions, two simulators, and sandbox interactions including public-key generation and encryption; it does not exercise every lesson or sandbox interaction. See [the tooling guide](tools.md) for how to run it. For lesson changes, also open the affected pages and try their interactions manually.

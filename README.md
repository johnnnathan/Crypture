# Crypture

Crypture is an interactive site for learning cryptography through lessons, exercises, and capture-the-flag puzzles.

## How it fits together

The browser application presents the lessons and a sandbox where learners build circuits. It relies on two separate engines: the circuit engine calculates the results of connected operations, while the challenge engine creates puzzles and checks answers. Both engines have Rust code compiled to WebAssembly so it can run in the browser. The challenge engine also has Python challenges, which run in the browser using Pyodide or can be called through the local development server.

The source for these pieces lives in separate folders. Build scripts prepare copies of the engines for the frontend; a server then delivers the frontend and those copies to the browser. Start with the [frontend guide](documentation/frontend.md) to follow a learner's journey, or use the [project guide links](#project-layout--documentation) below to find the part you want to change.

## Prerequisites

- [Rust](https://rust-lang.org/) with the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`)
- [wasm-pack](https://wasm-bindgen.github.io/wasm-pack/)
- [Python 3](https://www.python.org/)
- Playwright Chromium browser (only needed for `tools/test_server.py`: `playwright install chromium`)

## Quick Start

1. **Install Python dependencies** (run from the repository root; creates `.venv`):
   ```bash
   chmod +x tools/*.sh
   ./tools/install.sh
   source .venv/bin/activate
   ```
2. **Build Wasm and Python challenge bundles, and download KaTeX and the interface fonts** (needs an internet connection and `curl`):
   ```bash
   ./tools/setup.sh
   ```
3. **Start the development server** (requires `.venv` active or `uvicorn` on `PATH`):
   ```bash
   ./tools/run_server.sh          # Production config (DEBUG: false)
   ./tools/run_server.sh --debug  # Debug mode (enables test chapters & console diagnostics)
   ```
   Then open <http://localhost:8000>.

## Deployment Modes

- **Local development (`./tools/run_server.sh`)**: Starts FastAPI + Uvicorn (`challenge-engine/python/server.py`) on port `8000`, serving `frontend/app/` and `POST /api/challenge/{challenge_id}/call`.
- **Static / Container (`Dockerfile`, CI)**: `Dockerfile` builds all bundles with `./tools/setup.sh` and serves `frontend/app/` via `nginx:alpine` on port `80` (no FastAPI server runs; Python challenges execute client-side via Pyodide):
  ```bash
  docker build -t crypture .
  docker run --rm -p 8080:80 crypture
  ```

## Testing

```bash
bash tools/test_engine.sh            # Runs cargo test in crypto-engine/ only
(cd challenge-engine && cargo test)  # Runs challenge-engine inline Rust tests
python tools/test_server.py          # Playwright smoke test (requires server on :8000)
```

## Important Warnings

- **Generated & copied artifacts**: Never edit `*/target/`, `*/pkg/`, `frontend/app/crypto_engine_pkg/`, `frontend/app/chapters/challenges_pkg/`, `frontend/app/chapters/python_engine/`, `frontend/app/vendor/`, or `challenge-engine/python/challenges.json` by hand. Recreate them with `./tools/setup.sh` or the individual `tools/build_*.sh` and `tools/fetch_*.sh` scripts.
- **Runtime config**: `tools/run_server.sh` overwrites `frontend/app/config.js` on each run.

## Project Layout & Documentation

- [Project handoff](documentation/project-handoff.md) — Current state, architecture, known gaps, and prioritized ideas for a new contributor.
- `frontend/app/` — Browser UI, chapter engine, sandbox, and authoring studio (`frontend/app/author.html`). See [documentation/frontend.md](documentation/frontend.md).
- `crypto-engine/` — The circuit simulator used by the sandbox. See [documentation/crypto-engine.md](documentation/crypto-engine.md).
- `challenge-engine/` — Rust/Wasm and Python CTF challenge backends. See [documentation/challenge-engine.md](documentation/challenge-engine.md).
- `tools/`, `Dockerfile`, `.github/workflows/server_test.yml` — Build, server, deployment, and test tooling. See [documentation/tools.md](documentation/tools.md).

# Building, running, and testing Crypture

The scripts in [`tools/`](../tools/) connect the source code to the site that learners open. The browser needs copies of the Rust engines compiled to WebAssembly and the Python challenge files. These copies are build outputs, not the authoritative source.

## Preparing the application

From the repository root, [`install.sh`](../tools/install.sh) creates a Python virtual environment and installs the dependencies in [`requirements.txt`](../requirements.txt). Activate that environment before running the development server; the server script does not activate it for you. The [README](../README.md) contains the quick-start commands and prerequisites.

[`setup.sh`](../tools/setup.sh) runs the three build scripts and two download scripts:

1. [`build_crypto_engine.sh`](../tools/build_crypto_engine.sh) builds the circuit engine and copies it into the frontend.
2. [`build_challenge_engine.sh`](../tools/build_challenge_engine.sh) builds and copies the Rust challenge engine.
3. [`build_python_challenge_engine.sh`](../tools/build_python_challenge_engine.sh) lists the Python challenge files and copies the Python engine into the frontend.
4. [`fetch_katex.sh`](../tools/fetch_katex.sh) downloads KaTeX, which typesets lesson formulas, into `frontend/app/vendor/`.
5. [`fetch_fonts.sh`](../tools/fetch_fonts.sh) downloads the interface fonts into the same directory.

Both downloads are fixed versions from their official GitHub repositories, checked against recorded checksums. They are skipped when already installed, so only the first setup needs the network for them. To upgrade one, change the version and checksums at the top of its script, run it, and run the browser tests.

Run the relevant individual script after changing an engine, or `setup.sh` to run them all. The scripts replace the copied frontend directories. Do not edit the generated `pkg/` or `target/` directories, the copied frontend engine directories, `frontend/app/vendor/`, or the generated `challenge-engine/python/challenges.json` by hand. The Python build copies the entire Python engine directory, including any local cache files present there.

## Ways to serve the site

[`run_server.sh`](../tools/run_server.sh) starts the local development server on port 8000. [`server.py`](../challenge-engine/python/server.py) serves the frontend and also exposes an HTTP interface for Python challenges. The script rewrites [`config.js`](../frontend/app/config.js) each time it starts; passing `--debug` or `-d` enables the extra test chapter and debugging information.

The [`Dockerfile`](../Dockerfile) builds the engine files and serves the frontend as a static site using Nginx. The [CI workflow](../.github/workflows/server_test.yml) similarly serves static files for its browser check. Neither starts the Python HTTP server; Python challenges in these environments run in the browser through Pyodide. The container's build calls the Python build script but does not explicitly install Python in its Rust build stage, so the build depends on Python being available in that image.

## Testing

The project has separate checks for the two Rust engines:

```bash
bash tools/test_engine.sh
(cd challenge-engine && cargo test)
```

The Python challenges have a quick check that needs no server or browser. It confirms that every Python challenge a lesson requests exists, tests the RSA challenge across many seeds, and, when FastAPI is installed, checks how the development server answers unknown challenges:

```bash
python tools/test_python_challenges.py
```

The browser CI workflow runs this check after installing the Python dependencies and before building the engines.

Of the two Rust commands, the first tests only the circuit engine. The second runs the challenge engine's own tests. The [Rust CI workflow](../.github/workflows/rust.yml) runs both, separately from the browser CI workflow.

[`test_server.py`](../tools/test_server.py) checks that the core engines start without loading Python or contacting any other site, the sandbox remains usable if the challenge engine fails, and deferred Python initialization is shared and can recover from a setup failure. It also checks chapter layouts, lesson headers, and sandbox controls at narrow screen widths, challenge feedback styling, sandbox deletion, and that lessons show typeset math rather than its source. For the lessons themselves, it reads each challenge from its page, solves it, and submits the result. It answers the randomized drills and fixed calculation questions the same way, checks that each multiple-choice question accepts exactly one option, and compares the SHA-256 visualizer and RSA simulator with known results. The DES key search uses `pycryptodome`, which `requirements.txt` installs. Most of its Python checks use a simulated runtime; the RSA challenge test loads the real one, so it needs an internet connection. It needs a server already running on port 8000 and Playwright's Chromium browser installed in the active environment:

```bash
playwright install chromium
# In one terminal, from the repository root:
./tools/run_server.sh
# In another terminal, with the Python environment active:
python tools/test_server.py
```

## Changing the tooling

Change the appropriate build script when changing how a bundle is produced, and update `setup.sh` if the overall sequence changes. Change `run_server.sh` for local server options; if changing its port, also update the address used by the browser smoke test. Add further browser checks to `test_server.py`, or change the CI workflow when those checks should run automatically.

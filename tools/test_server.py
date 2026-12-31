import unittest
import time
import json
import hashlib
import hmac
from playwright.sync_api import sync_playwright

BASE_URL = "http://127.0.0.1:8000"

class TestEngineInitialization(unittest.TestCase):

    def test_engine_boot_sequence(self):
        """
        Core engines unlock the menu without downloading Python.
        """
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page()
            python_requests = []
            page.on("request", lambda request: python_requests.append(request.url)
                    if "cdn.jsdelivr.net/pyodide/" in request.url else None)

            start_time = time.time()
            page.goto(BASE_URL)

            status_text = page.locator("#wasm-status-text")
            self.assertTrue(status_text.is_visible())
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')", timeout=30000)

            elapsed_time = time.time() - start_time
            print(f"Core engines booted in {elapsed_time:.2f} seconds.")

            status_led = page.locator("#wasm-status-led")
            self.assertTrue(status_led.evaluate("el => el.classList.contains('ready')"))
            for selector in ("#btn-open-sandbox", "#btn-open-exercises"):
                button = page.locator(selector)
                self.assertEqual(button.evaluate("el => getComputedStyle(el).pointerEvents"), "auto")
            self.assertEqual(python_requests, [])
            page.locator("#btn-open-sandbox").click()
            self.assertTrue(page.locator("#screen-sandbox").evaluate(
                "el => el.classList.contains('active')"))

            browser.close()

    def test_app_starts_without_contacting_other_sites(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page()
            external = []

            def block(route):
                external.append(route.request.url)
                route.abort()

            page.route(lambda url: url.startswith("http") and not url.startswith(BASE_URL), block)
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            self.assertEqual(external, [])
            loaded = page.evaluate("""async () => {
                const fonts = ['300 1em "IBM Plex Mono"', '400 1em "IBM Plex Mono"',
                               '500 1em "IBM Plex Mono"', '400 1em Orbitron', '600 1em Orbitron',
                               '900 1em Orbitron', '400 1em "Share Tech Mono"'];
                const faces = await Promise.all(fonts.map(font => document.fonts.load(font)));
                return faces.map(found => found.length);
            }""")
            self.assertEqual(loaded, [1] * 7)
            browser.close()

    def test_sandbox_survives_challenge_engine_failure(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page()
            page.route("**/challenge_engine_bg.wasm", lambda route: route.abort())
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('engine failed')")
            page.wait_for_function(
                "getComputedStyle(document.querySelector('#btn-open-sandbox')).pointerEvents === 'auto'")
            self.assertEqual(page.locator("#btn-open-exercises").evaluate(
                "el => getComputedStyle(el).pointerEvents"), "none")
            page.locator("#btn-open-sandbox").click()
            self.assertTrue(page.locator("#screen-sandbox").evaluate(
                "el => el.classList.contains('active')"))

            browser.close()

    def test_python_initialization_is_shared_and_retries_after_failure(self):
        mock_pyodide = """
            export async function loadPyodide() {
                window.pyodideLoads = (window.pyodideLoads || 0) + 1;
                return {
                    FS: { mkdirTree() {}, writeFile() {} },
                    globals: { set() {} },
                    async runPythonAsync() {},
                    runPython(code) {
                        if (code.includes('get_challenge_payload')) {
                            if (code.includes('rsa-private-key-challenge')) {
                                return JSON.stringify({result: {p: 11, q: 13, e: 7}});
                            }
                            return JSON.stringify({result: {ciphertext: 'example'}});
                        }
                        return JSON.stringify({correct: true, message: 'accepted'});
                    }
                };
            }
        """
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page()
            page.route("**/pyodide/v0.25.0/full/pyodide.mjs", lambda route: route.fulfill(
                status=200, content_type="application/javascript", body=mock_pyodide))
            failed = [False]

            def fail_first_python_file(route):
                if not failed[0]:
                    failed[0] = True
                    route.fulfill(status=503, body="Unavailable")
                else:
                    route.continue_()

            page.route("**/chapters/python_engine/base.py", fail_first_python_file)
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            result = page.evaluate("""async () => {
                const engine = await import('/python-engine.js');
                let error;
                try {
                    await engine.initPythonEngine();
                } catch (err) {
                    error = err.message;
                }
                const [payload, submission, instance] = await Promise.all([
                    engine.loadPythonChallenge('example', 1),
                    engine.submitPythonChallenge('example', 1, 'answer'),
                    engine.initPythonEngine()
                ]);
                return {error, payload, submission, loads: window.pyodideLoads,
                        initialized: !!instance};
            }""")
            self.assertIn("Status: 503", result["error"])
            self.assertEqual(result["loads"], 2)
            self.assertEqual(result["payload"], {"ciphertext": "example"})
            self.assertEqual(result["submission"]["correct"], True)
            self.assertTrue(result["initialized"])
            page.locator("#btn-open-exercises").click()
            page.locator(".ex-card-title").filter(
                has_text="RSA Cryptosystem — Theory & Walkthrough").click()
            page.locator(".item-title").filter(
                has_text="RSA Cryptosystem — Practice & Engine Challenges").click()
            page.locator("#py-rsa-content").wait_for(state="visible")
            self.assertFalse(page.locator("#py-rsa-loading").is_visible())
            self.assertEqual([page.locator(f"#py-rsa-{name}").inner_text() for name in "pqe"],
                             ["11", "13", "7"])
            page.locator("#py-rsa-input").fill("103")
            page.locator("#py-rsa-submit").click()
            page.locator("#py-rsa-fb.success").wait_for(state="visible")
            self.assertEqual(page.locator("#py-rsa-fb").inner_text(), "accepted")

            browser.close()

    def test_rsa_practice_reports_python_errors(self):
        mock_pyodide = """
            export async function loadPyodide() {
                return {
                    FS: { mkdirTree() {}, writeFile() {} },
                    globals: { set() {} },
                    async runPythonAsync() {},
                    runPython(code) {
                        if (code.includes('get_challenge_payload') && !FAIL_LOAD) {
                            return JSON.stringify({result: {p: 11, q: 13, e: 7}});
                        }
                        return JSON.stringify({error: 'Simulated failure'});
                    }
                };
            }
        """
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            for fail_load in (True, False):
                with self.subTest(fail_load=fail_load):
                    page = browser.new_page()
                    body = mock_pyodide.replace("FAIL_LOAD", json.dumps(fail_load))
                    page.route("**/pyodide/v0.25.0/full/pyodide.mjs",
                               lambda route, _, body=body: route.fulfill(
                                   status=200, content_type="application/javascript", body=body))
                    page.goto(BASE_URL)
                    page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
                    page.locator("#btn-open-exercises").click()
                    page.evaluate(
                        "document.querySelector('[data-chapter-id=\"rsa-practice\"]').click()")
                    if fail_load:
                        page.locator("#py-rsa-loading").filter(
                            has_text="Simulated failure").wait_for(state="visible")
                        self.assertFalse(page.locator("#py-rsa-content").is_visible())
                    else:
                        page.locator("#py-rsa-input").fill("103")
                        page.locator("#py-rsa-submit").click()
                        page.locator("#py-rsa-fb.error").filter(
                            has_text="Simulated failure").wait_for(state="visible")
                    page.close()
            browser.close()


class TestChapterLayout(unittest.TestCase):

    def test_chapters_fit_narrow_screens_and_challenge_feedback_is_visible(self):
        mock_pyodide = """
            export async function loadPyodide() {
                return {
                    FS: { mkdirTree() {}, writeFile() {} },
                    globals: { set() {} },
                    async runPythonAsync() {},
                    runPython(code) {
                        if (code.includes('rsa-private-key-challenge')) {
                            return JSON.stringify({result: {p: 11, q: 13, e: 7}});
                        }
                        if (code.includes('get_challenge_payload')) {
                            return JSON.stringify({result: {iv_hex: '00'.repeat(16),
                                                           ciphertext: '11'.repeat(16)}});
                        }
                        return JSON.stringify({result: true});
                    }
                };
            }
        """
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 320, "height": 720})
            page.route("**/config.js", lambda route: route.fulfill(
                status=200, content_type="application/javascript",
                body="window.APP_CONFIG = { DEBUG: true };"))
            page.route("**/pyodide/v0.25.0/full/pyodide.mjs", lambda route: route.fulfill(
                status=200, content_type="application/javascript", body=mock_pyodide))
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-exercises").click()

            for width in (320, 390):
                page.set_viewport_size({"width": width, "height": 720})
                results = page.evaluate("""() => [...document.querySelectorAll('.folder-item')]
                    .map(item => {
                        item.click();
                        const screen = document.getElementById('screen-ch-' + item.dataset.chapterId);
                        if (!screen) return {id: item.dataset.chapterId, missing: true};
                        const panel = screen.querySelector('.ex-page');
                        const nav = screen.querySelector('.topbar');
                        const clipped = [...panel.querySelectorAll('.ex-exercise, .pulc-terminal-wrap')]
                            .some(el => getComputedStyle(el).overflowX === 'hidden' &&
                                        el.scrollWidth > el.clientWidth + 4);
                        return {id: item.dataset.chapterId,
                                overflow: panel.scrollWidth - panel.clientWidth,
                                navOverflow: nav.scrollWidth - nav.clientWidth,
                                navSpill: Math.max(...[...nav.children].map(
                                    child => child.getBoundingClientRect().bottom))
                                    - nav.getBoundingClientRect().bottom,
                                clipped};
                    })""")
                self.assertGreater(len(results), 20)
                self.assertEqual([result for result in results if result.get("missing")
                                  or result.get("overflow", 0) > 1
                                  or result.get("navOverflow", 0) > 1
                                  or result.get("navSpill", 0) > 0
                                  or result.get("clipped")], [], f"Viewport {width}px")

            page.evaluate("document.querySelector('[data-chapter-id=\"sha1-collision-extension\"]').click()")
            self.assertTrue(page.locator("#collision-materials .ex-data-block").evaluate(
                "el => el.scrollWidth <= el.clientWidth + 1"))
            self.assertEqual(page.locator("#collision-materials code").first.evaluate(
                "el => getComputedStyle(el).wordBreak"), "break-all")

            page.evaluate("document.querySelector('[data-chapter-id=\"aes-padding-oracle\"]').click()")
            page.locator("#oracle-content").wait_for(state="visible", timeout=30000)
            page.locator("#screen-ch-aes-padding-oracle #btn-query-oracle").click()
            feedback = page.locator("#oracle-feedback.success")
            feedback.wait_for(state="visible")
            self.assertIn("VALID PADDING", feedback.inner_text())
            self.assertEqual(feedback.evaluate("el => getComputedStyle(el).borderTopWidth"), "1px")
            browser.close()


class TestMathNotation(unittest.TestCase):

    def test_lessons_typeset_math_instead_of_showing_its_source(self):
        find_raw_notation = r"""() => {
            const raw = /\$[^$]*\$|\\[a-zA-Z]+|\*\*|`|[_^]\{|\b[A-Za-z]_[A-Za-z0-9]\b|[\w)]\^[\w({-]/;
            const found = [];
            for (const screen of document.querySelectorAll('[id^="screen-ch-"]')) {
                for (const error of screen.querySelectorAll('.katex-error')) {
                    found.push(`${screen.id}: ${error.title}`);
                }
                const walker = document.createTreeWalker(screen, NodeFilter.SHOW_TEXT);
                while (walker.nextNode()) {
                    const node = walker.currentNode;
                    if (raw.test(node.data) && !node.parentElement.closest('.katex, pre, script, style')) {
                        found.push(`${screen.id}: ${node.data.trim().slice(0, 120)}`);
                    }
                }
            }
            return [...new Set(found)];
        }"""
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page()
            page.route("**/config.js", lambda route: route.fulfill(
                status=200, content_type="application/javascript",
                body="window.APP_CONFIG = { DEBUG: true };"))
            page.route("**/pyodide/v0.25.0/full/pyodide.mjs", lambda route: route.abort())
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-exercises").click()
            page.evaluate("document.querySelectorAll('.folder-item').forEach(item => item.click())")
            self.assertGreater(page.locator('[id^="screen-ch-"]').count(), 20)
            self.assertGreater(page.locator('[id^="screen-ch-"] .katex').count(), 150)
            self.assertEqual(page.evaluate(find_raw_notation), [])

            # Randomized exercises replace their text, and feedback adds more of it.
            rerolls = page.locator('[id^="screen-ch-"] [id$="-reroll"]')
            self.assertGreater(rerolls.count(), 5)
            rerolls.evaluate_all("buttons => buttons.forEach(button => button.click())")
            self.assertEqual(page.evaluate(find_raw_notation), [])

            for answer in range(45):
                page.evaluate("""answer => {
                    for (const card of document.querySelectorAll('.ex-exercise[id$="-card"]')) {
                        const id = card.id.replace(/-card$/, '');
                        const button = document.getElementById(`${id}-btn`);
                        if (!button) continue;
                        const options = card.querySelectorAll('input[type="radio"]');
                        if (options.length) options[answer % options.length].checked = true;
                        else document.getElementById(`${id}-input`).value = String(answer);
                        button.click();
                    }
                }""", answer)
                self.assertEqual(page.evaluate(find_raw_notation), [], f"Answer {answer}")
            self.assertGreater(page.locator(".ex-feedback .katex").count(), 0)
            browser.close()


class TestSandboxEditing(unittest.TestCase):

    def test_signature_key_generation_and_operations(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Public-key operations").click()

            def generated_keys(label):
                page.locator("#btn-view-json").click()
                state = json.loads(page.locator("#json-content").inner_text())
                page.locator("#btn-close-json").click()
                values = []
                for part in ("private", "public"):
                    node = next(n for n in state["nodes"] if n["name"].startswith(f"{label} {part} key"))
                    values.append(bytes(next(port["data"] for port in state["ports"] if port["id"] == node["outputs"][0])))
                return values

            def set_hex(label, value):
                field = page.get_by_label(f"Set hex value for {label}")
                field.fill(value.hex())
                field.press("Enter")

            def output():
                return bytes.fromhex(page.locator(".inspector-port-group").last.locator(".inspector-port-hex").first.inner_text())

            for kind, label in (("schnorr", "Schnorr"), ("dsa", "DSA")):
                page.locator(f"#generate-{kind}-keypair").click()
                page.locator("#public-key-status").get_by_text(f"{label} key pair added as data nodes.").wait_for(timeout=300000)
                private, public = generated_keys(label)
                self.assertNotIn(private.hex().upper(), page.locator("#log-panel").inner_text())
                if kind == "dsa":
                    self.assertEqual(int(page.locator("#dsa-key-bytes").input_value()), len(private))
                page.locator(f'.palette-node[data-op="{label + "Sign" if kind == "schnorr" else "Dsa"}"]').click()
                set_hex("Message", b"abc")
                set_hex("Private key", private)
                signature = output()
                self.assertEqual(len(signature), 64)
                page.locator("#btn-step").click()
                self.assertEqual(output(), signature)
                if kind == "dsa":
                    page.locator("#dsa-direction").select_option("verify")
                    self.assertEqual(int(page.locator("#dsa-key-bytes").input_value()), len(public))
                page.locator(f'.palette-node[data-op="{label + "Verify" if kind == "schnorr" else "Dsa"}"]').click()
                set_hex("Message", b"abc")
                set_hex("Public key", public)
                set_hex("Signature", signature)
                self.assertEqual(output(), b"\x01")
                set_hex("Message", b"xyz")
                self.assertEqual(output(), b"\x00")
                page.locator("#btn-clear-circuit").click()
            browser.close()

    def test_clearing_cancels_dsa_generation(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Public-key operations").click()
            page.locator("#generate-dsa-keypair").click()
            page.locator("#btn-clear-circuit").click()
            page.wait_for_function("() => !document.getElementById('generate-dsa-keypair').disabled")
            self.assertEqual(page.locator(".cn-node").count(), 0)
            self.assertEqual(page.locator("#public-key-settings-error").inner_text(), "")
            self.assertEqual(page.locator("#public-key-status").inner_text(), "")
            browser.close()

    def test_rsa_key_generation_honors_selected_size(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Public-key operations").click()
            for bits, ciphertext_bytes in (("3072", 384), ("4096", 512)):
                page.locator("#rsa-modulus-bits").select_option(bits)
                page.locator("#generate-rsa-keypair").click()
                page.locator("#public-key-status").get_by_text("RSA key pair added as data nodes.").wait_for(timeout=60000)
                page.locator("#btn-view-json").click()
                state = json.loads(page.locator("#json-content").inner_text())
                page.locator("#btn-close-json").click()
                node = next(item for item in state["nodes"] if item["name"].startswith("RSA public key"))
                port = next(item for item in state["ports"] if item["id"] == node["outputs"][0])
                public = bytes(port["data"])
                self.assertEqual(int(page.locator("#rsa-key-bytes").input_value()), len(public))
                page.locator('.palette-node[data-op="RsaOaep"]').click()
                field = page.get_by_label("Set hex value for Public key")
                field.fill(public.hex())
                field.press("Enter")
                ciphertext = page.locator(".inspector-port-group").last.locator(".inspector-port-hex").inner_text()
                self.assertEqual(len(bytes.fromhex(ciphertext)), ciphertext_bytes)
                page.locator("#btn-clear-circuit").click()
            browser.close()

    def test_public_key_palette_on_narrow_screen(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 320, "height": 720})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Public-key operations").click()
            page.locator("#generate-x25519-keypair").click()
            self.assertEqual(page.locator(".cn-node").count(), 2)
            self.assertLessEqual(page.locator("#screen-sandbox").evaluate(
                "el => el.scrollWidth - el.clientWidth"), 1)
            browser.close()

    def test_clearing_during_key_generation_does_not_add_keys(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Public-key operations").click()
            page.evaluate("""() => {
                Object.defineProperty(crypto.subtle, 'generateKey', {
                    configurable: true, value: () => new Promise(resolve => { window.finishKeyGeneration = resolve; })
                });
            }""")
            page.locator("#generate-rsa-keypair").click()
            page.locator("#btn-clear-circuit").click()
            page.evaluate("() => window.finishKeyGeneration({})")
            page.wait_for_function("() => !document.getElementById('generate-rsa-keypair').disabled")
            self.assertEqual(page.locator(".cn-node").count(), 0)
            self.assertEqual(page.locator("#public-key-settings-error").inner_text(), "")
            self.assertEqual(page.locator("#public-key-status").inner_text(), "")
            browser.close()

    def test_public_key_generation_and_circuit_operations(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Public-key operations").click()

            def circuit():
                page.locator("#btn-view-json").click()
                state = json.loads(page.locator("#json-content").inner_text())
                page.locator("#btn-close-json").click()
                return state

            def generated_key(state, label):
                node = next(item for item in state["nodes"] if item["name"].startswith(label))
                port = next(item for item in state["ports"] if item["id"] == node["outputs"][0])
                return bytes(port["data"])

            def set_hex(label, value):
                field = page.get_by_label(f"Set hex value for {label}")
                field.fill(value.hex())
                field.press("Enter")

            def output():
                return bytes.fromhex(page.locator(".inspector-port-group").last.locator(".inspector-port-hex").first.inner_text())

            page.locator("#generate-x25519-keypair").click()
            page.locator("#public-key-status").get_by_text("X25519 key pair added as data nodes.").wait_for()
            state = circuit()
            private = generated_key(state, "X25519 private key")
            public = generated_key(state, "X25519 public key")
            self.assertEqual((len(private), len(public)), (32, 32))
            page.locator('.palette-node[data-op="X25519Public"]').click()
            set_hex("Private key", private)
            self.assertEqual(output(), public)
            self.assertNotIn(private.hex().upper(), page.locator("#log-panel").inner_text())
            page.locator('.palette-node[data-op="X25519Shared"]').click()
            set_hex("Private key", private)
            set_hex("Peer public key", bytes(32))
            self.assertIn("non-contributory", page.locator("#inspector-content [role=alert]").last.inner_text())
            self.assertEqual(page.locator(".inspector-port-group").last.locator(".inspector-port-hex").count(), 0)
            page.locator("#btn-clear-circuit").click()

            page.locator("#rsa-message-bytes").fill("191")
            page.locator('.palette-node[data-op="RsaOaep"]').click()
            self.assertIn("0 to 190", page.locator("#public-key-settings-error").inner_text())
            self.assertEqual(page.locator(".cn-node").count(), 0)
            page.locator("#generate-rsa-keypair").click()
            page.locator("#public-key-status").get_by_text("RSA key pair added as data nodes.").wait_for(timeout=30000)
            state = circuit()
            private = generated_key(state, "RSA private key")
            public = generated_key(state, "RSA public key")
            self.assertEqual(int(page.locator("#rsa-key-bytes").input_value()), len(public))
            page.locator("#rsa-message-bytes").fill("5")
            page.locator('.palette-node[data-op="RsaOaep"]').click()
            set_hex("Plaintext", b"hello")
            set_hex("Public key", public)
            ciphertext = output()
            self.assertEqual(len(ciphertext), 256)
            plaintext = page.evaluate("""async ({key, ciphertext}) => {
                const privateKey = await crypto.subtle.importKey('pkcs8', new Uint8Array(key),
                    {name: 'RSA-OAEP', hash: 'SHA-256'}, false, ['decrypt']);
                const result = await crypto.subtle.decrypt({name: 'RSA-OAEP'}, privateKey, new Uint8Array(ciphertext));
                return Array.from(new Uint8Array(result));
            }""", {"key": list(private), "ciphertext": list(ciphertext)})
            self.assertEqual(bytes(plaintext), b"hello")
            external_ciphertext = page.evaluate("""async ({key, plaintext}) => {
                const publicKey = await crypto.subtle.importKey('spki', new Uint8Array(key),
                    {name: 'RSA-OAEP', hash: 'SHA-256'}, false, ['encrypt']);
                const result = await crypto.subtle.encrypt({name: 'RSA-OAEP'}, publicKey, new Uint8Array(plaintext));
                return Array.from(new Uint8Array(result));
            }""", {"key": list(public), "plaintext": list(b"hello")})
            page.locator("#btn-step").click()
            self.assertEqual(output(), ciphertext)
            page.locator("#rsa-direction").select_option("decrypt")
            self.assertEqual(int(page.locator("#rsa-key-bytes").input_value()), len(private))
            page.locator('.palette-node[data-op="RsaOaep"]').click()
            set_hex("Ciphertext", ciphertext)
            set_hex("Private key", private)
            self.assertEqual(output(), b"hello")
            self.assertNotIn(private.hex().upper(), page.locator("#log-panel").inner_text())
            set_hex("Ciphertext", bytes(external_ciphertext))
            self.assertEqual(output(), b"hello")
            set_hex("Ciphertext", bytes(256))
            self.assertGreater(page.locator("#inspector-content [role=alert]").count(), 0)
            self.assertEqual(page.locator(".inspector-port-group").last.locator(".inspector-port-hex").count(), 0)
            browser.close()

    def test_symmetric_palette_on_narrow_screen(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 320, "height": 720})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Symmetric ciphers").click()
            page.locator('.palette-node[data-op="AesGcm"]').click()
            self.assertIn("AES-128 GCM", page.locator(".inspector-node-type").inner_text())
            self.assertLessEqual(page.locator("#screen-sandbox").evaluate(
                "el => el.scrollWidth - el.clientWidth"), 1)
            browser.close()

    def test_symmetric_cipher_nodes_and_authentication_errors(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Symmetric ciphers").click()

            def set_hex(label, value):
                field = page.get_by_label(f"Set hex value for {label}")
                field.fill(value)
                field.press("Enter")

            def output_hex():
                return page.locator(".inspector-port-group").last.locator(".inspector-port-hex")

            page.locator('.palette-node[data-op="BlockCipher"]').click()
            set_hex("Plaintext", "00112233445566778899aabbccddeeff")
            set_hex("Key", "000102030405060708090a0b0c0d0e0f")
            self.assertEqual(output_hex().first.inner_text().replace(" ", ""), "69c4e0d86a7b0430d8cdb78070b4c55a")
            page.locator("#btn-clear-circuit").click()

            page.locator("#symmetric-message-bytes").fill("3")
            page.locator("#symmetric-mode").select_option("Cbc")
            page.locator("#symmetric-padding").select_option("Pkcs7")
            page.locator('.palette-node[data-op="BlockCipher"]').click()
            set_hex("Plaintext", "616263")
            encrypted = output_hex().first.inner_text().replace(" ", "")
            page.locator("#btn-clear-circuit").click()
            page.locator("#symmetric-direction").select_option("decrypt")
            page.locator('.palette-node[data-op="BlockCipher"]').click()
            set_hex("Ciphertext", encrypted)
            self.assertEqual(output_hex().first.inner_text(), "61 62 63")
            page.locator("#btn-clear-circuit").click()

            page.locator("#symmetric-message-bytes").fill("16")
            page.locator("#symmetric-direction").select_option("encrypt")
            page.locator('.palette-node[data-op="AesGcm"]').click()
            self.assertEqual(output_hex().nth(0).inner_text().replace(" ", ""), "0388dace60b6a392f328c2b971b2fe78")
            tag = output_hex().nth(1).inner_text().replace(" ", "")
            self.assertEqual(tag, "ab6e47d42cec13bdf53a67b21257bddf")
            page.locator("#btn-clear-circuit").click()
            page.locator("#symmetric-direction").select_option("decrypt")
            page.locator('.palette-node[data-op="AesGcm"]').click()
            self.assertIn("auth", page.locator("#inspector-content [role=alert]").last.inner_text().lower())
            set_hex("Ciphertext", "0388dace60b6a392f328c2b971b2fe78")
            set_hex("Tag", tag)
            self.assertEqual(output_hex().first.inner_text().replace(" ", ""), "00" * 16)
            set_hex("Tag", "00" * 16)
            self.assertIn("auth", page.locator("#inspector-content [role=alert]").last.inner_text().lower())
            self.assertEqual(output_hex().count(), 0)
            page.locator("#btn-view-json").click()
            circuit = json.loads(page.locator("#json-content").inner_text())
            output_id = circuit["nodes"][0]["outputs"][0]
            output = next(port for port in circuit["ports"] if port["id"] == output_id)
            self.assertFalse(output["valid"])
            self.assertEqual(output["data"], [0] * 16)
            page.locator("#btn-close-json").click()
            page.locator("#btn-step").click()
            self.assertEqual(page.locator("#tb-step-count").inner_text(), "0")
            page.locator("#btn-clear-circuit").click()
            page.locator("#symmetric-algorithm").select_option("Des")
            page.locator('.palette-node[data-op="AesGcm"]').click()
            self.assertIn("requires an AES", page.locator("#symmetric-settings-error").inner_text())
            browser.close()

    def test_classical_text_ciphers(self):
        cases = [
            ("CaesarText", "encrypt", "Attack!", "Dwwdfn!"),
            ("CaesarText", "decrypt", "Dwwdfn!", "Attack!"),
            ("VigenereText", "encrypt", "Attack at dawn!", "Lxfopv ef rnhr!"),
            ("VigenereText", "decrypt", "Lxfopv ef rnhr!", "Attack at dawn!"),
        ]
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Classical text ciphers").click()
            for operation, direction, message, expected in cases:
                page.locator("#classical-message-bytes").fill(str(len(message)))
                page.locator("#classical-direction").select_option(direction)
                page.locator(f'.palette-node[data-op="{operation}"]').click()
                page.get_by_label("Set hex value for Text").fill(message.encode().hex())
                page.get_by_label("Set hex value for Text").press("Enter")
                page.locator("#btn-step").click()
                result = page.locator(".inspector-port-hex").last.inner_text().replace(" ", "")
                self.assertEqual(bytes.fromhex(result).decode(), expected)
                page.locator("#btn-clear-circuit").click()
            page.locator("#vigenere-key").fill("bad key")
            page.locator('.palette-node[data-op="VigenereText"]').click()
            self.assertIn("only ASCII letters", page.locator("#classical-settings-error").inner_text())
            browser.close()

    def test_bit_and_byte_operations(self):
        cases = [
            ("Add", "A", "B", "ffff", "0001", "00 00"),
            ("Concat", "A", "B", "1234", "abcd", "12 34 ab cd"),
            ("ShiftLeft", "Data", "Bits", "8102", "0004", "10 20"),
            ("ShiftRight", "Data", "Bits", "8102", "0004", "08 10"),
            ("RotateLeft", "Data", "Bits", "8102", "0004", "10 28"),
            ("RotateRight", "Data", "Bits", "8102", "0004", "28 10"),
        ]
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Bit & byte operations").click()
            page.locator("#gate-width").fill("2")
            for operation, first, second, first_value, second_value, expected in cases:
                page.locator(f'.palette-node[data-op="{operation}"]').click()
                page.get_by_label(f"Set hex value for {first}").fill(first_value)
                page.get_by_label(f"Set hex value for {first}").press("Enter")
                page.get_by_label(f"Set hex value for {second}").fill(second_value)
                page.get_by_label(f"Set hex value for {second}").press("Enter")
                page.locator("#btn-step").click()
                self.assertEqual(page.locator(".inspector-port-hex").last.inner_text(), expected)
                page.locator("#btn-clear-circuit").click()
            page.locator("#gate-width").fill("4096")
            page.locator('.palette-node[data-op="Concat"]').click()
            self.assertIn("4095", page.locator("#gate-width-error").inner_text())
            browser.close()

    def test_new_logic_gates_in_browser(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            for operation, first_label, second, expected in (
                ("And", "A", "c4", "80"),
                ("Or", "A", "c4", "ee"),
                ("Not", "In", None, "55"),
            ):
                page.locator(f'.palette-node[data-op="{operation}"]').click()
                page.get_by_label(f"Set hex value for {first_label}").fill("aa")
                page.get_by_label(f"Set hex value for {first_label}").press("Enter")
                if second:
                    page.get_by_label("Set hex value for B").fill(second)
                    page.get_by_label("Set hex value for B").press("Enter")
                page.locator("#btn-step").click()
                self.assertEqual(page.locator(".inspector-port-hex").last.inner_text(), expected)
                page.locator("#btn-clear-circuit").click()
            browser.close()

    def test_multi_byte_data_and_logic_gate(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator('.palette-node[data-op="Input"]').click()
            source = page.locator(".cn-node").first
            page.locator("#data-source-value").fill("41 42")
            page.locator("#data-source-apply").click()

            page.locator("#gate-width").fill("0")
            page.locator('.palette-node[data-op="Xor"]').click()
            self.assertEqual(page.locator(".cn-node").count(), 1)
            self.assertIn("1 to 8191", page.locator("#gate-width-error").inner_text())
            page.locator("#gate-width").fill("2")
            page.locator('.palette-node[data-op="Xor"]').click()
            gate = page.locator(".cn-node").last
            source.locator('.cn-port[data-is-output="true"]').dispatch_event("click")
            gate.locator('.cn-port[data-is-output="false"]').first.dispatch_event("click")
            gate.locator(".cn-header").dispatch_event("mousedown")
            page.mouse.up()
            page.get_by_label("Set hex value for B").fill("0001")
            page.get_by_label("Set hex value for B").press("Enter")
            page.locator("#btn-step").click()
            self.assertEqual(page.locator(".inspector-port-hex").last.inner_text(), "41 43")

            page.evaluate("() => { crypto.getRandomValues = bytes => { bytes.fill(170); return bytes; }; }")
            page.locator("#btn-randomize").click()
            self.assertEqual(page.locator(".inspector-port-hex").nth(1).inner_text(), "aa aa")
            browser.close()

    def test_data_source_formats_and_width_compatibility(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator('.palette-node[data-op="Input"]').click()

            source = page.locator(".cn-node").first
            format_el = page.locator("#data-source-format")
            value = page.locator("#data-source-value")
            format_el.select_option("binary")
            self.assertEqual(value.input_value(), "00000000")
            value.fill("01000001")
            page.locator("#data-source-apply").click()
            format_el.select_option("octal")
            self.assertEqual(value.input_value(), "101")
            format_el.select_option("decimal")
            self.assertEqual(value.input_value(), "65")
            format_el.select_option("base64")
            self.assertEqual(value.input_value(), "QQ==")
            format_el.select_option("hex")
            value.fill("ff")
            page.locator("#data-source-apply").click()
            format_el.select_option("text")
            self.assertEqual(format_el.input_value(), "hex")
            self.assertIn("Cannot change format", page.locator("#data-source-error").inner_text())
            value.fill("0x41")
            page.locator("#data-source-apply").click()
            format_el.select_option("text")
            self.assertEqual(value.input_value(), "A")
            value.fill("AB")
            page.locator("#data-source-apply").click()
            self.assertEqual(page.locator(".inspector-port-hex").first.inner_text(), "41 42")

            page.locator('.palette-node[data-op="Xor"]').click()
            gate = page.locator(".cn-node").nth(1)
            source_port = source.locator('.cn-port[data-is-output="true"]')
            gate_input = gate.locator('.cn-port[data-is-output="false"]').first
            source_port.dispatch_event("click")
            gate_input.dispatch_event("click")
            self.assertIn("16-bit output to 8-bit input", page.locator("#wire-mode-hint").inner_text())
            self.assertEqual(page.locator("#wire-layer .wire").count(), 0)

            source.locator(".cn-header").dispatch_event("mousedown")
            page.mouse.up()
            page.locator("#data-source-value").fill("A")
            page.locator("#data-source-apply").click()
            source_port.dispatch_event("click")
            gate_input.dispatch_event("click")
            self.assertEqual(page.locator("#wire-layer .wire").count(), 1)

            page.locator("#data-source-value").fill("AB")
            page.locator("#data-source-apply").click()
            self.assertIn("Disconnect the wire", page.locator("#data-source-error").inner_text())
            self.assertEqual(page.locator(".inspector-port-hex").first.inner_text(), "41")
            self.assertEqual(page.locator("#wire-layer .wire").count(), 1)
            page.locator("#data-source-value").fill("B")
            page.locator("#data-source-apply").click()
            page.locator("#btn-step").click()
            gate.locator(".cn-header").dispatch_event("mousedown")
            page.mouse.up()
            self.assertEqual(page.locator(".inspector-port-hex").last.inner_text(), "42")
            page.locator('.palette-node[data-op="Input"]').click()
            second = page.locator(".cn-node").last
            second.locator('.cn-port[data-is-output="true"]').dispatch_event("click")
            gate_input.dispatch_event("click")
            self.assertIn("already has a wire", page.locator("#wire-mode-hint").inner_text())
            self.assertEqual(page.locator("#wire-layer .wire").count(), 1)
            browser.close()

    def test_palette_inspector_and_responsive_layout(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator('.palette-node[data-op="Xor"]').click()
            node = page.locator(".cn-node").first
            self.assertEqual(node.count(), 1)
            self.assertTrue(node.evaluate("el => el.classList.contains('selected')"))

            input_field = page.get_by_label("Set hex value for A")
            input_field.fill("gg")
            input_field.press("Enter")
            self.assertIn("valid hex", page.locator("#inspector-content .inspector-error").first.inner_text())
            input_field.fill("0102")
            input_field.press("Enter")
            self.assertIn("exactly 1 byte", page.locator("#inspector-content .inspector-error").first.inner_text())
            input_field.fill("0a")
            input_field.press("Enter")
            self.assertEqual(page.locator(".inspector-port-hex").first.inner_text(), "0a")

            header = node.locator(".cn-header")
            before = node.bounding_box()
            box = header.bounding_box()
            page.mouse.move(box["x"] + 30, box["y"] + 10)
            page.mouse.down()
            page.mouse.move(box["x"] + 70, box["y"] + 35)
            page.mouse.up()
            after = node.bounding_box()
            self.assertAlmostEqual(after["x"] - before["x"], 40, delta=2)
            self.assertAlmostEqual(after["y"] - before["y"], 25, delta=2)

            node.locator('.cn-port[data-is-output="true"]').click()
            self.assertTrue(page.locator("#canvas-area").evaluate(
                "el => el.classList.contains('is-wiring')"))
            page.keyboard.press("Escape")
            self.assertFalse(page.locator("#canvas-area").evaluate(
                "el => el.classList.contains('is-wiring')"))

            for width in (320, 390):
                page.set_viewport_size({"width": width, "height": 720})
                page.wait_for_function("""() => {
                    const node = document.querySelector('.cn-node').getBoundingClientRect();
                    const canvas = document.querySelector('#canvas-area').getBoundingClientRect();
                    return node.right <= canvas.right + 1;
                }""")
                self.assertLessEqual(page.locator("#screen-sandbox").evaluate(
                    "el => el.scrollWidth - el.clientWidth"), 1)
                canvas = page.locator("#canvas-area").bounding_box()
                self.assertGreaterEqual(canvas["width"], width - 2)
                self.assertLessEqual(node.bounding_box()["x"] + node.bounding_box()["width"],
                                     canvas["x"] + canvas["width"] + 1)
                self.assertLessEqual(page.locator("#btn-step").bounding_box()["y"] +
                                     page.locator("#btn-step").bounding_box()["height"],
                                     canvas["y"])
                page.locator('.palette-node[data-op="SBox"]').click()
                self.assertGreaterEqual(page.locator(".cn-node").count(), 2)
            browser.close()

    def test_removing_wires_nodes_and_clearing_updates_circuit(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()

            def add_node(x):
                page.locator("#canvas-area").evaluate("""(canvas, x) => {
                    const transfer = new DataTransfer();
                    transfer.setData('op', 'Xor');
                    transfer.setData('width', '8');
                    const rect = canvas.getBoundingClientRect();
                    canvas.dispatchEvent(new DragEvent('drop', {
                        bubbles: true, cancelable: true, dataTransfer: transfer,
                        clientX: rect.left + x, clientY: rect.top + 120
                    }));
                }""", x)

            def circuit():
                page.locator("#btn-view-json").click()
                state = page.locator("#json-content").inner_text()
                page.locator("#btn-close-json").click()
                return json.loads(state)

            add_node(120)
            add_node(400)
            initial = circuit()
            source, target = initial["nodes"]
            output, input_port = source["outputs"][0], target["inputs"][0]

            def connect():
                page.locator(f'[data-port-id="{output}"]').click()
                page.locator(f'[data-port-id="{input_port}"]').click()

            connect()
            self.assertEqual(circuit()["connections"], [[output, input_port]])
            page.locator("#wire-layer .wire").dispatch_event("click")
            self.assertEqual(circuit()["connections"], [])
            self.assertFalse(page.locator(f'[data-port-id="{input_port}"]').evaluate(
                "el => el.classList.contains('connected')"))

            connect()
            page.locator(f'[data-port-id="{output}"]').click()
            page.locator(f'[data-node-id="{source["id"]}"] .cn-delete').click()
            state = circuit()
            self.assertEqual([node["id"] for node in state["nodes"]], [target["id"]])
            self.assertEqual(state["connections"], [])
            self.assertEqual(len(state["ports"]), 3)
            self.assertFalse(page.locator(f'[data-port-id="{input_port}"]').evaluate(
                "el => el.classList.contains('connected')"))
            self.assertFalse(page.locator("#btn-cancel-wire").is_visible())

            add_node(120)
            state = circuit()
            self.assertEqual(len({node["id"] for node in state["nodes"]}), 2)
            page.locator("#btn-clear-circuit").click()
            state = circuit()
            self.assertEqual((state["nodes"], state["ports"], state["connections"]), ([], [], []))
            self.assertEqual(page.locator(".cn-node").count(), 0)
            add_node(120)
            self.assertEqual(len(circuit()["nodes"]), 1)
            browser.close()


class TestSandboxHashes(unittest.TestCase):

    def test_hash_palette_on_narrow_screen(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 320, "height": 720})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Hashes & authentication").click()
            page.locator('.palette-node[data-op="Sha256"]').click()
            page.get_by_label("Set hex value for Message").fill("616263")
            page.get_by_label("Set hex value for Message").press("Enter")
            self.assertEqual(
                page.locator(".inspector-port-hex").last.inner_text().replace(" ", ""),
                hashlib.sha256(b"abc").hexdigest())
            self.assertLessEqual(page.locator("#screen-sandbox").evaluate(
                "el => el.scrollWidth - el.clientWidth"), 1)
            browser.close()

    def test_hash_nodes_match_standard_results(self):
        cases = [
            ("Md5", hashlib.md5(b"abc").hexdigest()),
            ("Sha1", hashlib.sha1(b"abc").hexdigest()),
            ("Sha256", hashlib.sha256(b"abc").hexdigest()),
            ("Sha512", hashlib.sha512(b"abc").hexdigest()),
            ("Sha3_224", hashlib.sha3_224(b"abc").hexdigest()),
            ("Sha3_256", hashlib.sha3_256(b"abc").hexdigest()),
            ("Sha3_384", hashlib.sha3_384(b"abc").hexdigest()),
            ("Sha3_512", hashlib.sha3_512(b"abc").hexdigest()),
            ("Shake128", hashlib.shake_128(b"abc").hexdigest(7)),
            ("Shake256", hashlib.shake_256(b"abc").hexdigest(7)),
            ("HmacSha256", hmac.new(b"key", b"abc", hashlib.sha256).hexdigest()),
            ("HmacSha256Verify", "01"),
        ]
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator("summary").filter(has_text="Hashes & authentication").click()
            page.locator("#hash-message-bytes").fill("3")
            page.locator("#hash-output-bytes").fill("7")
            page.locator("#hash-key-bytes").fill("3")
            for operation, expected in cases:
                page.locator(f'.palette-node[data-op="{operation}"]').click()
                page.get_by_label("Set hex value for Message").fill("616263")
                page.get_by_label("Set hex value for Message").press("Enter")
                if operation in ("HmacSha256", "HmacSha256Verify"):
                    page.get_by_label("Set hex value for Key").fill("6b6579")
                    page.get_by_label("Set hex value for Key").press("Enter")
                if operation == "HmacSha256Verify":
                    page.get_by_label("Set hex value for Tag").fill(
                        hmac.new(b"key", b"abc", hashlib.sha256).hexdigest())
                    page.get_by_label("Set hex value for Tag").press("Enter")
                page.locator("#btn-step").click()
                actual = page.locator(".inspector-port-hex").last.inner_text().replace(" ", "")
                self.assertEqual(actual, expected, operation)
                if operation == "HmacSha256Verify":
                    page.get_by_label("Set hex value for Tag").fill("00" * 32)
                    page.get_by_label("Set hex value for Tag").press("Enter")
                    page.locator("#btn-step").click()
                    self.assertEqual(page.locator(".inspector-port-hex").last.inner_text(), "00")
                page.locator("#btn-clear-circuit").click()

            page.locator("#hash-message-bytes").fill("0")
            page.locator('.palette-node[data-op="Sha256"]').click()
            self.assertEqual(page.locator(".inspector-port-hex").first.inner_text(), "(empty)")
            page.locator("#btn-step").click()
            self.assertEqual(
                page.locator(".inspector-port-hex").last.inner_text().replace(" ", ""),
                hashlib.sha256(b"").hexdigest())
            page.locator("#btn-clear-circuit").click()
            page.locator("#hash-key-bytes").fill("0")
            page.locator('.palette-node[data-op="HmacSha256"]').click()
            self.assertEqual(page.locator(".inspector-port-hex").nth(0).inner_text(), "(empty)")
            self.assertEqual(page.locator(".inspector-port-hex").nth(1).inner_text(), "(empty)")
            page.locator("#btn-step").click()
            self.assertEqual(
                page.locator(".inspector-port-hex").last.inner_text().replace(" ", ""),
                hmac.new(b"", b"", hashlib.sha256).hexdigest())
            browser.close()

    def test_hash_wiring_and_shake_drag_settings(self):
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            page.goto(BASE_URL)
            page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
            page.locator("#btn-open-sandbox").click()
            page.locator('.palette-node[data-op="Input"]').click()
            source = page.locator(".cn-node").first
            page.locator("#data-source-value").fill("616263")
            page.locator("#data-source-apply").click()
            page.locator("summary").filter(has_text="Hashes & authentication").click()
            page.locator("#hash-message-bytes").fill("3")
            page.locator("#hash-output-bytes").fill("7")
            page.evaluate("""() => {
                const transfer = new DataTransfer();
                document.querySelector('[data-op="Shake128"]').dispatchEvent(new DragEvent('dragstart', {
                    bubbles: true, cancelable: true, dataTransfer: transfer
                }));
                const canvas = document.querySelector('#canvas-area');
                const rect = canvas.getBoundingClientRect();
                canvas.dispatchEvent(new DragEvent('drop', {
                    bubbles: true, cancelable: true, dataTransfer: transfer,
                    clientX: rect.left + 400, clientY: rect.top + 200
                }));
            }""")
            node = page.locator(".cn-node").last
            source.locator('.cn-port[data-is-output="true"]').dispatch_event("click")
            node.locator('.cn-port[data-is-output="false"]').dispatch_event("click")
            node.locator(".cn-header").dispatch_event("mousedown")
            page.mouse.up()
            page.locator("#btn-step").click()
            self.assertEqual(
                page.locator(".inspector-port-hex").last.inner_text().replace(" ", ""),
                hashlib.shake_128(b"abc").hexdigest(7))
            page.locator("#hash-output-bytes").fill("0")
            page.locator('.palette-node[data-op="Shake256"]').click()
            self.assertIn("from 1 to 8191", page.locator("#hash-settings-error").inner_text())
            self.assertEqual(page.locator(".cn-node").count(), 2)
            browser.close()


if __name__ == "__main__":
    unittest.main()


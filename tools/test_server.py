import unittest
import time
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
                                return JSON.stringify({error: 'Unknown challenge'});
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
            page.locator("#py-rsa-loading").wait_for(state="visible")
            page.wait_for_function(
                "document.querySelector('#py-rsa-loading').textContent.includes('Unknown challenge')")
            self.assertFalse(page.locator("#py-rsa-content").is_visible())

            browser.close()

if __name__ == "__main__":
    unittest.main()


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
                            return JSON.stringify({error: 'Unknown challenge'});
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
                                clipped};
                    })""")
                self.assertGreater(len(results), 20)
                self.assertEqual([result for result in results if result.get("missing")
                                  or result.get("overflow", 0) > 1
                                  or result.get("navOverflow", 0) > 1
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


if __name__ == "__main__":
    unittest.main()


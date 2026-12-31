import re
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
            page.locator("#screen-ch-aes-padding-oracle #btn-query-oracle").click()
            feedback = page.locator("#oracle-feedback.ok")
            feedback.wait_for(state="visible")
            self.assertIn("VALID PADDING", feedback.inner_text())
            self.assertEqual(feedback.evaluate("el => getComputedStyle(el).borderTopWidth"), "1px")
            browser.close()


class LessonTestCase(unittest.TestCase):
    """Shared browser and helpers for tests that use a lesson the way a learner does."""

    @classmethod
    def setUpClass(cls):
        cls.playwright = sync_playwright().start()
        cls.browser = cls.playwright.chromium.launch(headless=True)

    @classmethod
    def tearDownClass(cls):
        cls.browser.close()
        cls.playwright.stop()

    def open_lesson(self, lesson):
        page = self.browser.new_page()
        self.addCleanup(page.close)
        page.goto(BASE_URL)
        page.wait_for_selector("#wasm-status-text:has-text('core engines ready')")
        page.locator("#btn-open-exercises").click()
        page.evaluate("id => document.querySelector(`[data-chapter-id=\"${id}\"]`).click()", lesson)
        return page, page.locator(f"#screen-ch-{lesson}")

    def enter(self, box, text):
        """Insert text as typing does, so the box's length limit applies."""
        box.fill("")
        box.focus()
        box.page.keyboard.insert_text(text)
        self.assertEqual(box.input_value(), text, "The box cut off the answer")

    def submit(self, screen, answer, position=-1):
        card = screen.locator(".ex-exercise").nth(position)
        self.enter(card.locator("input").first, answer)
        card.locator(".btn-check").click()
        return card.locator(".ex-feedback").inner_text()

    def assert_solved_by(self, screen, answer):
        self.assertTrue(self.submit(screen, answer[:-2] + "?}").startswith("✗"))
        self.assertTrue(self.submit(screen, answer).startswith("✓"))


class TestChallengeSolutions(LessonTestCase):
    """Solve each challenge through its own page, typing into the boxes a learner uses."""

    def test_xor_masked_linear_system(self):
        _, screen = self.open_lesson("xor-ctf")
        text = screen.inner_text()
        rows = re.findall(r"c(\d)\s*=\s*((?:p\d\s*⊕?\s*)+)", re.sub(r"\s+", "", text))
        self.assertEqual([int(bit) for bit, _ in rows], list(range(7, -1, -1)))
        matrix = [[int(bit) for bit in re.findall(r"p(\d)", terms)] for _, terms in rows]
        encrypt = lambda p: sum((sum(p >> bit & 1 for bit in terms) % 2) << (7 - i)
                                for i, terms in enumerate(matrix))
        decrypt = {encrypt(p): p for p in range(256)}
        self.assertEqual(len(decrypt), 256)
        kept = [int(data, 16) for mask, data in re.findall(r"\[([01]{8}), 0x(\w\w)\]", text)
                if mask.count("1") % 2]
        self.assert_solved_by(screen, "FLAG{%s}" % "".join(chr(decrypt[c]) for c in kept))

    def test_caesar_drift(self):
        _, screen = self.open_lesson("caesar-ctf")
        ciphertext = re.search(r"Ciphertext: (\S+)", screen.inner_text())[1]
        letters = [ord(c) - 65 for c in ciphertext if c.isalpha()]
        shift = [(letters[i] - (ord("FLAG"[i]) - 65)) % 26 for i in range(4)]
        plain = iter([chr((c - shift[i % 4]) % 26 + 65) for i, c in enumerate(letters)])
        self.assert_solved_by(screen, "".join(next(plain) if c.isalpha() else c for c in ciphertext))

    def test_pulc_codebook(self):
        _, screen = self.open_lesson("pulc256-ctf")
        screen.locator("#btn-get-ciphertext").click()
        self.enter(screen.locator("#pulc-oracle-input"), bytes(range(256)).hex())
        screen.locator("#btn-query-oracle").click()
        log = screen.locator("#pulc-term-log").text_content()
        target = bytes.fromhex(re.search(r"\(hex\): ([0-9a-f]+)", log)[1])
        codebook = bytes.fromhex(re.search(r"Output: ([0-9a-f]+)", log)[1])
        self.assert_solved_by(screen, "".join(chr(codebook.index(c)) for c in target))

    def test_ctr_nonce_reuse(self):
        _, screen = self.open_lesson("ctr-nonce-reuse-ctf")
        lines = lambda: screen.locator("#ctr-term-log .term-line").all_text_contents()
        screen.locator("#btn-get-ctr-ciphertext").click()
        target = bytes.fromhex(lines()[-1].split()[-1])
        self.enter(screen.locator("#ctr-oracle-input"), "00" * len(target))
        screen.locator("#btn-query-ctr-oracle").click()
        keystream = bytes.fromhex(lines()[-1].split()[-1])
        memo = bytes(a ^ b for a, b in zip(target, keystream)).decode()
        self.assert_solved_by(screen, re.search(r"FLAG\{.*?\}", memo)[0])

    def test_des_byte_at_a_time(self):
        _, screen = self.open_lesson("des-ctf")

        def query(prefix):
            screen.locator("#des-prefix-input").fill(prefix.hex())
            screen.locator("#des-oracle-btn").click()
            return screen.locator("#des-oracle-output").inner_text().split(" | ")

        self.assertIn("".join(query(b"")), screen.locator(".ex-exercise .ex-code-banner").inner_text())
        flag = b""
        while not flag.endswith(b"}"):
            wanted = query(b"A" * (7 - len(flag) % 8))[len(flag) // 8]
            start = (b"A" * 7 + flag)[-7:]
            for first in range(32, 127, 16):
                guesses = range(first, min(first + 16, 127))
                blocks = query(b"".join(start + bytes([guess]) for guess in guesses))[:len(guesses)]
                if wanted in blocks:
                    flag += bytes([guesses[blocks.index(wanted)]])
                    break
            else:
                self.fail(f"No match after {flag}")
        self.assert_solved_by(screen, flag.decode())

    def test_des_key_search(self):
        from Crypto.Cipher import DES  # The library the lesson recommends for this search.

        page, screen = self.open_lesson("des-bruteforce-ctf")
        known = bytes.fromhex(screen.locator("#known-plaintext-banner").inner_text().split()[-1])
        with page.expect_download() as download:
            screen.locator("#dl-ciphertext-btn").click()
        with open(download.value.path()) as intercept:
            ciphertext = bytes.fromhex(intercept.read())
        for number in range(2**20):
            if number & 0x010101:
                continue  # DES ignores the lowest bit of each key byte, so these keys are repeats.
            cipher = DES.new(number.to_bytes(8, "big"), DES.MODE_ECB)
            if cipher.decrypt(ciphertext[:8]).startswith(known):
                break
        memo = cipher.decrypt(ciphertext).decode()
        self.assert_solved_by(screen, re.search(r"CTF\{.*?\}", memo)[0])

    def test_rsa_private_key(self):
        """Uses the real Python engine, which the browser downloads from the Pyodide CDN."""
        _, screen = self.open_lesson("rsa-practice")
        screen.locator("#py-rsa-content").wait_for(timeout=90000)
        p, q, e = (int(screen.locator(f"#py-rsa-{name}").inner_text()) for name in "pqe")
        d = pow(e, -1, (p - 1) * (q - 1))
        for answer, result in ((d + 1, "error"), (d, "success")):
            self.enter(screen.locator("#py-rsa-input"), str(answer))
            screen.locator("#py-rsa-submit").click()
            screen.locator(f"#py-rsa-fb.{result}").wait_for()

    def test_aes_bit_flipping(self):
        _, screen = self.open_lesson("aes-bitflip")
        for padding in ("", "A" * 240):
            self.enter(screen.locator("#bf-input"), "adminXtrue" + padding)
            screen.locator("#bf-encrypt-btn").click()
            ciphertext = screen.locator("#bf-ct-output").input_value()
            self.assertIn("does not contain", self.submit(screen, ciphertext))
            forged = bytearray.fromhex(ciphertext)
            forged[21] ^= ord("X") ^ ord("=")
            self.assertIn("Success", self.submit(screen, forged.hex()))

    def test_aes_padding_oracle(self):
        _, screen = self.open_lesson("aes-padding-oracle")

        def valid_ivs(ivs, block):
            screen.locator("#input-oracle-iv").fill("\n".join(iv.hex() for iv in ivs))
            screen.locator("#input-oracle-ct").fill(block.hex())
            screen.locator("#btn-query-oracle").click()
            feedback = screen.locator("#oracle-feedback").text_content()
            if len(ivs) == 1:
                return ivs if "INVALID" not in feedback else []
            return [bytes.fromhex(iv) for iv in re.findall(r"^[0-9a-f]{32}$", feedback, re.M)]

        previous = bytes.fromhex(screen.locator("#target-iv").inner_text())
        ciphertext = bytes.fromhex(screen.locator("#target-ct").inner_text())
        plain = b""
        for start in range(0, len(ciphertext), 16):
            block = ciphertext[start:start + 16]
            decrypted = bytearray(16)
            for i in range(15, -1, -1):
                pad = 16 - i
                tail = bytes(byte ^ pad for byte in decrypted[i + 1:])
                found = valid_ivs([bytes(i) + bytes([guess]) + tail for guess in range(256)], block)
                if i == 15:  # Rule out padding longer than one byte.
                    found = [iv for iv in found if valid_ivs([iv[:14] + bytes([iv[14] ^ 1]) + iv[15:]], block)]
                self.assertEqual(len(found), 1)
                decrypted[i] = found[0][i] ^ pad
            plain += bytes(a ^ b for a, b in zip(decrypted, previous))
            previous = block
        flag = plain[:-plain[-1]].decode()
        self.enter(screen.locator("#input-flag"), flag)
        screen.locator("#btn-submit-flag").click()
        self.assertTrue(screen.locator("#submit-feedback").inner_text().startswith("✓"))

    def test_aes_iv_as_key(self):
        page, screen = self.open_lesson("aes-iv-key")
        refusals = []
        page.on("dialog", lambda dialog: (refusals.append(dialog.message), dialog.accept()))

        def oracle(name, value):
            screen.locator(f"#ivk-{name}-in").fill(value)
            screen.locator(f"#ivk-{name}-btn").click()
            return screen.locator(f"#ivk-{name}-out").input_value()

        target = screen.locator("#ivkey-target-banner").inner_text().split()[-1]
        self.assertEqual(oracle("dec", target), "")
        self.assertIn("Refused", refusals[0])
        first = oracle("enc", "00" * 16)[:32]
        plain = bytes.fromhex(oracle("dec", first + "00" * 16 + first))
        key = bytes(a ^ b for a, b in zip(plain[:16], plain[32:]))
        flag = page.evaluate("""async ([key, data]) => {
            const bytes = hex => Uint8Array.from(hex.match(/../g), pair => parseInt(pair, 16));
            const aes = await crypto.subtle.importKey('raw', bytes(key), 'AES-CBC', false, ['decrypt']);
            return new TextDecoder().decode(await crypto.subtle.decrypt(
                {name: 'AES-CBC', iv: bytes(key)}, aes, bytes(data)));
        }""", [key.hex(), target])
        self.assert_solved_by(screen, flag)

    def test_maccelijk_forgery(self):
        _, screen = self.open_lesson("aes-maccelijk")
        block, zero = "00112233445566778899aabbccddeeff", "00" * 16

        def query(message):
            self.enter(screen.locator("#mac-query-input"), message)
            screen.locator("#mac-query-btn").click()
            return screen.locator("#mac-tag-output").input_value()

        def verify(message, tag):
            self.enter(screen.locator("#vfy-msg-input"), message)
            self.enter(screen.locator("#vfy-tag-input"), tag)
            screen.locator("#vfy-check-btn").click()
            return screen.locator("#vfy-result-fb").inner_text()

        self.assertEqual(query("0011"), "")  # Malformed input must not use up the query.
        message = block + zero + zero
        tag = query(message)
        self.assertTrue(screen.locator("#mac-query-btn").is_disabled())
        self.assertIn("already gave you", verify(message, tag))
        self.assertTrue(screen.locator("#vfy-check-btn").is_disabled())

        screen.locator("#mac-reset-btn").click()
        old_tag, tag = tag, query(message)
        self.assertNotEqual(tag, old_tag)
        extension = "%032x" % (int(block, 16) ^ int(tag, 16))
        self.assertIn("Forgery accepted", verify(block + extension + zero + zero, tag))

        for position, answer in enumerate(("zero-n1", "nonzero")):
            card = screen.locator(".ex-exercise").nth(position)
            card.locator(f"input[value='{answer}']").check()
            card.locator(".btn-check").click()
            self.assertTrue(card.locator(".ex-feedback").inner_text().startswith("✓"))

    def test_sha1_collision_extension(self):
        _, screen = self.open_lesson("sha1-collision-extension")
        s, m, m_prime, target = screen.locator("#collision-materials code").all_inner_texts()
        self.assertNotEqual(m, m_prime)
        digests = []
        for box, message in (("a", s + m + target), ("b", s + m_prime + target)):
            self.enter(screen.locator(f"#msg-{box}-input"), message)
            digests.append(hashlib.sha1(bytes.fromhex(message)).hexdigest())
        self.assertEqual(digests[0], digests[1])
        screen.locator("#submit-ctf-btn").click()
        self.assertIn("Collision demonstrated", screen.locator("#ctf-feedback").inner_text())


class TestLessonDrills(LessonTestCase):
    """Check the randomized drills and simulators against results calculated here."""

    def check_drills(self, lesson, solvers, rounds=40):
        _, screen = self.open_lesson(lesson)
        cards = screen.locator(".ex-exercise:has(.btn-reroll)").element_handles()
        self.assertEqual(len(cards), len(solvers))
        answer = """(card, text) => {
            card.querySelector('input').value = text;
            card.querySelector('.btn-check').click();
            return card.querySelector('.ex-feedback').textContent;
        }"""
        for card, solve in zip(cards, solvers):
            seen, previous = set(), None
            for _ in range(rounds):
                task, values = card.evaluate("""card => [
                    card.querySelector('.ex-body-target').textContent.replace(/\\s+/g, ' '),
                    [...card.querySelectorAll('.ex-data-row .accent')].map(value => value.textContent)]""")
                self.assertNotEqual(task, previous, "Randomize Values changed nothing")
                previous = task
                seen.add(task)
                right = solve(values, task)
                wrong = right[:-1] + ("1" if right[-1] == "0" else "0") if isinstance(right, str) else right + 3
                if not isinstance(right, str):
                    self.assertGreaterEqual(right, 0, task)
                self.assertTrue(card.evaluate(answer, str(right)).startswith("✓"), (task, right))
                self.assertTrue(card.evaluate(answer, str(wrong)).startswith("✗"), (task, wrong))
                card.evaluate("card => card.querySelector('.btn-reroll').click()")
            self.assertGreaterEqual(len(seen), 4)

    def test_fixed_questions(self):
        find = lambda pattern: lambda text: int(re.search(pattern, text)[1])

        def caesar_word(text):
            word, shift = re.search(r"P = ([A-Z]+)\s+Shift = (\d+)", text).groups()
            return "".join(chr((ord(c) - 65 + int(shift)) % 26 + 65) for c in word)

        def caesar_key(text):
            cipher, plain = re.search(r"is ([A-Z]+)\..*'([A-Z]+)'", text).groups()
            return (ord(cipher[0]) - ord(plain[0])) % 26

        def rsa_decrypt(text):
            c, n, d = (find(name + r" = (\d+)")(text) for name in ("C'", "n", "d"))
            return pow(c, d, n)

        questions = {
            ("data-foundations", 0): lambda text: format(int(re.search(r"0x(\w\w)", text)[1], 16), "08b"),
            ("data-foundations", 1): lambda text: format(find(r"value of (\d+)")(text), "02x"),
            ("caesar", 0): caesar_word,
            ("caesar", 1): caesar_key,
            ("aes-theory", 0): lambda _: 10,
            ("hash-theory", 0): lambda _: hashlib.sha256().digest_size * 8,
            ("sponge-theory", 0): lambda text: find(r"c = (\d+)")(text) // 2,
            ("schnorr-zkp", 0): lambda text: (find(r"v = (\d+)")(text) - find(r"c = (\d+)")(text)
                                              * find(r"a = (\d+)")(text)) % find(r"q = (\d+)")(text),
            ("rsa-practice", 0): lambda text: (find(r"p = (\d+)")(text) - 1) * (find(r"q = (\d+)")(text) - 1),
            ("rsa-practice", 1): rsa_decrypt,
        }
        for (lesson, position), solve in questions.items():
            with self.subTest(lesson=lesson, position=position):
                _, screen = self.open_lesson(lesson)
                text = screen.locator(".ex-exercise").nth(position).locator(".ex-body-target").text_content()
                answer = str(solve(re.sub(r"\s+", " ", text)))
                self.assertTrue(self.submit(screen, answer, position).startswith("✓"), answer)

        _, screen = self.open_lesson("aes-theory")
        question = screen.locator(".ex-exercise").nth(2)
        row, column = re.search(r"0x(\w)(\w)", question.locator(".ex-body-target").inner_text()).groups()
        table = screen.locator("table", has_text="7C").evaluate(
            "table => [...table.rows].map(row => [...row.cells].map(cell => cell.textContent.trim()))")
        entry = next(cells for cells in table if cells[0].upper().strip("X_").startswith(row))[int(column, 16) + 1]
        self.assertTrue(self.submit(screen, entry, 2).startswith("✓"), entry)

    def test_choice_questions_accept_exactly_one_option(self):
        page, _ = self.open_lesson("foundations")
        page.route("**/pyodide.mjs", lambda route: route.abort())
        page.evaluate("document.querySelectorAll('.folder-item').forEach(item => item.click())")
        accepted = page.evaluate("""() => [...document.querySelectorAll('.ex-exercise')]
            .filter(card => card.querySelector('input[type=radio]'))
            .map(card => [card.id, [...card.querySelectorAll('input[type=radio]')].filter(option => {
                option.checked = true;
                card.querySelector('.btn-check').click();
                return card.querySelector('.ex-feedback').textContent.startsWith('✓');
            }).length])""")
        self.assertGreater(len(accepted), 25)
        self.assertEqual([card for card in accepted if card[1] != 1], [])

    def test_xor_drills(self):
        def xor_all(_, task):
            result = 0
            for value in re.findall(r"[01]{8}", task):
                result ^= int(value, 2)
            return format(result, "08b")

        self.check_drills("xor-practice", [xor_all] * 3)

    def test_discrete_logarithm_drills(self):
        number = lambda label, task: int(re.search(re.escape(label) + r"\s*(\d+)", task)[1])

        def crt(_, task):
            (r1, m1), (r2, m2) = [map(int, pair) for pair in re.findall(r"x ≡ (\d+) \(mod (\d+)\)", task)]
            return next(x for x in range(m1 * m2) if x % m1 == r1 and x % m2 == r2)

        def smooth(values, task):
            base = re.search(r"B = \{([\d, ]+)\}", task)[1].split(",")
            return sum(int(values[0]) % int(prime) == 0 for prime in base)

        self.check_drills("dlog-cryptanalysis-practice", [
            lambda _, task: next(m for m in range(100) if m * m >= number("n =", task)),
            lambda _, task: pow(number("Generator (g)", task), -number("Step Size (m)", task), number("Modulus (p)", task)),
            lambda _, task: next(x for x in range(number("n =", task)) if
                                 pow(number("Generator (g)", task), x, number("p =", task)) == number("Target (h)", task)),
            crt,
            smooth,
        ])

    def test_caesar_drills(self):
        shift = lambda word, k: "".join(chr((ord(c) - 65 + k) % 26 + 65) for c in word)
        self.check_drills("caesar-practice", [
            lambda v, _: shift(v[0], int(v[1])),
            lambda v, _: shift(v[0], -int(v[1])),
            lambda v, _: (ord(v[1][0]) - ord(v[0][0])) % 26,
        ])

    def test_schnorr_drills(self):
        ints = lambda values: [int(value) for value in values]

        def verify(values, _):
            A, c, r = ints(values)
            return pow(2, r, 23) * pow(A, c, 23) % 23

        self.check_drills("schnorr-practice", [
            lambda v, _: pow(2, int(v[0]), 23),
            lambda v, _: sum(ints(v)) % 11,
            lambda v, _: (int(v[0]) - int(v[1]) * int(v[2])) % 11,
            verify,
        ])

    def test_ecc_drills(self):
        points = [(x, y) for x in range(13) for y in range(13) if (y * y - x**3 - 5 * x - 4) % 13 == 0]
        self.assertEqual(len(points) + 1, 17)
        pair = lambda text: tuple(int(n) for n in re.findall(r"\d+", text))

        def add(p, q):
            if p[0] == q[0]:
                slope = (3 * p[0] ** 2 + 5) * pow(2 * p[1], -1, 13)
            else:
                slope = (q[1] - p[1]) * pow(q[0] - p[0], -1, 13)
            x = (slope * slope - p[0] - q[0]) % 13
            return x, (slope * (p[0] - x) - p[1]) % 13

        def shared_secret(values, _):
            point = bob = pair(values[1])
            for _ in range(int(values[0]) - 1):
                point = add(point, bob)
            self.assertIn(point, points)
            return point[0]

        def collision(values, _):
            (a1, b1), (a2, b2) = map(pair, values)
            return next(d for d in range(17) if (a1 + b1 * d - a2 - b2 * d) % 17 == 0)

        self.check_drills("ecc-practice", [
            lambda v, _: add(pair(v[0]), pair(v[0]))[0],
            lambda v, _: next(y for x, y in points if x == int(v[0]) and y % 2 == int(v[1][0])),
            shared_secret,
            collision,
        ])

    def test_hash_drills(self):
        number = lambda pattern, task: int(re.search(pattern, task)[1])

        def permutation_calls(_, task):
            rate, digest = number(r"r = (\d+)", task), number(r"n = (\d+)", task)
            message = number(r"of length (\d+) bits using", task)
            return message // rate + 1 + (digest - 1) // rate

        self.check_drills("hash-practice", [
            lambda _, task: number(r"b = (\d+)", task) - 2 * number(r"at least (\d+) bits", task),
            lambda _, task: number(r"b = (\d+)", task) // 2 - 1,
            permutation_calls,
        ])

    def test_sha256_visualizer_reaches_the_published_digest(self):
        _, screen = self.open_lesson("hash-theory")
        screen.locator("#hash-btn-step").click()
        # Register A after round 1, from the NIST worked example for "abc".
        self.assertEqual(screen.locator(".hash-state-cell").first.inner_text().lower()[-8:], "5d6aebcd")
        screen.locator("#hash-btn-run").click()
        self.assertIn(hashlib.sha256(b"abc").hexdigest(), screen.locator("#hash-step-note").inner_text())

    def test_rsa_simulator_never_mixes_keys(self):
        page, screen = self.open_lesson("rsa-theory")
        dialogs = []
        page.on("dialog", lambda dialog: (dialogs.append(dialog.message), dialog.accept()))
        text = lambda selector: screen.locator(selector).inner_text()
        go = lambda button, times: [screen.locator(f"#rsa-{button}-btn").click() for _ in range(times)]

        def lock(message):
            self.enter(screen.locator("#rsa-msg-input"), message)
            screen.locator("#rsa-encrypt-btn").click()

        go("next", 2)
        lock("42")
        page.wait_for_timeout(300)
        lock("42")  # Pressing again during the trace must start it over.
        screen.locator("#rsa-encrypt-result").wait_for()
        e = 3
        self.assertEqual(screen.locator("#rsa-encrypt-trace-body tr").count(),
                         len(bin(e)) - 2 + bin(e).count("1"))
        self.assertIn(str(pow(42, e, 17 * 23)), text("#rsa-encrypt-result"))

        go("back", 2)
        screen.locator("#rsa-p-select").select_option("23")  # Equal primes are refused.
        self.assertEqual(len(dialogs), 1)
        self.assertEqual(screen.locator("#rsa-p-select").input_value(), "17")
        screen.locator("#rsa-p-select").select_option("29")
        self.assertEqual(text("#rsa-n-out"), str(29 * 23))
        go("next", 3)  # The old message is gone, so step 4 stays closed.
        self.assertEqual(len(dialogs), 2)
        self.assertFalse(screen.locator("#rsa-decrypt-btn").is_visible())
        lock("42")
        go("next", 1)
        screen.locator("#rsa-decrypt-btn").click()
        screen.locator("#rsa-decrypt-result .rsa-success").wait_for()

    def test_menu_order_numbering_and_strict_numbers(self):
        page, screen = self.open_lesson("dlog-cryptanalysis-practice")
        numbers = page.locator(".item-num").all_text_contents()
        sections = [int(number.split(".")[0]) for number in numbers]
        self.assertEqual(sections, sorted(sections))

        page.evaluate("document.querySelectorAll('.folder-item').forEach(item => item.click())")
        for lesson in page.locator('[id^="screen-ch-"]').all():
            shown = lesson.locator(".ex-ex-num").all_text_contents()
            self.assertEqual(shown, [str(i + 1) for i in range(len(shown))], lesson.get_attribute("id"))

        page.evaluate("document.querySelector('[data-chapter-id=\"aes-theory\"]').click()")
        card = page.locator("#screen-ch-aes-theory .ex-exercise").first
        for text, accepted in (("10xyz", False), ("10", True)):
            self.enter(card.locator("input"), text)
            card.locator(".btn-check").click()
            self.assertEqual(card.locator(".ex-feedback").inner_text().startswith("✓"), accepted, text)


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


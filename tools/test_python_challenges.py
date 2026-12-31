"""Checks the Python challenges through the browser bridge, without a browser."""
import contextlib
import io
import json
import re
import sys
import unittest
from pathlib import Path
from unittest import mock

# The build script copies the engine directory as is, so avoid adding caches to it.
sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
CHAPTERS = ROOT / "frontend" / "app" / "chapters"
sys.path.insert(0, str(ROOT / "challenge-engine" / "python"))

try:
    from fastapi import HTTPException
except ImportError:
    HTTPException = None

import pyodide_bridge  # noqa: E402
import registry  # noqa: E402

RSA_ID = "rsa-private-key-challenge"


def quiet(function, *args):
    """Calls into the engine while hiding its discovery log."""
    with contextlib.redirect_stdout(io.StringIO()):
        return function(*args)


class TestLessonChallenges(unittest.TestCase):

    def test_every_challenge_requested_by_a_lesson_is_registered(self):
        quiet(registry.discover_challenges)
        requested = {}
        for path in CHAPTERS.glob("*/*.js"):
            source = path.read_text(encoding="utf-8")
            if "python-engine.js" not in source:
                continue
            ids = re.findall(r"challengeId\s*=\s*['\"]([^'\"]+)['\"]", source)
            self.assertTrue(ids, f"No challengeId found in {path}")
            requested.update({challenge_id: path.name for challenge_id in ids})

        self.assertIn(RSA_ID, requested)
        missing = {i: name for i, name in requested.items() if i not in registry.REGISTRY}
        self.assertEqual(missing, {})


class TestRsaPrivateKeyChallenge(unittest.TestCase):

    @classmethod
    def setUpClass(cls):
        quiet(registry.discover_challenges)
        cls.challenge = registry.REGISTRY[RSA_ID]

    def test_generated_keys_are_valid_and_reproducible(self):
        moduli = set()
        for seed in range(5000):
            c = self.challenge.generate(seed)
            self.assertEqual(c, self.challenge.generate(seed))
            n, phi, d = c.p * c.q, (c.p - 1) * (c.q - 1), int(c.expected_answer())
            self.assertNotEqual(c.p, c.q)
            self.assertNotEqual(n, 437, "Exercise 1.2 prints the answer for this modulus")
            self.assertNotEqual(d, c.e)
            self.assertTrue(0 < d < phi)
            self.assertEqual(c.e * d % phi, 1)
            self.assertEqual(pow(pow(2, c.e, n), d, n), 2)
            moduli.add(n)
        self.assertGreater(len(moduli), 40)

    def test_bridge_payload_does_not_include_the_answer(self):
        payload = json.loads(quiet(pyodide_bridge.get_challenge_payload, RSA_ID, 437))["result"]
        self.assertEqual(set(payload), {"challenge_id", "seed", "p", "q", "e"})

    def test_bridge_checks_submissions(self):
        c = self.challenge.generate(437)
        d, phi = int(c.expected_answer()), (c.p - 1) * (c.q - 1)

        def check(answer):
            return json.loads(quiet(
                pyodide_bridge.check_challenge_submission, RSA_ID, 437, answer))

        self.assertTrue(check(f" {d} ")["correct"])
        self.assertIn("reduce", check(str(d + phi))["message"])
        for wrong in (str(d + 1), "0", "-1", "", "abc", "1.5"):
            with self.subTest(answer=wrong):
                result = check(wrong)
                self.assertNotIn("error", result)
                self.assertFalse(result["correct"])
                self.assertNotIn(str(d), result["message"])


@unittest.skipIf(HTTPException is None, "FastAPI is not installed")
class TestChallengeServer(unittest.TestCase):

    @classmethod
    def setUpClass(cls):
        cls.server = quiet(__import__, "server")

    def call(self, challenge_id, method_name="to_payload"):
        request = self.server.MethodCallRequest(seed=437, method_name=method_name)
        return quiet(self.server.call_method, challenge_id, request)

    def test_known_challenge_returns_its_payload(self):
        self.assertEqual(self.call(RSA_ID)["result"]["challenge_id"], RSA_ID)

    def test_unknown_challenge_is_not_found(self):
        with self.assertRaises(HTTPException) as caught:
            self.call("no-such-challenge")
        self.assertEqual(caught.exception.status_code, 404)

    def test_errors_inside_a_challenge_are_not_reported_as_not_found(self):
        with mock.patch.object(registry.BaseChallenge, "generate", side_effect=ValueError("bug")), \
                mock.patch.object(self.server, "get_challenge_instance",
                                  lambda *_: registry.BaseChallenge.generate(1)):
            with self.assertRaisesRegex(ValueError, "bug"):
                self.call(RSA_ID)


if __name__ == "__main__":
    unittest.main()

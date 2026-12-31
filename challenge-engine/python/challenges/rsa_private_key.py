import math
import random
from dataclasses import dataclass
from base import BaseChallenge, ValidationResult

# Deliberately tiny so the arithmetic can be done by hand. Never use for real keys.
TOY_PRIMES = [11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47]
PUBLIC_EXPONENTS = [3, 5, 7, 11, 13, 17, 19, 23]

# The practice page prints the private exponent for this modulus in exercise 1.2.
WORKED_EXAMPLE_MODULUS = 19 * 23


@dataclass
class RsaPrivateKeyChallenge(BaseChallenge):
    """Recover d = e^-1 mod phi(n) from toy RSA parameters (educational only)."""
    challenge_id = "rsa-private-key-challenge"
    seed: int
    p: int
    q: int
    e: int

    @classmethod
    def generate(cls, seed: int) -> "RsaPrivateKeyChallenge":
        rng = random.Random(seed)

        p, q = rng.sample(TOY_PRIMES, 2)
        while p * q == WORKED_EXAMPLE_MODULUS:
            p, q = rng.sample(TOY_PRIMES, 2)

        phi = (p - 1) * (q - 1)
        # Skip exponents that are their own inverse: the answer would be e itself.
        e = rng.choice([
            e for e in PUBLIC_EXPONENTS
            if math.gcd(e, phi) == 1 and e * e % phi != 1
        ])
        return cls(seed=seed, p=p, q=q, e=e)

    def to_payload(self) -> dict:
        return {
            "challenge_id": self.challenge_id,
            "seed": self.seed,
            "p": self.p,
            "q": self.q,
            "e": self.e,
        }

    def expected_answer(self) -> str:
        return str(pow(self.e, -1, (self.p - 1) * (self.q - 1)))

    def check(self, submission: str) -> ValidationResult:
        try:
            d = int(str(submission).strip())
        except ValueError:
            return ValidationResult(
                correct=False,
                message="Enter d as a whole number, for example 42."
            )

        expected = int(self.expected_answer())
        phi = (self.p - 1) * (self.q - 1)

        if d == expected:
            return ValidationResult(
                correct=True,
                message=f"🎉 Correct! {self.e} · {d} ≡ 1 (mod {phi})."
            )
        if d % phi == expected:
            return ValidationResult(
                correct=False,
                message="Close! That is an inverse of e, but reduce it to the range 0 < d < φ(n)."
            )
        return ValidationResult(
            correct=False,
            message="Incorrect. Compute φ(n) = (p-1)(q-1), then find d with e · d ≡ 1 (mod φ(n))."
        )

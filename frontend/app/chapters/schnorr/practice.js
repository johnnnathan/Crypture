import { createDynamicExercise } from '../../exercise-kit.js';

/** Modular exponentiation: (base^exp) mod m, for small non-negative integers. */
function modPow(base, exp, m) {
  let result = 1;
  for (let i = 0; i < exp; i++) result = (result * base) % m;
  return result;
}

const mod = (x, m) => ((x % m) + m) % m;
const randInt = (min, max) => min + Math.floor(Math.random() * (max - min + 1));

// Toy group: g = 2 has prime order q = 11 modulo p = 23.
const P = 23;
const Q = 11;
const G = 2;

const rows = (...items) => `<div class="ex-data-block">${items.map(([label, value]) =>
  `<div class="ex-data-row"><span>${label}</span><span class="accent">${value}</span></div>`).join('')}</div>`;

export const schnorrPractice = {
  id: 'schnorr-practice',
  num: '02.1',
  tag: 'Schnorr Signatures',
  tagClass: 'schnorr',
  category: 'Practice',
  title: 'Schnorr — Mathematical Step-Through',
  desc: 'Master the core algorithms of Schnorr signing and verification through randomized step-by-step calculations.',
  concepts: ['Commitment', 'Challenge Hash', 'Response', 'Verification'],
  topbarTitle: 'Exercise 02.1 — Schnorr Practice',

  blocks: [
    {
      kind: 'text',
      heading: 'h2',
      title: 'Randomized Algorithm Walkthrough',
      html: `
        <p class="ex-p">
          Calculate each step of a Schnorr signature by hand, with the same symbols as the theory page. The toy group has prime $p = ${P}$ and generator $g = ${G}$ of prime order $q = ${Q}$. Real systems use far larger numbers.
        </p>`
    },
    {
      kind: 'formula',
      title: 'The Four Steps',
      lines: [
        'Commitment: $V = g^v \\bmod p$',
        'Challenge: $c = h(V, m)$',
        'Response: $r = (v - c \\cdot a) \\bmod q$',
        'Verification: $V = g^r \\cdot A^c \\bmod p$',
      ],
      note: 'Exponents are calculated modulo $q$, group elements modulo $p$. The private key is $a$ and the public key is $A = g^a \\bmod p$.',
    },
    {
      kind: 'exerciseGroup',
      title: 'Drills',
      items: [
        createDynamicExercise({
          title: 'Step 1: Commitment',
          hint: `Calculate $V = g^v \\bmod p$ with $g = ${G}$ and $p = ${P}$.`,
          inputLabel: 'V =',
          generateData: () => {
            const v = randInt(2, Q - 1);
            const V = modPow(G, v, P);
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Alice picks a secret ephemeral key $v$. Compute her commitment $V$.</p>
                  ${rows(['Ephemeral key $v$', v])}
                </div>`,
              check: (val) => val === V
                ? { correct: true, message: `Correct! $V = ${G}^{${v}} \\bmod ${P} = ${V}$.` }
                : { correct: false, message: `Incorrect. Evaluate $${G}^{${v}} \\bmod ${P}$.` }
            };
          }
        }),

        createDynamicExercise({
          title: 'Step 2: Challenge',
          hint: `Compute $c = (V + m) \\bmod q$ with $q = ${Q}$.`,
          inputLabel: 'c =',
          generateData: () => {
            const V = modPow(G, randInt(1, Q - 1), P);
            const m = randInt(1, 20);
            const c = (V + m) % Q;
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">A real signature uses a cryptographic hash. To keep this doable by hand, use the toy function $h(V, m) = (V + m) \\bmod q$, which is not secure.</p>
                  ${rows(['Commitment $V$', V], ['Message $m$', m])}
                </div>`,
              check: (val) => val === c
                ? { correct: true, message: `Correct! $c = (${V} + ${m}) \\bmod ${Q} = ${c}$.` }
                : { correct: false, message: `Incorrect. Evaluate $(${V} + ${m}) \\bmod ${Q}$.` }
            };
          }
        }),

        createDynamicExercise({
          title: 'Step 3: Response',
          hint: 'Compute $r = (v - c \\cdot a) \\bmod q$. If the result is negative, add $q$ until it is between $0$ and $q - 1$.',
          inputLabel: 'r =',
          generateData: () => {
            const v = randInt(1, Q - 1);
            const c = randInt(1, Q - 1);
            const a = randInt(1, Q - 1);
            const r = mod(v - c * a, Q);
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Compute the response $r$ from the ephemeral key, the challenge and Alice's private key.</p>
                  ${rows(['Ephemeral key $v$', v], ['Challenge $c$', c], ['Private key $a$', a])}
                </div>`,
              check: (val) => val === r
                ? { correct: true, message: `Correct! $r = (${v} - ${c} \\cdot ${a}) \\bmod ${Q} = ${r}$.` }
                : { correct: false, message: `Incorrect. Evaluate $(${v} - ${c} \\cdot ${a}) \\bmod ${Q}$ and give a result between $0$ and $${Q - 1}$.` }
            };
          }
        }),

        createDynamicExercise({
          title: 'Step 4: Verification',
          hint: 'Reduce $g^r$ and $A^c$ modulo $p$ separately, then multiply and reduce again.',
          inputLabel: 'gʳ · Aᶜ mod p =',
          generateData: () => {
            const a = randInt(1, Q - 1);
            const v = randInt(1, Q - 1);
            const c = randInt(1, Q - 1);
            const r = mod(v - c * a, Q);
            const A = modPow(G, a, P);
            const V = modPow(G, v, P);
            const left = modPow(G, r, P);
            const right = modPow(A, c, P);
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Bob receives a valid signature and only knows Alice's public key. Compute the value he compares with the commitment $V$.</p>
                  ${rows(['Public key $A$', A], ['Challenge $c$', c], ['Response $r$', r])}
                </div>`,
              check: (val) => val === V
                ? { correct: true, message: `Correct! $${G}^{${r}} \\cdot ${A}^{${c}} \\equiv ${left} \\cdot ${right} \\equiv ${V} \\pmod{${P}}$, which equals Alice's commitment $V$.` }
                : { correct: false, message: `Incorrect. First find $${G}^{${r}} \\bmod ${P}$ and $${A}^{${c}} \\bmod ${P}$, then multiply them modulo $${P}$.` }
            };
          }
        })
      ]
    }
  ]
};

export default schnorrPractice;

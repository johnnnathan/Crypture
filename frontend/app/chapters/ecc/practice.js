import { createDynamicExercise } from '../../exercise-kit.js';

// Toy curve y² = x³ + 5x + 4 over F_13. Its group has 17 elements, a prime,
// so every point except the point at infinity generates the whole group.
const P = 13;
const A = 5;
const B = 4;
const ORDER = 17;

const mod = (x, m) => ((x % m) + m) % m;
const randInt = (min, max) => min + Math.floor(Math.random() * (max - min + 1));
const pick = (list) => list[randInt(0, list.length - 1)];
const show = (point) => `(${point.x}, ${point.y})`;

/** Inverse modulo a small prime. */
function inverse(a, m) {
  for (let x = 1; x < m; x++) if (mod(a * x, m) === 1) return x;
  throw new Error(`${a} has no inverse modulo ${m}`);
}

const slope = (p, q) => (p.x === q.x
  ? mod((3 * p.x * p.x + A) * inverse(2 * p.y, P), P)
  : mod((q.y - p.y) * inverse(q.x - p.x, P), P));

/** Point addition; null is the point at infinity. */
function add(p, q) {
  if (!p) return q;
  if (!q) return p;
  if (p.x === q.x && mod(p.y + q.y, P) === 0) return null;
  const s = slope(p, q);
  const x = mod(s * s - p.x - q.x, P);
  return { x, y: mod(s * (p.x - x) - p.y, P) };
}

function multiply(k, point) {
  let result = null;
  for (let i = 0; i < k; i++) result = add(result, point);
  return result;
}

const POINTS = [];
for (let x = 0; x < P; x++) {
  for (let y = 0; y < P; y++) {
    if (mod(y * y - (x ** 3 + A * x + B), P) === 0) POINTS.push({ x, y });
  }
}

const rows = (...items) => `<div class="ex-data-block">${items.map(([label, value]) =>
  `<div class="ex-data-row"><span>${label}</span><span class="accent">${value}</span></div>`).join('')}</div>`;

export const eccPractice = {
  id: 'ecc-practice',
  num: '03.2',
  tag: 'Elliptic Curves',
  tagClass: 'ecc',
  category: 'Practice',
  title: 'ECC — Point Math Drills',
  desc: 'Practice point doubling, point decompression, ECDH key exchange, and Pollard’s Rho discrete logarithm recovery over small finite fields.',
  concepts: ['Point Doubling', 'Point Decompression', 'ECDH Key Agreement', 'Pollard’s Rho'],
  topbarTitle: 'Exercise 03.2 — ECC Practice',

  blocks: [
    {
      kind: 'text',
      heading: 'h2',
      title: 'Finite Field Arithmetic Drills',
      html: `
        <p class="ex-p">
          Practice evaluating point operations, point decompression, ECDH secrets, and collision-based discrete logarithm attacks using curve $y^2 = x^3 + ${A}x + ${B} \\pmod{${P}}$. Its group has prime order $n = ${ORDER}$.
        </p>`
    },
    {
      kind: 'exerciseGroup',
      title: 'Drills',
      items: [
        createDynamicExercise({
          title: 'Point Doubling',
          hint: 'Calculate $\\lambda = (3x_1^2 + 5) \\cdot (2y_1)^{-1} \\bmod 13$. Then $x_3 = \\lambda^2 - 2x_1 \\bmod 13$.',
          inputLabel: 'x-coordinate of [2]G =',
          generateData: () => {
            const G = pick(POINTS);
            const double = add(G, G);
            const lambda = slope(G, G);
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Compute the <strong>x-coordinate</strong> of $[2]G$.</p>
                  ${rows(['Point $G$', show(G)])}
                </div>`,
              check: (val) => val === double.x
                ? { correct: true, message: `Correct! $\\lambda = ${lambda}$ and $[2]G = ${show(double)}$.` }
                : { correct: false, message: `Incorrect. Start with the slope: $\\lambda = ${mod(3 * G.x * G.x + A, P)} \\cdot ${mod(2 * G.y, P)}^{-1} \\bmod ${P}$.` }
            };
          }
        }),

        createDynamicExercise({
          title: 'Point Decompression',
          hint: 'Evaluate $x^3 + 5x + 4 \\bmod 13$, test candidates for $y$, and pick the one with the right parity.',
          inputLabel: 'y =',
          generateData: () => {
            const { x, y } = pick(POINTS);
            const square = mod(y * y, P);
            const parity = y % 2;
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Bob sent his public key in compressed form: the x-coordinate and the parity of $y$. Recover $y$.</p>
                  ${rows(['Compressed $x$', x], ['Parity ($y \\bmod 2$)', `${parity} (${parity ? 'odd' : 'even'})`])}
                </div>`,
              check: (val) => val === y
                ? { correct: true, message: `Correct! $y^2 \\equiv ${square} \\pmod{${P}}$ has solutions ${Math.min(y, P - y)} and ${Math.max(y, P - y)}, and the ${parity ? 'odd' : 'even'} one is ${y}.` }
                : { correct: false, message: `Incorrect. Find $y$ between 0 and ${P - 1} such that $y^2 \\equiv ${square} \\pmod{${P}}$ and $y$ is ${parity ? 'odd' : 'even'}.` }
            };
          }
        }),

        createDynamicExercise({
          title: 'ECDH Shared Secret',
          hint: 'The shared point is $[a]B$. Build it with doublings and additions, then take the x-coordinate.',
          inputLabel: 'Shared secret x =',
          generateData: () => {
            const a = randInt(3, 5);
            const bob = pick(POINTS);
            const shared = multiply(a, bob);
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Alice receives Bob's public key $B$. Compute the x-coordinate of their shared secret $[a]B$.</p>
                  ${rows(["Alice's private key $a$", a], ["Bob's public key $B$", show(bob)])}
                </div>`,
              check: (val) => val === shared.x
                ? { correct: true, message: `Correct! $[${a}]B = ${show(shared)}$.` }
                : { correct: false, message: `Incorrect. $[2]B = ${show(add(bob, bob))}$. Continue from there to $[${a}]B$.` }
            };
          }
        }),

        createDynamicExercise({
          title: 'Pollard’s Rho: Using a Collision',
          hint: 'If $[a_1]G + [b_1]Q = [a_2]G + [b_2]Q$ and $Q = [d]G$, then $a_1 + b_1 d \\equiv a_2 + b_2 d \\pmod n$. Solve for $d$.',
          inputLabel: 'd =',
          generateData: () => {
            const d = randInt(2, ORDER - 1);
            const a1 = randInt(0, ORDER - 1);
            const b1 = randInt(0, ORDER - 1);
            const b2 = mod(b1 + randInt(1, ORDER - 1), ORDER);
            const a2 = mod(a1 + (b1 - b2) * d, ORDER);
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Pollard's Rho walks through points of the form $[a]G + [b]Q$ until it reaches the same point twice. It found the collision below for a public key $Q = [d]G$. Recover the private key $d$ in a group of order $n = ${ORDER}$.</p>
                  ${rows(['First visit $(a_1, b_1)$', `(${a1}, ${b1})`], ['Second visit $(a_2, b_2)$', `(${a2}, ${b2})`])}
                </div>`,
              check: (val) => val === d
                ? { correct: true, message: `Correct! $d \\equiv (${a1} - ${a2}) \\cdot (${b2} - ${b1})^{-1} \\equiv ${d} \\pmod{${ORDER}}$.` }
                : { correct: false, message: `Incorrect. Solve $d \\equiv (a_1 - a_2) \\cdot (b_2 - b_1)^{-1} \\pmod{${ORDER}}$ and give a result between 0 and ${ORDER - 1}.` }
            };
          }
        })
      ]
    }
  ]
};

export default eccPractice;

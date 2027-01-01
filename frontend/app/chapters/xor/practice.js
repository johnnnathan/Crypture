import { bin, createDynamicExercise, getRandomByte } from '../../exercise-kit.js';


export const xorPractice = {
  id: 'xor-practice',
  num: '01.2',
  tag: 'XOR Gate',
  tagClass: 'xor',
  category: 'Practice',
  title: 'XOR — Calculation Drills',
  desc: 'Master manual bitwise calculations with randomized 8-bit byte exercises.',
  concepts: ['Randomized Drills', 'Arithmetic Speed', 'Muscle Memory'],
  topbarTitle: 'Exercise 01.2 — XOR Practice',

  blocks: [
    {
      kind: 'text',
      heading: 'h2',
      title: 'Randomized Calculation Drills',
      html: `
        <p class="ex-p">Practice calculating XOR outcomes by hand until the bitwise operations become automatic.</p>`
    },
    {
      kind: 'exerciseGroup',
      title: 'Drills',
      items: [
        createDynamicExercise({
          input: { type: 'binary', maxlength: 8 },
          title: 'Random Byte XOR Drill',
          hint: 'Work bit-by-bit from left to right. Outputs are 1 where bits differ.',
          inputLabel: 'A ⊕ B =',
          generateData: () => {
            const A = getRandomByte();
            const B = getRandomByte();
            const ANS = A ^ B;
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Compute the XOR of the following randomized bytes:<br>
                    <strong>A = ${bin(A)}</strong> &nbsp; <strong>B = ${bin(B)}</strong>
                  </p>
                </div>`,
              check: (val) => val === ANS
                ? { correct: true, message: `Correct! ` }
                : { correct: false, message: `Incorrect.` }
            };
          }
        }),

        createDynamicExercise({
          input: { type: 'binary', maxlength: 8 },
          title: 'Random Key Recovery Drill',
          hint: 'Remember the self-inverse property: K = P ⊕ C.',
          inputLabel: 'K =',
          generateData: () => {
            const P = getRandomByte();
            const C = getRandomByte();
            const K = P ^ C;
            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Recover the unknown 8-bit key <code>K</code> from this intercepted pair:</p>
                  <div class="ex-data-block">
                    <div class="ex-data-row"><span>Plaintext P</span><span class="accent">${bin(P)}</span></div>
                    <div class="ex-data-row"><span>Ciphertext C</span><span class="accent">${bin(C)}</span></div>
                  </div>
                </div>`,
              check: (val) => val === K
                ? { correct: true, message: `Key Recovered! K = P ⊕ C = ${bin(P)} ⊕ ${bin(C)} = ${bin(K)}.` }
                : { correct: false, message: `Incorrect key.` }
            };
          }
        }),

        createDynamicExercise({
          input: { type: 'binary', maxlength: 8 },
          title: 'Key-Reuse Cancellation Drill',
          hint: 'Step 1: Compute C₁ ⊕ C₂ = P₁ ⊕ P₂. Step 2: XOR that result with P₁ to reveal P₂.',
          inputLabel: 'P₂ =',
          generateData: () => {
            const K = getRandomByte();
            const P1 = getRandomByte();
            const P2 = getRandomByte();
            const C1 = P1 ^ K;
            const C2 = P2 ^ K;
            const XORR = C1 ^ C2;

            return {
              bodyHtml: `
                <div class="ex-ex-body-content">
                  <p class="ex-p">Two messages were encrypted using the same key <code>K</code>. Find <code>P₂</code> using <code>P₁</code> and the ciphertexts:</p>
                  <div class="ex-data-block">
                    <div class="ex-data-row"><span>Ciphertext C₁</span><span class="accent">${bin(C1)}</span></div>
                    <div class="ex-data-row"><span>Ciphertext C₂</span><span class="accent">${bin(C2)}</span></div>
                    <div class="ex-data-row"><span>Known Plaintext P₁</span><span class="mono">${bin(P1)}</span></div>
                  </div>
                </div>`,
              check: (val) => val === P2
                ? { correct: true, message: `Success! P₂ = ${bin(P2)}.\nC₁ ⊕ C₂ = ${bin(XORR)} (P₁ ⊕ P₂).\n${bin(P1)} ⊕ ${bin(XORR)} = ${bin(P2)}.` }
                : { correct: false, message: `Incorrect.` }
            };
          }
        })
      ]
    }
  ]
};

export default xorPractice;


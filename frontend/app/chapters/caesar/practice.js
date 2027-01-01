import { createDynamicExercise } from '../../exercise-kit.js';

const WORDS = ['ATTACK', 'CIPHER', 'SECRET', 'HIDDEN', 'PUZZLE', 'ORACLE', 'VECTOR', 'ZEPHYR'];
const pick = (list) => list[Math.floor(Math.random() * list.length)];
const randomShift = () => 1 + Math.floor(Math.random() * 25);

function shiftWord(word, amount) {
  return [...word].map((letter) =>
    String.fromCharCode((letter.charCodeAt(0) - 65 + amount + 26) % 26 + 65)).join('');
}

const rows = (...items) => `<div class="ex-data-block">${items.map(([label, value]) =>
  `<div class="ex-data-row"><span>${label}</span><span class="accent">${value}</span></div>`).join('')}</div>`;

const wordInput = { type: 'text', maxlength: 12, placeholder: 'Letters only' };
const parseWord = (raw) => {
  const word = raw.trim().toUpperCase();
  return /^[A-Z]+$/.test(word) ? word : null;
};

export const caesarPractice = {
  id: 'caesar-practice',
  num: '02.2',
  tag: 'Caesar',
  tagClass: 'caesar',
  title: 'Shift Ciphers — Caesar Drills',
  desc: 'Encrypt, decrypt and break Caesar ciphertexts with randomized words and keys.',
  concepts: ['Modular arithmetic', 'Decryption', 'Known plaintext'],
  topbarTitle: 'Exercise 02 — Shift Ciphers',

  blocks: [
    {
      kind: 'text',
      heading: 'h2',
      title: 'Randomized Drills',
      html: `<p class="ex-p">Number the letters from $A = 0$ to $Z = 25$. Work through each drill by hand, and randomize the values until the wrap-around from Z to A feels natural.</p>`,
    },
    {
      kind: 'formula',
      lines: ['Encrypt: $c = (p + K) \\bmod 26$', 'Decrypt: $p = (c - K) \\bmod 26$'],
      note: 'If a subtraction gives a negative number, add 26.',
    },
    {
      kind: 'exerciseGroup',
      title: 'Drills',
      items: [
        createDynamicExercise({
          title: 'Encrypt a Word',
          hint: 'Shift each letter forward by K. After Z, continue at A.',
          input: wordInput,
          parse: parseWord,
          inputLabel: 'C =',
          generateData: () => {
            const plain = pick(WORDS);
            const key = randomShift();
            const cipher = shiftWord(plain, key);
            return {
              bodyHtml: `<div class="ex-ex-body-content"><p class="ex-p">Encrypt the plaintext.</p>${rows(['Plaintext P', plain], ['Shift K', key])}</div>`,
              check: (val) => val === cipher
                ? { correct: true, message: `Correct! Shifting ${plain} forward by ${key} gives ${cipher}.` }
                : { correct: false, message: `Incorrect. The first letter ${plain[0]} is number ${plain.charCodeAt(0) - 65}, so it becomes number $(${plain.charCodeAt(0) - 65} + ${key}) \\bmod 26 = ${cipher.charCodeAt(0) - 65}$.` },
            };
          },
        }),
        createDynamicExercise({
          title: 'Decrypt a Word',
          hint: 'Shift each letter backward by K. Before A, continue at Z.',
          input: wordInput,
          parse: parseWord,
          inputLabel: 'P =',
          generateData: () => {
            const plain = pick(WORDS);
            const key = randomShift();
            const cipher = shiftWord(plain, key);
            return {
              bodyHtml: `<div class="ex-ex-body-content"><p class="ex-p">Decrypt the ciphertext.</p>${rows(['Ciphertext C', cipher], ['Shift K', key])}</div>`,
              check: (val) => val === plain
                ? { correct: true, message: `Correct! Shifting ${cipher} back by ${key} gives ${plain}.` }
                : { correct: false, message: `Incorrect. The first letter ${cipher[0]} is number ${cipher.charCodeAt(0) - 65}; subtract ${key} and add 26 if the result is negative.` },
            };
          },
        }),
        createDynamicExercise({
          title: 'Recover the Key',
          hint: 'One known letter is enough: $K = (c - p) \\bmod 26$.',
          input: { type: 'number', placeholder: '0–25', maxlength: 2, width: '70px' },
          inputLabel: 'K =',
          generateData: () => {
            const plain = pick(WORDS);
            const key = randomShift();
            const cipher = shiftWord(plain, key);
            return {
              bodyHtml: `<div class="ex-ex-body-content"><p class="ex-p">You know both the plaintext and the ciphertext. Find the shift.</p>${rows(['Plaintext P', plain], ['Ciphertext C', cipher])}</div>`,
              check: (val) => val === key
                ? { correct: true, message: `Correct! ${plain[0]} became ${cipher[0]}, a shift of ${key}.` }
                : { correct: false, message: `Incorrect. Count how many steps forward it takes to get from ${plain[0]} to ${cipher[0]}, continuing at A after Z.` },
            };
          },
        }),
      ],
    },
  ],
};

export default caesarPractice;

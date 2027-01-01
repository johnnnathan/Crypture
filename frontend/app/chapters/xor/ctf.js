import { hex, bin } from '../../exercise-kit.js';

export const xorCtf = {
  id: 'xor-ctf',
  num: '01.3',
  tag: 'CTF Challenge',
  tagClass: 'xor',
  title: 'Challenge — Multivariate Masked XOR System',
  desc: 'Intercepted hardware traffic uses population count (popcount) conditional filtering alongside an 8x8 linear bit transformation over GF(2).',
  concepts: ['Popcount / Hamming Weight', 'Multivariate Bit Systems', 'GF(2) Matrix Equations'],
  topbarTitle: 'Exercise 01 — XOR CTF',

  blocks: [
    {
      kind: 'text',
      heading: 'h2',
      title: 'Intercepted Binary Stream',
      html: `
        <p class="ex-p">An intelligence probe intercepted a stream of 2-byte telemetry packets formatted as <code>[Mask, Data]</code> from a satellite hardware bus.</p>
        <p class="ex-p">The system filters noisy signal packets before decrypting the payload, which was encrypted with an 8-bit linear cipher over GF(2). Reverse-engineering the firmware revealed the two-stage execution sequence:</p>
      `,
    },
    {
      kind: 'formula',
      lines: [
        'Stage 1 (Popcount Filter):   Keep Data if popcount(Mask) % 2 == 1',
        'Stage 2 (Linear Layer):      c = A · p over GF(2)',
      ],
      note: 'Popcount (population count / Hamming weight) counts the total number of set 1-bits in the Mask byte. Over GF(2), addition is XOR and multiplication is AND.',
    },
    {
      kind: 'formula',
      title: 'The Matrix A, Written as Equations',
      lines: [
        'c<sub>7</sub> = p<sub>6</sub> ⊕ p<sub>1</sub> ⊕ p<sub>0</sub>',
        'c<sub>6</sub> = p<sub>5</sub> ⊕ p<sub>3</sub> ⊕ p<sub>2</sub>',
        'c<sub>5</sub> = p<sub>3</sub> ⊕ p<sub>2</sub> ⊕ p<sub>0</sub>',
        'c<sub>4</sub> = p<sub>5</sub> ⊕ p<sub>2</sub> ⊕ p<sub>0</sub>',
        'c<sub>3</sub> = p<sub>4</sub> ⊕ p<sub>2</sub>',
        'c<sub>2</sub> = p<sub>7</sub> ⊕ p<sub>5</sub> ⊕ p<sub>2</sub>',
        'c<sub>1</sub> = p<sub>7</sub> ⊕ p<sub>5</sub> ⊕ p<sub>1</sub>',
        'c<sub>0</sub> = p<sub>7</sub> ⊕ p<sub>4</sub>',
      ],
      note: 'p is a plaintext byte and c the matching ciphertext byte. Bit 7 is the leftmost bit and bit 0 the rightmost.',
    },
    {
      kind: 'text',
      html: `
        <p class="ex-p"><strong>Detailed Decryption Logic:</strong></p>
        <ul class="ex-list">
          <li><strong>Stage 1 — Signal Masking:</strong> Compute the <code>popcount</code> of the Mask byte <code>M<sub>i</sub></code>. If the bit count is <strong>even</strong> (<code>popcount(M<sub>i</sub>) % 2 == 0</code>), the packet is noise — discard the Data byte <code>D<sub>i</sub></code>. If the bit count is <strong>odd</strong>, keep <code>D<sub>i</sub></code> as ciphertext vector <code>c</code>.</li>
          <li><strong>Stage 2 — Linear System:</strong> Each kept byte gives eight equations in the eight unknown bits <code>p<sub>7</sub> … p<sub>0</sub></code>. The equations are the same for every byte, so solve the system once for <code>p</code> (invert <code>A</code>) and apply the result to each kept byte. XORing two equations removes the unknowns they share.</li>
          <li><strong>Result:</strong> The recovered bytes are ASCII. Together they are the text between the braces of <code>FLAG{...}</code>.</li>
        </ul>
      `,
    },
    {
      kind: 'exerciseGroup',
      title: 'Flag Submission',
      items: [
        {
          title: 'Break the Linear System',
          bodyHtml: `
            <p class="ex-p">Calculate the <code>popcount</code> for each mask byte to filter out noise, solve the multivariate bit system over GF(2) for retained bytes, and recover the plaintext flag.</p>
            <div class="ex-code-banner">
              Intercepted Pairs: [10100001, 0x89], [00001111, 0xFF], [11000001, 0x5F], [00100011, 0x89], [10001011, 0x3A], [11000011, 0x82], [11100001, 0x00], [11110000, 0xAA], [00000111, 0xB2], [11001100, 0x11], [00011111, 0x1E], [01100001, 0xF5], [11111111, 0x12]
            </div>
          `,
          input: { type: 'text', placeholder: 'FLAG{...}' },
          parse: (raw) => raw.trim(),
          check: (val) => val === 'FLAG{P0PCNT}'
            ? { 
                correct: true, 
                message: '🎉 Access Granted! You filtered the packets by popcount parity and solved the linear system over GF(2).' 
              }
            : { 
                correct: false, 
                message: 'Incorrect flag. Double check the popcount parity of each mask, then test your solution for p by putting it back into the equations.' 
              },
        },
      ],
    },
  ],
};

export default xorCtf;

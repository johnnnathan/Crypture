import {
  get_padding_oracle_target,
  query_padding_oracle,
  check_padding_oracle_flag,
} from '../challenges_pkg/challenge_engine.js';
import { showFeedback } from '../../exercise-kit.js';

const SEED = 1337n;
const MAX_IVS = 256;

export const aesPaddingOracleCtf = {
  id: 'aes-padding-oracle',
  num: '04.4',
  tag: 'Side-Channel',
  tagClass: 'hash',
  title: 'AES-CBC Padding Oracle Attack',
  desc: 'Exploit PKCS#7 padding error side-channels to decrypt AES-CBC ciphertexts byte-by-byte.',
  concepts: ['AES-CBC', 'PKCS#7 Padding', 'Side-Channel Leak'],
  topbarTitle: 'Exercise 05.1 — Padding Oracle',

  blocks: [
    {
      kind: 'text',
      heading: 'h2',
      title: 'The Padding Oracle Leak',
      html: `
        <p class="ex-p">
          When an application decrypts an AES-CBC ciphertext, it validates and strips the 
          <strong>PKCS#7 padding</strong> at the end. If the server reveals whether the padding 
          was valid (even through error codes), an attacker can abuse this side-channel to decrypt 
          the entire message byte-by-byte—without ever knowing the secret key!
        </p>
        <p class="ex-p">
          The first plaintext block is $P_1 = D_K(C_1) \\oplus IV$. Send one ciphertext block on its own and you
          control the IV, so you can try all 256 values for its last byte. The value that gives valid padding tells
          you the last byte of $D_K(C_1)$. For a later block, use the ciphertext block before it as the real IV.
        </p>
      `
    },
    {
      kind: 'custom',
      title: 'Padding Oracle Interface',
      desc: `Query the side-channel and recover the flag. You can test up to ${MAX_IVS} IVs at once, so a short script on your own computer can prepare each list.`,
      html: `
        <div class="ex-exercise" id="oracle-card">
          <div class="ex-ex-body">
            <div class="ex-data-block" style="margin-bottom: 16px;">
              <div class="ex-data-row">
                <span>Target IV (Hex):</span>
                <span class="accent" id="target-iv" style="font-family: monospace; word-break: break-all;">—</span>
              </div>
              <div class="ex-data-row">
                <span>Target Ciphertext (Hex):</span>
                <span class="accent" id="target-ct" style="font-family: monospace; word-break: break-all;">—</span>
              </div>
            </div>

            <h3 class="ex-h3" style="margin-top: 20px; margin-bottom: 8px;">1. Query Padding Oracle</h3>
            <div style="display: flex; flex-direction: column; gap: 10px; margin-bottom: 16px;">
              <label class="ex-input-label" for="input-oracle-iv">IVs, one per line (32 hex digits each):</label>
              <textarea id="input-oracle-iv" class="ex-text-input" rows="4" style="width: 100%; font-family: monospace;"></textarea>
              <label class="ex-input-label" for="input-oracle-ct">Ciphertext (whole 16-byte blocks in hex):</label>
              <input id="input-oracle-ct" class="ex-text-input" type="text" style="width: 100%;" />
              <div>
                <button id="btn-query-oracle" class="ex-btn-secondary btn-reroll">⚡ Query Oracle</button>
              </div>
              <div id="oracle-feedback" class="ex-feedback" style="display: none; white-space: pre-wrap; overflow-wrap: anywhere;"></div>
            </div>

            <hr style="border: 0; border-top: 1px solid rgba(255, 255, 255, 0.1); margin: 20px 0;" />

            <h3 class="ex-h3" style="margin-bottom: 8px;">2. Submit Recovered Flag</h3>
            <div class="ex-input-row">
              <span class="ex-input-label">Flag =</span>
              <input id="input-flag" class="ex-text-input" type="text" placeholder="FLAG{...}" style="width: 280px;" />
              <button id="btn-submit-flag" class="ex-btn btn-check">Submit Answer</button>
            </div>
            <div id="submit-feedback" class="ex-feedback" style="display: none; margin-top: 12px;"></div>
          </div>
        </div>
      `,

      init(page) {
        const ivInput = page.querySelector('#input-oracle-iv');
        const ctInput = page.querySelector('#input-oracle-ct');
        const oracleFb = page.querySelector('#oracle-feedback');

        const target = get_padding_oracle_target(SEED);
        page.querySelector('#target-iv').textContent = target.iv_hex;
        page.querySelector('#target-ct').textContent = target.ciphertext;
        ivInput.value = target.iv_hex;
        ctInput.value = target.ciphertext;

        page.querySelector('#btn-query-oracle').addEventListener('click', () => {
          const ivs = ivInput.value.split(/\s+/).filter(Boolean);
          const ct = ctInput.value.trim();

          if (!ivs.length || ivs.length > MAX_IVS || ivs.some(iv => !/^[0-9a-f]{32}$/i.test(iv))) {
            showFeedback(oracleFb, false, `Enter 1 to ${MAX_IVS} IVs of exactly 32 hex digits, one per line.`);
            return;
          }
          if (!/^([0-9a-f]{32})+$/i.test(ct)) {
            showFeedback(oracleFb, false, 'The ciphertext must be whole blocks of 32 hex digits.');
            return;
          }

          const valid = ivs.filter(iv => query_padding_oracle(SEED, ct, iv) === 'VALID');
          if (ivs.length === 1) {
            showFeedback(oracleFb, valid.length === 1, valid.length
              ? 'VALID PADDING (HTTP 200 OK)'
              : 'INVALID PADDING (HTTP 500 Internal Error)');
          } else {
            showFeedback(oracleFb, valid.length > 0,
              `${valid.length} of ${ivs.length} IVs gave VALID PADDING${valid.length ? `:\n${valid.join('\n')}` : '.'}`);
          }
        });

        page.querySelector('#btn-submit-flag').addEventListener('click', () => {
          const result = check_padding_oracle_flag(SEED, page.querySelector('#input-flag').value);
          showFeedback(page.querySelector('#submit-feedback'), result.correct, result.message);
        });
      }
    }
  ]
};

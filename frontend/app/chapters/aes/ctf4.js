import {
  compute_maccelijk_mac,
  verify_maccelijk_forgery,
} from '../challenges_pkg/challenge_engine.js';
import { showFeedback, clearFeedback } from '../../exercise-kit.js';

export const aesMaccelijkLab = {
  id: 'aes-maccelijk',
  num: '04.4',
  tag: 'CTF Challenge',
  tagClass: 'aes',
  title: 'Challenge — Forging a MACcelijk Tag',
  desc: 'CBC-MAC must "do something different at the end". MACcelijk does, and is still broken: forge a tag with a single oracle query.',
  concepts: ['CBC-MAC', 'Length Extension', 'Existential Forgery', '10* Padding'],
  topbarTitle: 'Exercise 04.4 — MACcelijk',

  blocks: [
    {
      kind: 'text',
      heading: 'h2',
      title: 'Something Different at the End',
      html: `
        <p class="ex-p">A <strong>message authentication code</strong> (MAC) turns a message $M$ and a secret key $K$ into a short tag $T$. Someone without the key should not be able to produce a valid tag for any new message, even after seeing tags for messages of their choice.</p>
        <p class="ex-p"><strong>CBC-MAC</strong> runs the message through a block cipher in CBC fashion and uses the last state as the tag. That is insecure when messages can have different lengths: the tag is also the state from which a longer message continues, so an attacker can extend a message without the key. A safe variant must at least do something different at the end.</p>
        <p class="ex-p"><strong>MACcelijk</strong> follows that advice in its own way. It treats the last block with the <em>inverse</em> block cipher $B_K^{-1}$ instead of $B_K$.</p>`,
    },
    {
      kind: 'formula',
      title: 'MACcelijk',
      lines: [
        '$S_0 = 0^n$',
        '$S_i = B_K(M_i \\oplus S_{i-1}) \\quad \\text{for } i = 1, \\dots, \\ell - 1$',
        '$T = B_K^{-1}(M_\\ell \\oplus S_{\\ell-1})$',
      ],
      note: 'The message is a positive number of $n$-bit blocks $M_1, \\dots, M_\\ell$, without padding. Here $B$ is AES-128, so $n = 128$ and each block is 16 bytes, or 32 hex digits. This scheme is for education only.',
    },
    {
      kind: 'custom',
      title: 'Make a Forgery',
      desc: 'Produce a message and a valid tag for it. You may ask the MAC oracle about at most one message and get one verification attempt. The forged message must differ from the one you asked about.',
      html: `
        <div class="ex-data-block">
          <label class="ex-input-label" for="mac-query-input" style="display:block; margin-bottom:4px;">1. Generation query — message in hex:</label>
          <textarea id="mac-query-input" class="ex-text-input" rows="3" maxlength="2048" style="width:100%; font-family:monospace;" placeholder="32 hex digits per block, spaces and line breaks are ignored"></textarea>
          <div style="margin:8px 0; text-align:right;">
            <button id="mac-query-btn" type="button" class="ex-btn">Ask for the Tag</button>
          </div>
          <label class="ex-input-label" for="mac-tag-output" style="display:block; margin-bottom:4px;">Tag returned by the oracle:</label>
          <input id="mac-tag-output" class="ex-text-input" type="text" style="width:100%; font-family:monospace;" readonly placeholder="—" />
          <div id="mac-query-fb" class="ex-feedback" style="display:none;"></div>
        </div>
        <div class="ex-data-block">
          <label class="ex-input-label" for="vfy-msg-input" style="display:block; margin-bottom:4px;">2. Verification query — forged message in hex:</label>
          <textarea id="vfy-msg-input" class="ex-text-input" rows="3" maxlength="2048" style="width:100%; font-family:monospace;" placeholder="Forged message..."></textarea>
          <label class="ex-input-label" for="vfy-tag-input" style="display:block; margin:8px 0 4px;">Its tag in hex:</label>
          <input id="vfy-tag-input" class="ex-text-input" type="text" maxlength="64" style="width:100%; font-family:monospace;" placeholder="32 hex digits" />
          <div style="margin:8px 0; text-align:right;">
            <button id="mac-reset-btn" type="button" class="ex-btn-secondary">New Attempt (new key)</button>
            <button id="vfy-check-btn" type="button" class="ex-btn btn-check">Verify Forgery</button>
          </div>
          <div id="vfy-result-fb" class="ex-feedback" style="display:none;"></div>
        </div>
        <details class="ex-p">
          <summary>Hint 1</summary>
          What does the last step compute when the last block is all zeros?
        </details>
        <details class="ex-p">
          <summary>Hint 2</summary>
          Suppose the last <em>two</em> blocks are zero. Which $B_K$ does the final $B_K^{-1}$ undo, and which state is left as the tag? Compare that with plain CBC-MAC, and recall how a CBC-MAC tag can be extended.
        </details>`,
      init(container) {
        const $ = (id) => container.querySelector(id);
        const message = $('#mac-query-input');
        const tag = $('#mac-tag-output');
        const queryBtn = $('#mac-query-btn');
        const queryFb = $('#mac-query-fb');
        const forgedMessage = $('#vfy-msg-input');
        const forgedTag = $('#vfy-tag-input');
        const verifyBtn = $('#vfy-check-btn');
        const verifyFb = $('#vfy-result-fb');

        let seed = 1337n;
        let queried = '';

        queryBtn.addEventListener('click', () => {
          try {
            tag.value = compute_maccelijk_mac(seed, message.value);
            queried = message.value;
            queryBtn.disabled = true;
            message.readOnly = true;
            showFeedback(queryFb, true, 'That was your one generation query. Now make a forgery.');
          } catch (err) {
            showFeedback(queryFb, false, String(err)); // Malformed input does not cost a query.
          }
        });

        verifyBtn.addEventListener('click', () => {
          try {
            const result = verify_maccelijk_forgery(seed, forgedMessage.value, forgedTag.value, queried);
            verifyBtn.disabled = true;
            showFeedback(verifyFb, result.correct, result.correct
              ? result.message
              : `${result.message} Start a new attempt to try again.`);
          } catch (err) {
            showFeedback(verifyFb, false, String(err));
          }
        });

        // A new key keeps answers from an earlier attempt from being reused.
        $('#mac-reset-btn').addEventListener('click', () => {
          seed += 1n;
          queried = '';
          for (const field of [message, tag, forgedMessage, forgedTag]) field.value = '';
          message.readOnly = false;
          queryBtn.disabled = false;
          verifyBtn.disabled = false;
          clearFeedback(queryFb);
          clearFeedback(verifyFb);
        });
      },
    },
    {
      kind: 'text',
      heading: 'h2',
      title: 'Adding 10* Padding',
      html: `
        <p class="ex-p">Now suppose messages can have any length, and MACcelijk first pads them: append a single $1$ bit, then as few $0$ bits as needed to reach a multiple of $n$ bits. The padding is always added, also when the message already fills its last block.</p>`,
    },
    {
      kind: 'exerciseGroup',
      title: 'The Padded Variant',
      items: [
        {
          title: 'How Many Zeros?',
          bodyHtml: '<p class="ex-p">What are the minimum and maximum number of $0$ bits this padding appends?</p>',
          input: {
            type: 'mc',
            options: [
              { value: 'one-n', label: 'Minimum $1$, maximum $n$' },
              { value: 'zero-n', label: 'Minimum $0$, maximum $n$' },
              { value: 'zero-n1', label: 'Minimum $0$, maximum $n - 1$' },
              { value: 'one-n1', label: 'Minimum $1$, maximum $n - 1$' },
            ],
          },
          check: (val) => val === 'zero-n1'
            ? { correct: true, message: 'Correct! If one bit is missing, the $1$ alone fills the block. If the message already fills its last block, a new block $1 0^{n-1}$ is added.' }
            : { correct: false, message: 'Incorrect. Try the two extremes: a message that is one bit short of a full block, and one that already fills its last block.' },
        },
        {
          title: 'Why the Forgery Stops Working',
          bodyHtml: '<p class="ex-p">Why does the forgery you made above no longer work on the padded variant?</p>',
          input: {
            type: 'mc',
            options: [
              { value: 'length', label: 'The padding includes the message length, so messages of different lengths can never be related.' },
              { value: 'nonzero', label: 'The last block always contains a $1$, so it is never $0^n$ and $B_K^{-1}$ no longer cancels the $B_K$ before it.' },
              { value: 'random', label: 'The padding is random, so asking for the same message twice gives different tags.' },
              { value: 'key', label: 'The padding hides the key from the attacker.' },
            ],
          },
          check: (val) => val === 'nonzero'
            ? { correct: true, message: 'Correct! The attack relies on a last block $0^n$ to make $B_K^{-1}$ and $B_K$ cancel. This informal argument only rules out this attack; it does not prove the padded scheme secure.' }
            : { correct: false, message: 'Incorrect. Which value did the last block need in your forgery, and can a padded last block still have that value?' },
        },
      ],
    },
  ],
};

export default aesMaccelijkLab;

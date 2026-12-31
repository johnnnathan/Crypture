// inspector.js — Right panel: port data display, hex/binary view, set data
import { log } from './logger.js';

const HASH_LABELS = {
  Md5: 'MD5 (historical)', Sha1: 'SHA-1 (historical)', Sha256: 'SHA-256', Sha512: 'SHA-512',
  Sha3_224: 'SHA3-224', Sha3_256: 'SHA3-256', Sha3_384: 'SHA3-384', Sha3_512: 'SHA3-512',
  Shake128: 'SHAKE128', Shake256: 'SHAKE256', HmacSha256: 'HMAC-SHA-256',
  HmacSha256Verify: 'Verify HMAC-SHA-256'
};

export function symmetricMeta(op, parameters) {
  const names = { Aes128: 'AES-128', Aes192: 'AES-192', Aes256: 'AES-256',
    Aes128Gcm: 'AES-128', Aes192Gcm: 'AES-192', Aes256Gcm: 'AES-256',
    Des: 'DES (historical)', DoubleDes: 'Double DES (historical)' };
  const decrypt = parameters.decrypt;
  const inputs = [decrypt ? 'Ciphertext' : 'Plaintext', 'Key'];
  const outputs = [decrypt ? 'Plaintext' : 'Ciphertext'];
  let mode;
  if (op === 'AesGcm') {
    mode = 'GCM';
    inputs.push('Nonce', 'Associated data');
    if (decrypt) inputs.push('Tag'); else outputs.push('Tag');
  } else {
    mode = parameters.mode.toUpperCase();
    if (parameters.mode !== 'Ctr') mode += parameters.padding === 'Pkcs7' ? ' / PKCS#7' : ' / no padding';
    if (parameters.mode !== 'Ecb') inputs.push(parameters.mode === 'Ctr' ? 'Counter' : 'IV');
  }
  return { label: `${names[parameters.algorithm]} ${mode} ${decrypt ? 'decrypt' : 'encrypt'}`,
    colorClass: 'hash', inputs, outputs };
}

function escapeHtml(text) {
  return String(text).replace(/[&<>"']/g, char => ({
    '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'
  })[char]);
}

function encodeSource(bytes, format) {
  switch (format) {
    case 'text': return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    case 'hex': return Array.from(bytes, b => b.toString(16).padStart(2, '0')).join(' ');
    case 'binary': return Array.from(bytes, b => b.toString(2).padStart(8, '0')).join(' ');
    case 'octal': return Array.from(bytes, b => b.toString(8).padStart(3, '0')).join(' ');
    case 'decimal': return Array.from(bytes).join(' ');
    case 'base64': return btoa(Array.from(bytes, b => String.fromCharCode(b)).join(''));
    default: throw new Error('Unsupported data format.');
  }
}

function decodeSource(value, format) {
  if (format === 'text') return new TextEncoder().encode(value);
  const clean = value.trim();
  if (!clean) throw new Error('Enter at least one byte.');
  if (format === 'decimal' || format === 'octal') {
    const valid = format === 'decimal' ? /^\d+(?:[\s,]+\d+)*$/ : /^[0-7]+(?:[\s,]+[0-7]+)*$/;
    if (!valid.test(clean)) throw new Error(`Enter ${format} bytes separated by spaces or commas.`);
    const bytes = clean.split(/[\s,]+/).map(byte => parseInt(byte, format === 'decimal' ? 10 : 8));
    if (bytes.some(byte => byte > 255)) throw new Error(`Each ${format} byte must be between 0 and ${format === 'decimal' ? '255' : '377'}.`);
    return Uint8Array.from(bytes);
  }
  let compact = clean.replace(/\s+/g, '');
  if (format === 'hex') compact = compact.replace(/^0x/i, '');
  if (format === 'hex' || format === 'binary') {
    const size = format === 'hex' ? 2 : 8;
    const valid = format === 'hex' ? /^[0-9a-f]+$/i : /^[01]+$/;
    if (!valid.test(compact) || compact.length % size !== 0) {
      throw new Error(format === 'hex' ? 'Enter complete hexadecimal bytes (two digits each).' : 'Enter complete binary bytes (eight bits each).');
    }
    return Uint8Array.from(compact.match(new RegExp(`.{${size}}`, 'g')),
      byte => parseInt(byte, format === 'hex' ? 16 : 2));
  }
  if (format === 'base64') {
    if (!/^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$/.test(compact)) {
      throw new Error('Enter valid padded Base64.');
    }
    return Uint8Array.from(atob(compact), char => char.charCodeAt(0));
  }
  throw new Error('Unsupported data format.');
}

export class Inspector {
  constructor(circuit, sandbox) {
    this.circuit  = circuit;
    this.sandbox  = sandbox;
    this.el       = document.getElementById('inspector-content');
  }

  clear() {
    this.el.innerHTML = '<div class="inspector-empty">Select a node on the canvas to inspect its port values.</div>';
  }

  inspect(nodeId, nodeRecord) {
    const json   = JSON.parse(this.circuit.to_json());
    const cNode  = json.nodes.find(n => n.id === nodeId);
    if (!cNode) { this.clear(); return; }

    const meta = {
      Input:    { label: 'Data Input',     color: 'var(--accent)',  inputLabels: [],                    outputLabels: ['Data'] },
      Xor:      { label: 'XOR Gate',       color: 'var(--xor)',     inputLabels: ['A','B'],             outputLabels: ['Out'] },
      And:      { label: 'AND Gate',       color: 'var(--xor)',     inputLabels: ['A','B'],             outputLabels: ['Out'] },
      Or:       { label: 'OR Gate',        color: 'var(--xor)',     inputLabels: ['A','B'],             outputLabels: ['Out'] },
      Not:      { label: 'NOT Gate',       color: 'var(--xor)',     inputLabels: ['In'],                outputLabels: ['Out'] },
      Add:      { label: 'Modular addition', color: 'var(--xor)',   inputLabels: ['A','B'],             outputLabels: ['Out'] },
      Concat:   { label: 'Concatenation', color: 'var(--xor)',      inputLabels: ['A','B'],             outputLabels: ['Out'] },
      ShiftLeft: { label: 'Shift left', color: 'var(--xor)',        inputLabels: ['Data','Bits'],         outputLabels: ['Out'] },
      ShiftRight: { label: 'Shift right', color: 'var(--xor)',      inputLabels: ['Data','Bits'],         outputLabels: ['Out'] },
      RotateLeft: { label: 'Rotate left', color: 'var(--xor)',      inputLabels: ['Data','Bits'],         outputLabels: ['Out'] },
      RotateRight: { label: 'Rotate right', color: 'var(--xor)',    inputLabels: ['Data','Bits'],         outputLabels: ['Out'] },
      SBox:     { label: 'S-Box',          color: 'var(--sbox)',    inputLabels: ['In'],                outputLabels: ['Out'] },
      Caesar:   { label: 'Caesar Shift',   color: 'var(--caesar)',  inputLabels: ['Data','Key'],        outputLabels: ['Out'] },
      Vigenere: { label: 'Vigenere Cipher',color: 'var(--vig)',     inputLabels: ['Data','Key','Len'],  outputLabels: ['Out'] },
      CaesarText: { label: 'Caesar cipher (educational)', color: 'var(--caesar)', inputLabels: ['Text'], outputLabels: ['Text'] },
      VigenereText: { label: 'Vigenere cipher (educational)', color: 'var(--vig)', inputLabels: ['Text'], outputLabels: ['Text'] },
      X25519Public: { label: 'X25519 public key', color: 'var(--ecc)', inputLabels: ['Private key'], outputLabels: ['Public key'] },
      X25519Shared: { label: 'X25519 agreement', color: 'var(--ecc)', inputLabels: ['Private key', 'Peer public key'], outputLabels: ['Shared secret'] },
      SchnorrPublic: { label: 'Schnorr public key', color: 'var(--ecc)', inputLabels: ['Private key'], outputLabels: ['Public key'] },
      SchnorrSign: { label: 'Schnorr sign (BIP-340)', color: 'var(--ecc)', inputLabels: ['Message', 'Private key'], outputLabels: ['Signature'] },
      SchnorrVerify: { label: 'Schnorr verify (BIP-340)', color: 'var(--ecc)', inputLabels: ['Message', 'Public key', 'Signature'], outputLabels: ['Valid (01 = yes)'] },
    };
    Object.entries(HASH_LABELS).forEach(([op, label]) => {
      meta[op] = {
        label, color: 'var(--ecc)',
        inputLabels: op === 'HmacSha256Verify' ? ['Message', 'Key', 'Tag']
          : op === 'HmacSha256' ? ['Message', 'Key'] : ['Message'],
        outputLabels: [op === 'HmacSha256Verify' ? 'Valid (01 = yes)' : op === 'HmacSha256' ? 'Tag' : 'Digest']
      };
    });

    const opKey = typeof cNode.op_type === 'string' ? cNode.op_type : Object.keys(cNode.op_type)[0];
    if (opKey === 'RsaOaep') {
      const decrypt = cNode.op_type.RsaOaep.decrypt;
      meta[opKey] = { label: `RSA-OAEP ${decrypt ? 'decrypt' : 'encrypt'} (SHA-256)`, color: 'var(--ecc)',
        inputLabels: [decrypt ? 'Ciphertext' : 'Plaintext', decrypt ? 'Private key' : 'Public key'],
        outputLabels: [decrypt ? 'Plaintext' : 'Ciphertext'] };
    }
    if (opKey === 'Dsa') {
      const verify = cNode.op_type.Dsa.verify;
      meta[opKey] = { label: `DSA ${verify ? 'verify' : 'sign'} (educational)`, color: 'var(--ecc)',
        inputLabels: verify ? ['Message', 'Public key', 'Signature'] : ['Message', 'Private key'],
        outputLabels: [verify ? 'Valid (01 = yes)' : 'Signature'] };
    }
    if (opKey === 'BlockCipher' || opKey === 'AesGcm') {
      const details = symmetricMeta(opKey, cNode.op_type[opKey]);
      meta[opKey] = { label: details.label, color: 'var(--ecc)', inputLabels: details.inputs, outputLabels: details.outputs };
    }
    const m     = meta[opKey] || { label: opKey, color: 'var(--text-dim)', inputLabels: [], outputLabels: [] };

    let html = `
      <div class="inspector-node-title">${cNode.name}</div>
      <div class="inspector-node-type" style="color:${m.color}">${m.label}</div>
    `;

    if (opKey === 'Input') {
      html += `<div class="data-source-editor">
        <label for="data-source-format">Input format</label>
        <select id="data-source-format">
          <option value="hex">Hexadecimal bytes</option>
          <option value="binary">Binary bytes</option>
          <option value="octal">Octal bytes</option>
          <option value="decimal">Decimal bytes</option>
          <option value="text">Text (UTF-8)</option>
          <option value="base64">Base64</option>
        </select>
        <label for="data-source-value">Value</label>
        <textarea id="data-source-value" rows="3" spellcheck="false"></textarea>
        <button type="button" class="tb-btn" id="data-source-apply">Set data</button>
        <div class="inspector-error" id="data-source-error" aria-live="polite"></div>
      </div>`;
    }

    // Input ports
    if (cNode.inputs.length) {
      html += `<div class="inspector-port-group">
        <div class="inspector-port-group-label">Inputs</div>`;
      cNode.inputs.forEach((pId, i) => {
        const label = m.inputLabels[i] || `in${i}`;
        try {
          html += this._portHtml(pId, label, this.circuit.pull_data(pId), true);
        } catch (error) {
          html += `<div class="inspector-error" role="alert">${escapeHtml(label)}: ${escapeHtml(error.message || error)}</div>`;
        }
      });
      html += `</div>`;
    }

    // Output ports
    if (cNode.outputs.length) {
      html += `<div class="inspector-port-group">
        <div class="inspector-port-group-label">Outputs</div>`;
      cNode.outputs.forEach((pId, i) => {
        const label = m.outputLabels[i] || `out${i}`;
        try {
          html += this._portHtml(pId, label, this.circuit.pull_data(pId), false);
        } catch (error) {
          html += `<div class="inspector-error" role="alert">${escapeHtml(label)}: ${escapeHtml(error.message || error)}</div>`;
        }
      });
      html += `</div>`;
    }

    this.el.innerHTML = html;

    if (opKey === 'Input') {
      const formatEl = this.el.querySelector('#data-source-format');
      const valueEl = this.el.querySelector('#data-source-value');
      const errorEl = this.el.querySelector('#data-source-error');
      const portId = cNode.outputs[0];
      let format = nodeRecord.sourceFormat || 'hex';
      formatEl.value = format;
      try {
        valueEl.value = encodeSource(this.circuit.pull_data(portId), format);
      } catch (error) {
        format = 'hex';
        formatEl.value = format;
        nodeRecord.sourceFormat = format;
        valueEl.value = encodeSource(this.circuit.pull_data(portId), format);
        errorEl.textContent = `Cannot display these bytes as text: ${error.message}`;
      }

      formatEl.addEventListener('change', () => {
        try {
          valueEl.value = encodeSource(decodeSource(valueEl.value, format), formatEl.value);
          format = formatEl.value;
          nodeRecord.sourceFormat = format;
          errorEl.textContent = '';
        } catch (error) {
          formatEl.value = format;
          errorEl.textContent = `Cannot change format: ${error.message}`;
        }
      });

      this.el.querySelector('#data-source-apply').addEventListener('click', () => {
        try {
          const bytes = decodeSource(valueEl.value, format);
          this.circuit.set_source_data(portId, bytes);
          log(`Set data node to ${bytes.length} byte(s)`, 'info');
          this.inspect(nodeId, nodeRecord);
        } catch (error) {
          const message = String(error.message || error);
          errorEl.textContent = message;
          log(`Could not set data: ${message}`, 'warn');
        }
      });
    }

    const applyPortHex = (btn) => {
      const portId = parseInt(btn.dataset.portId);
      const row    = btn.closest('.inspector-set-data');
      const input  = row.querySelector('input');
      const errEl  = row.nextElementSibling;
      let hexStr   = input.value.trim().replace(/^0x/i, '').replace(/\s+/g, '');

      if (!/^[0-9a-fA-F]+$/.test(hexStr)) {
        if (errEl && errEl.classList.contains('inspector-error')) {
          errEl.textContent = 'Enter valid hex digits (0-9, a-f).';
        }
        log(`Invalid hex input for port ${portId}`, 'warn');
        return;
      }

      if (hexStr.length % 2 === 1) {
        hexStr = '0' + hexStr;
      }

      const expectedBytes = Number(btn.dataset.bytes);
      if (hexStr.length !== expectedBytes * 2) {
        errEl.textContent = `Enter exactly ${expectedBytes} byte${expectedBytes === 1 ? '' : 's'} of hex.`;
        log(`Invalid data width for port ${portId}`, 'warn');
        return;
      }

      const bytes = [];
      for (let i = 0; i < hexStr.length; i += 2) {
        bytes.push(parseInt(hexStr.slice(i, i + 2), 16));
      }
      const arr = new Uint8Array(bytes);
      try {
        this.circuit.set_port_data(portId, arr);
      } catch (error) {
        const message = String(error.message || error);
        errEl.textContent = message;
        log(`Could not set port ${portId}: ${message}`, 'warn');
        return;
      }
      const inputLabel = m.inputLabels[cNode.inputs.indexOf(portId)];
      log(inputLabel === 'Private key'
        ? `Set private key on port ${portId} (${bytes.length} bytes)`
        : `Set port ${portId} = 0x${hexStr.toUpperCase()}`, 'info');

      // Refresh
      if (this.sandbox.selectedNode !== null) {
        const n = this.sandbox.nodes.find(n => n.id === this.sandbox.selectedNode);
        if (n) this.inspect(this.sandbox.selectedNode, n);
      }
    };

    // Wire up "Set" buttons and Enter key
    this.el.querySelectorAll('.btn-set-port').forEach(btn => {
      btn.addEventListener('click', () => applyPortHex(btn));
      const input = btn.previousElementSibling;
      if (input) {
        input.addEventListener('keydown', e => {
          if (e.key === 'Enter') {
            e.preventDefault();
            applyPortHex(btn);
          }
        });
      }
    });
  }

  _portHtml(portId, label, data, isInput) {
    const hexStr = this._toHex(data);
    const binStr = this._toBin(data);
    const inputHtml = isInput && data.length > 0 ? `
      <div class="inspector-set-data">
        <input type="text" placeholder="hex e.g. 0a1b2c" aria-label="Set hex value for ${label}" />
        <button type="button" class="tb-btn btn-set-port" data-port-id="${portId}" data-bytes="${data.length}">Set</button>
      </div>
      <div class="inspector-error" aria-live="polite"></div>` : '';

    return `
      <div class="inspector-port">
        <div class="inspector-port-name">
          <span>${label}</span>
          <span class="inspector-port-id">Port ${portId}</span>
        </div>
        <div class="inspector-val-row">
          <span class="inspector-val-tag">HEX</span>
          <span class="inspector-port-hex">${hexStr || '(empty)'}</span>
        </div>
        <div class="inspector-val-row">
          <span class="inspector-val-tag">BIN</span>
          <span class="inspector-port-bin">${binStr || '(empty)'}</span>
        </div>
        ${inputHtml}
      </div>`;
  }

  _toHex(data) {
    if (!data || !data.length) return '';
    return Array.from(data).map(b => b.toString(16).padStart(2,'0')).join(' ');
  }

  _toBin(data) {
    if (!data || !data.length) return '';
    return Array.from(data).map(b => b.toString(2).padStart(8,'0')).join(' ');
  }
}

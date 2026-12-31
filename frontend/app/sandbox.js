// sandbox.js — Canvas engine: nodes, wires, execution, inspector
import { Inspector, symmetricMeta } from './inspector.js';
import { log } from './logger.js';

// ── Op metadata ─────────────────────────────────────────────────────────────
const OP_META = {
  Input:    { label: 'Data',     colorClass: 'input',   inputs: [],                     outputs: ['Data'] },
  Xor:      { label: 'XOR',      colorClass: 'xor',     inputs: ['A','B'],              outputs: ['Out'] },
  And:      { label: 'AND',      colorClass: 'xor',     inputs: ['A','B'],              outputs: ['Out'] },
  Or:       { label: 'OR',       colorClass: 'xor',     inputs: ['A','B'],              outputs: ['Out'] },
  Not:      { label: 'NOT',      colorClass: 'xor',     inputs: ['In'],                 outputs: ['Out'] },
  Add:      { label: 'Add',      colorClass: 'xor',     inputs: ['A','B'],              outputs: ['Out'] },
  Concat:   { label: 'Concat',   colorClass: 'xor',     inputs: ['A','B'],              outputs: ['Out'] },
  ShiftLeft: { label: 'Shift left', colorClass: 'xor', inputs: ['Data','Bits'],         outputs: ['Out'] },
  ShiftRight: { label: 'Shift right', colorClass: 'xor', inputs: ['Data','Bits'],       outputs: ['Out'] },
  RotateLeft: { label: 'Rotate left', colorClass: 'xor', inputs: ['Data','Bits'],       outputs: ['Out'] },
  RotateRight: { label: 'Rotate right', colorClass: 'xor', inputs: ['Data','Bits'],     outputs: ['Out'] },
  SBox:     { label: 'S-Box',    colorClass: 'sbox',    inputs: ['In'],                 outputs: ['Out'] },
  Caesar:   { label: 'Caesar',   colorClass: 'caesar',  inputs: ['Data','Key'],         outputs: ['Out'] },
  Vigenere: { label: 'Vigenere', colorClass: 'vigenere',inputs: ['Data','Key','Len'],   outputs: ['Out'] },
  CaesarText: { label: 'Caesar cipher', colorClass: 'caesar', inputs: ['Text'], outputs: ['Text'] },
  VigenereText: { label: 'Vigenere cipher', colorClass: 'vigenere', inputs: ['Text'], outputs: ['Text'] },
  X25519Public: { label: 'X25519 public key', colorClass: 'hash', inputs: ['Private key'], outputs: ['Public key'] },
  X25519Shared: { label: 'X25519 agreement', colorClass: 'hash', inputs: ['Private key', 'Peer public key'], outputs: ['Shared secret'] },
  SchnorrPublic: { label: 'Schnorr public key', colorClass: 'hash', inputs: ['Private key'], outputs: ['Public key'] },
  SchnorrSign: { label: 'Schnorr sign', colorClass: 'hash', inputs: ['Message', 'Private key'], outputs: ['Signature'] },
  SchnorrVerify: { label: 'Schnorr verify', colorClass: 'hash', inputs: ['Message', 'Public key', 'Signature'], outputs: ['Valid'] },
};

const HASH_LABELS = {
  Md5: 'MD5', Sha1: 'SHA-1', Sha256: 'SHA-256', Sha512: 'SHA-512',
  Sha3_224: 'SHA3-224', Sha3_256: 'SHA3-256', Sha3_384: 'SHA3-384', Sha3_512: 'SHA3-512',
  Shake128: 'SHAKE128', Shake256: 'SHAKE256', HmacSha256: 'HMAC-SHA-256',
  HmacSha256Verify: 'Verify HMAC-SHA-256'
};
Object.entries(HASH_LABELS).forEach(([op, label]) => {
  OP_META[op] = {
    label, colorClass: 'hash',
    inputs: op === 'HmacSha256Verify' ? ['Message', 'Key', 'Tag']
      : op === 'HmacSha256' ? ['Message', 'Key'] : ['Message'],
    outputs: [op === 'HmacSha256Verify' ? 'Valid' : op === 'HmacSha256' ? 'Tag' : 'Digest']
  };
});

// Default S-Box (AES SubBytes)
const AES_SBOX = [
  0x63,0x7c,0x77,0x7b,0xf2,0x6b,0x6f,0xc5,0x30,0x01,0x67,0x2b,0xfe,0xd7,0xab,0x76,
  0xca,0x82,0xc9,0x7d,0xfa,0x59,0x47,0xf0,0xad,0xd4,0xa2,0xaf,0x9c,0xa4,0x72,0xc0,
  0xb7,0xfd,0x93,0x26,0x36,0x3f,0xf7,0xcc,0x34,0xa5,0xe5,0xf1,0x71,0xd8,0x31,0x15,
  0x04,0xc7,0x23,0xc3,0x18,0x96,0x05,0x9a,0x07,0x12,0x80,0xe2,0xeb,0x27,0xb2,0x75,
  0x09,0x83,0x2c,0x1a,0x1b,0x6e,0x5a,0xa0,0x52,0x3b,0xd6,0xb3,0x29,0xe3,0x2f,0x84,
  0x53,0xd1,0x00,0xed,0x20,0xfc,0xb1,0x5b,0x6a,0xcb,0xbe,0x39,0x4a,0x4c,0x58,0xcf,
  0xd0,0xef,0xaa,0xfb,0x43,0x4d,0x33,0x85,0x45,0xf9,0x02,0x7f,0x50,0x3c,0x9f,0xa8,
  0x51,0xa3,0x40,0x8f,0x92,0x9d,0x38,0xf5,0xbc,0xb6,0xda,0x21,0x10,0xff,0xf3,0xd2,
  0xcd,0x0c,0x13,0xec,0x5f,0x97,0x44,0x17,0xc4,0xa7,0x7e,0x3d,0x64,0x5d,0x19,0x73,
  0x60,0x81,0x4f,0xdc,0x22,0x2a,0x90,0x88,0x46,0xee,0xb8,0x14,0xde,0x5e,0x0b,0xdb,
  0xe0,0x32,0x3a,0x0a,0x49,0x06,0x24,0x5c,0xc2,0xd3,0xac,0x62,0x91,0x95,0xe4,0x79,
  0xe7,0xc8,0x37,0x6d,0x8d,0xd5,0x4e,0xa9,0x6c,0x56,0xf4,0xea,0x65,0x7a,0xae,0x08,
  0xba,0x78,0x25,0x2e,0x1c,0xa6,0xb4,0xc6,0xe8,0xdd,0x74,0x1f,0x4b,0xbd,0x8b,0x8a,
  0x70,0x3e,0xb5,0x66,0x48,0x03,0xf6,0x0e,0x61,0x35,0x57,0xb9,0x86,0xc1,0x1d,0x9e,
  0xe1,0xf8,0x98,0x11,0x69,0xd9,0x8e,0x94,0x9b,0x1e,0x87,0xe9,0xce,0x55,0x28,0xdf,
  0x8c,0xa1,0x89,0x0d,0xbf,0xe6,0x42,0x68,0x41,0x99,0x2d,0x0f,0xb0,0x54,0xbb,0x16,
];

// ── Sandbox class ────────────────────────────────────────────────────────────
export class Sandbox {
  constructor(circuit) {
    this.circuit     = circuit;
    this.nodes       = [];       // { id, opType, el, portEls: {portId: domEl}, x, y }
    this.wires       = [];       // { id, fromPort, toPort, path }
    this.stepCount   = 0;
    this.wiringFrom  = null;     // { portId, el, isOutput }
    this.selectedNode = null;

    this.canvasEl  = document.getElementById('canvas-area');
    this.wireSvg   = document.getElementById('wire-layer');
    this.inspector = new Inspector(circuit, this);

    this._wirePreview = null;   // SVG path for live preview
    this._nodeIdCounter = 0;
    this._keyGenerationId = 0;
    this._generatedRsaLengths = null;
    this._generatedDsaLengths = null;
    this._cancelKeyWorker = null;

    this._initPaletteDrag();
    this._initCanvasDrop();
    this._initControls();
    this._initMouseMove();
    window.addEventListener('resize', () => {
      this.nodes.forEach(node => {
        node.x = Math.max(0, Math.min(node.el.offsetLeft, this.canvasEl.clientWidth - node.el.offsetWidth));
        node.y = Math.max(0, Math.min(node.el.offsetTop, this.canvasEl.clientHeight - node.el.offsetHeight));
        node.el.style.left = `${node.x}px`;
        node.el.style.top = `${node.y}px`;
      });
      this._redrawWires();
    });
  }

  // ── Palette drag ──────────────────────────────────────────────────────────
  _initPaletteDrag() {
    document.querySelectorAll('.palette-node').forEach(el => {
      el.addEventListener('dragstart', e => {
        const options = this._paletteOptions(el);
        if (options === null) {
          e.preventDefault();
          return;
        }
        e.dataTransfer.setData('op', el.dataset.op);
        e.dataTransfer.setData('width', String(options.width));
        e.dataTransfer.setData('parameters', JSON.stringify(options.parameters));
      });
      el.addEventListener('click', () => {
        const options = this._paletteOptions(el);
        if (options === null) return;
        const offset = (this.nodes.length % 6) * 24;
        const x = Math.max(0, Math.min(this.canvasEl.clientWidth - 180,
          (this.canvasEl.clientWidth - 180) / 2 + offset));
        const y = Math.max(0, Math.min(this.canvasEl.clientHeight - 160, 32 + offset));
        const nodeId = this._placeNode(el.dataset.op, options.width, x, y, options.parameters);
        if (nodeId !== undefined) {
          this._selectNode(nodeId);
          this.canvasEl.scrollIntoView({ block: 'nearest' });
        }
      });
    });
  }

  _paletteOptions(el) {
    const op = el.dataset.op;
    if (op === 'SchnorrSign' || op === 'SchnorrVerify' || op === 'Dsa') {
      const errorEl = document.getElementById('public-key-settings-error');
      const bytes = document.getElementById('signature-message-bytes').valueAsNumber;
      const keyBytes = document.getElementById('dsa-key-bytes').valueAsNumber;
      let error = '';
      if (!Number.isInteger(bytes) || bytes < 0 || bytes > 8191) {
        error = 'Signature message size must be a whole number from 0 to 8191 bytes.';
      } else if (op === 'Dsa' && (!Number.isInteger(keyBytes) || keyBytes < 1 || keyBytes > 8191)) {
        error = 'DSA DER key size must be a whole number from 1 to 8191 bytes.';
      }
      if (error) {
        errorEl.textContent = error;
        log(error, 'warn');
        return null;
      }
      errorEl.textContent = '';
      return { width: bytes * 8, parameters: op === 'Dsa' ? {
        key_bytes: keyBytes, signature_bytes: Number(document.getElementById('dsa-signature-bytes').value),
        verify: document.getElementById('dsa-direction').value === 'verify'
      } : null };
    }
    if (op === 'RsaOaep') {
      const errorEl = document.getElementById('public-key-settings-error');
      const bytes = document.getElementById('rsa-message-bytes').valueAsNumber;
      const keyBytes = document.getElementById('rsa-key-bytes').valueAsNumber;
      const modulusBytes = Number(document.getElementById('rsa-modulus-bits').value) / 8;
      let error = '';
      if (!Number.isInteger(bytes) || bytes < 0 || bytes > modulusBytes - 66) {
        error = `Plaintext size must be a whole number from 0 to ${modulusBytes - 66} bytes for this RSA key.`;
      } else if (!Number.isInteger(keyBytes) || keyBytes < 1 || keyBytes > 8191) {
        error = 'RSA DER key size must be a whole number from 1 to 8191 bytes.';
      }
      if (error) {
        errorEl.textContent = error;
        log(error, 'warn');
        return null;
      }
      errorEl.textContent = '';
      return { width: bytes * 8, parameters: { modulus_bytes: modulusBytes, key_bytes: keyBytes,
        decrypt: document.getElementById('rsa-direction').value === 'decrypt' } };
    }
    if (op === 'BlockCipher' || op === 'AesGcm') {
      const errorEl = document.getElementById('symmetric-settings-error');
      const bytes = document.getElementById('symmetric-message-bytes').valueAsNumber;
      const aad = document.getElementById('symmetric-aad-bytes').valueAsNumber;
      const algorithm = document.getElementById('symmetric-algorithm').value;
      const decrypt = document.getElementById('symmetric-direction').value === 'decrypt';
      let error = '';
      if (!Number.isInteger(bytes) || bytes < 0 || bytes > 8191) {
        error = 'Plaintext size must be a whole number from 0 to 8191 bytes.';
      } else if (op === 'AesGcm' && (!Number.isInteger(aad) || aad < 0 || aad > 8191)) {
        error = 'Associated-data size must be a whole number from 0 to 8191 bytes.';
      } else if (op === 'AesGcm' && !algorithm.startsWith('Aes')) {
        error = 'GCM requires an AES cipher.';
      }
      if (error) {
        errorEl.textContent = error;
        log(error, 'warn');
        return null;
      }
      errorEl.textContent = '';
      const parameters = op === 'AesGcm'
        ? { algorithm: `${algorithm}Gcm`, aad_bytes: aad, decrypt }
        : { algorithm, mode: document.getElementById('symmetric-mode').value,
          padding: document.getElementById('symmetric-padding').value, decrypt };
      return { width: bytes * 8, parameters };
    }
    if (op === 'CaesarText' || op === 'VigenereText') {
      const errorEl = document.getElementById('classical-settings-error');
      const bytes = document.getElementById('classical-message-bytes').valueAsNumber;
      const shift = document.getElementById('caesar-shift').valueAsNumber;
      const key = document.getElementById('vigenere-key').value;
      const decrypt = document.getElementById('classical-direction').value === 'decrypt';
      let error = '';
      if (!Number.isInteger(bytes) || bytes < 0 || bytes > 8191) {
        error = 'Message size must be a whole number from 0 to 8191 bytes.';
      } else if (op === 'CaesarText' && (!Number.isInteger(shift) || shift < 0 || shift > 25)) {
        error = 'Caesar shift must be a whole number from 0 to 25.';
      } else if (op === 'VigenereText' && !/^[a-zA-Z]+$/.test(key)) {
        error = 'Vigenere key must contain only ASCII letters.';
      }
      if (error) {
        errorEl.textContent = error;
        log(error, 'warn');
        return null;
      }
      errorEl.textContent = '';
      return { width: bytes * 8, parameters: op === 'CaesarText' ? { shift, decrypt } : { key, decrypt } };
    }
    if (!Object.hasOwn(HASH_LABELS, op)) {
      const width = this._paletteWidth(el);
      return width === null ? null : { width, parameters: null };
    }

    const errorEl = document.getElementById('hash-settings-error');
    const readBytes = (id, minimum, label) => {
      const value = document.getElementById(id).valueAsNumber;
      if (!Number.isInteger(value) || value < minimum || value > 8191) {
        throw new Error(`${label} must be a whole number from ${minimum} to 8191 bytes.`);
      }
      return value;
    };
    try {
      const width = readBytes('hash-message-bytes', 0, 'Message size') * 8;
      let parameters = null;
      if (op === 'Shake128' || op === 'Shake256') {
        parameters = { output_bytes: readBytes('hash-output-bytes', 1, 'SHAKE output size') };
      } else if (op === 'HmacSha256' || op === 'HmacSha256Verify') {
        parameters = { key_bytes: readBytes('hash-key-bytes', 0, 'HMAC key size') };
      }
      errorEl.textContent = '';
      return { width, parameters };
    } catch (error) {
      errorEl.textContent = error.message;
      log(error.message, 'warn');
      return null;
    }
  }

  _paletteWidth(el) {
    if (!['Xor', 'And', 'Or', 'Not', 'Add', 'Concat', 'ShiftLeft', 'ShiftRight', 'RotateLeft', 'RotateRight'].includes(el.dataset.op)) {
      return parseInt(el.dataset.width || '8', 10);
    }
    const bytes = document.getElementById('gate-width').valueAsNumber;
    const errorEl = document.getElementById('gate-width-error');
    const max = el.dataset.op === 'Concat' ? 4095 : 8191;
    if (!Number.isInteger(bytes) || bytes < 1 || bytes > max) {
      errorEl.textContent = `Enter a whole number from 1 to ${max} bytes.`;
      log(errorEl.textContent, 'warn');
      return null;
    }
    errorEl.textContent = '';
    return bytes * 8;
  }

  // ── Canvas drop ───────────────────────────────────────────────────────────
  _initCanvasDrop() {
    this.canvasEl.addEventListener('dragover', e => e.preventDefault());
    this.canvasEl.addEventListener('drop', e => {
      e.preventDefault();
      const op    = e.dataTransfer.getData('op');
      const width = parseInt(e.dataTransfer.getData('width') || '8');
      if (!op) return;
      let parameters = null;
      try {
        const data = e.dataTransfer.getData('parameters');
        if (data) parameters = JSON.parse(data);
      } catch (error) {
        log(`Invalid node settings: ${error.message}`, 'warn');
        return;
      }

      const rect = this.canvasEl.getBoundingClientRect();
      const x = e.clientX - rect.left - 80;
      const y = e.clientY - rect.top  - 40;

      this._placeNode(op, width, x, y, parameters);
    });
  }

  // ── Controls ──────────────────────────────────────────────────────────────
  _initControls() {
    document.getElementById('btn-step').addEventListener('click', () => this.step());
    document.getElementById('btn-run-all').addEventListener('click', () => this.runAll());
    document.getElementById('btn-randomize').addEventListener('click', () => this.randomize());
    document.getElementById('btn-clear-circuit').addEventListener('click', () => this.clear());
    document.getElementById('btn-cancel-wire').addEventListener('click', () => this._cancelWiring());
    document.getElementById('generate-rsa-keypair').addEventListener('click', () => this._generateKeypair('rsa'));
    document.getElementById('generate-x25519-keypair').addEventListener('click', () => this._generateKeypair('x25519'));
    document.getElementById('generate-schnorr-keypair').addEventListener('click', () => this._generateKeypair('schnorr'));
    document.getElementById('generate-dsa-keypair').addEventListener('click', () => this._generateKeypair('dsa'));
    document.getElementById('dsa-direction').addEventListener('change', () => this._setGeneratedDsaKeySize());
    document.getElementById('rsa-direction').addEventListener('change', () => this._setGeneratedRsaKeySize());
    document.getElementById('rsa-modulus-bits').addEventListener('change', () => this._setGeneratedRsaKeySize());
    document.addEventListener('keydown', e => {
      if (e.key === 'Escape' && this.wiringFrom) this._cancelWiring();
    });

    document.getElementById('btn-view-json').addEventListener('click', () => {
      document.getElementById('json-content').textContent = this.circuit.to_json();
      document.getElementById('json-modal').style.display = 'flex';
    });
    document.getElementById('btn-close-json').addEventListener('click', () => {
      document.getElementById('json-modal').style.display = 'none';
    });

    // Click on canvas background — deselect
    this.canvasEl.addEventListener('click', e => {
      if (e.target === this.canvasEl || e.target.classList.contains('canvas-empty-hint') || e.target.classList.contains('ceh-icon') || e.target.classList.contains('ceh-text')) {
        this._cancelWiring();
        this._selectNode(null);
      }
    });
  }

  _setGeneratedRsaKeySize() {
    const sizes = this._generatedRsaLengths;
    if (!sizes || sizes.bits !== Number(document.getElementById('rsa-modulus-bits').value)) return;
    const decrypt = document.getElementById('rsa-direction').value === 'decrypt';
    document.getElementById('rsa-key-bytes').value = decrypt ? sizes.private : sizes.public;
  }

  _setGeneratedDsaKeySize() {
    if (!this._generatedDsaLengths) return;
    const verify = document.getElementById('dsa-direction').value === 'verify';
    document.getElementById('dsa-key-bytes').value = verify
      ? this._generatedDsaLengths.public : this._generatedDsaLengths.private;
  }

  _generateDsaInWorker() {
    const worker = new Worker(new URL('./public-key-worker.js', import.meta.url), { type: 'module' });
    return new Promise((resolve, reject) => {
      const finish = (error, pair) => {
        worker.terminate();
        this._cancelKeyWorker = null;
        if (error) reject(error); else resolve(pair);
      };
      this._cancelKeyWorker = () => finish(new Error('DSA key generation cancelled.'));
      worker.onmessage = event => {
        if (event.data.error) finish(new Error(event.data.error));
        else finish(null, event.data.pair);
      };
      worker.onerror = event => finish(new Error(event.message || 'DSA key generation worker failed.'));
      worker.onmessageerror = () => finish(new Error('Could not read the generated DSA keys.'));
      worker.postMessage('generate-dsa');
    });
  }

  async _generateKeypair(kind) {
    const errorEl = document.getElementById('public-key-settings-error');
    const statusEl = document.getElementById('public-key-status');
    const buttons = [
      document.getElementById('generate-rsa-keypair'),
      document.getElementById('generate-x25519-keypair'),
      document.getElementById('generate-schnorr-keypair'),
      document.getElementById('generate-dsa-keypair')
    ];
    const generation = ++this._keyGenerationId;
    const bits = Number(document.getElementById('rsa-modulus-bits').value);
    const created = [];
    buttons.forEach(button => { button.disabled = true; });
    errorEl.textContent = '';
    statusEl.textContent = kind === 'dsa' ? 'Generating DSA parameters and keys; this may take a while...' : 'Generating keys...';
    try {
      let privateKey, publicKey;
      if (kind === 'rsa') {
        if (!globalThis.crypto?.subtle) throw new Error('RSA key generation requires a secure browser context (HTTPS or localhost).');
        const pair = await crypto.subtle.generateKey({
          name: 'RSA-OAEP', modulusLength: bits, publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256'
        }, true, ['encrypt', 'decrypt']);
        if (generation !== this._keyGenerationId) return;
        const [privateDer, publicDer] = await Promise.all([
          crypto.subtle.exportKey('pkcs8', pair.privateKey),
          crypto.subtle.exportKey('spki', pair.publicKey)
        ]);
        privateKey = new Uint8Array(privateDer);
        publicKey = new Uint8Array(publicDer);
      } else {
        const pair = kind === 'dsa' ? await this._generateDsaInWorker()
          : kind === 'schnorr' ? this.circuit.generate_schnorr_keypair()
          : this.circuit.generate_x25519_keypair();
        [privateKey, publicKey] = pair.map(bytes => new Uint8Array(bytes));
      }
      if (generation !== this._keyGenerationId) return;
      const label = { rsa: 'RSA', x25519: 'X25519', schnorr: 'Schnorr', dsa: 'DSA' }[kind];
      for (const [name, data] of [['private', privateKey], ['public', publicKey]]) {
        if (!data.length || data.length > 8191) throw new Error('Generated key exceeds the supported data-node size.');
        const x = Math.max(0, (this.canvasEl.clientWidth - 180) / 2 + created.length * 24);
        const id = this._placeNode('Input', 8, x, 32 + created.length * 120, null, `${label} ${name} key`);
        if (id === undefined) throw new Error(`Could not add the ${name} key node.`);
        created.push(id);
        const node = JSON.parse(this.circuit.to_json()).nodes.find(item => item.id === id);
        this.circuit.set_source_data(node.outputs[0], data);
      }
      if (kind === 'rsa') {
        this._generatedRsaLengths = { bits, private: privateKey.length, public: publicKey.length };
        this._setGeneratedRsaKeySize();
      }
      if (kind === 'dsa') {
        this._generatedDsaLengths = { private: privateKey.length, public: publicKey.length };
        document.getElementById('dsa-signature-bytes').value = '64';
        this._setGeneratedDsaKeySize();
      }
      this._selectNode(created[1]);
      statusEl.textContent = `${label} key pair added as data nodes.`;
      log(`${label} key pair generated`, 'info');
    } catch (error) {
      if (generation !== this._keyGenerationId) return;
      created.forEach(id => this._removeNode(id));
      const message = String(error.message || error);
      errorEl.textContent = message;
      statusEl.textContent = '';
      log(`Could not generate key pair: ${message}`, 'warn');
    } finally {
      buttons.forEach(button => { button.disabled = false; });
    }
  }

  // ── Mouse move — wire preview ──────────────────────────────────────────────
  _initMouseMove() {
    this.canvasEl.addEventListener('mousemove', e => {
      if (!this.wiringFrom) return;

      const rect = this.canvasEl.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;

      const src = this._getPortCenter(this.wiringFrom.portId, this.wiringFrom.el);

      if (!this._wirePreview) {
        this._wirePreview = document.createElementNS('http://www.w3.org/2000/svg','path');
        this._wirePreview.classList.add('wire-preview');
        this.wireSvg.appendChild(this._wirePreview);
      }
      this._wirePreview.setAttribute('d', this._makePath(src.x, src.y, mx, my));
    });
  }

  // ── Place node ────────────────────────────────────────────────────────────
  _placeNode(opType, width, x, y, parameters = null, customLabel = null) {
    const meta = opType === 'BlockCipher' || opType === 'AesGcm'
      ? symmetricMeta(opType, parameters)
      : opType === 'RsaOaep'
        ? { label: `RSA-OAEP ${parameters.decrypt ? 'decrypt' : 'encrypt'}`, colorClass: 'hash',
          inputs: [parameters.decrypt ? 'Ciphertext' : 'Plaintext', parameters.decrypt ? 'Private key' : 'Public key'],
          outputs: [parameters.decrypt ? 'Plaintext' : 'Ciphertext'] }
        : opType === 'Dsa'
          ? { label: `DSA ${parameters.verify ? 'verify' : 'sign'} (educational)`, colorClass: 'hash',
            inputs: parameters.verify ? ['Message', 'Public key', 'Signature'] : ['Message', 'Private key'],
            outputs: [parameters.verify ? 'Valid' : 'Signature'] }
          : OP_META[opType];
    if (!meta) return;

    // Determine JS op argument
    let opArg;
    if (opType === 'SBox') {
      opArg = { SBox: Array.from(AES_SBOX) };
    } else {
      opArg = { [opType]: parameters };
    }

    const nodeIdx = this.nodes.length;
    const name    = `${customLabel || meta.label}_${++this._nodeIdCounter}`;
    try {
      this.circuit.add_node(name, opArg, width);
    } catch (error) {
      const message = String(error.message || error);
      log(`Cannot add node: ${message}`, 'warn');
      if (Object.hasOwn(HASH_LABELS, opType)) {
        document.getElementById('hash-settings-error').textContent = message;
      } else if (opType === 'CaesarText' || opType === 'VigenereText') {
        document.getElementById('classical-settings-error').textContent = message;
      } else if (opType === 'BlockCipher' || opType === 'AesGcm') {
        document.getElementById('symmetric-settings-error').textContent = message;
      } else if (['RsaOaep', 'X25519Public', 'X25519Shared', 'SchnorrPublic', 'SchnorrSign', 'SchnorrVerify', 'Dsa'].includes(opType)) {
        document.getElementById('public-key-settings-error').textContent = message;
      }
      return;
    }

    // Circuit gives us consecutive port IDs — we need to track which node
    // maps to which ports.  The circuit JSON is the ground truth.
    const json   = JSON.parse(this.circuit.to_json());
    const cNode  = json.nodes[json.nodes.length - 1];
    const nodeId = cNode.id;

    const inputPortIds  = cNode.inputs;
    const outputPortIds = cNode.outputs;

    const el = this._buildNodeEl(name, opType, meta, inputPortIds, outputPortIds, nodeId);
    el.style.left = Math.max(0, x) + 'px';
    el.style.top  = Math.max(0, y) + 'px';
    this.canvasEl.appendChild(el);

    const portEls = {};
    el.querySelectorAll('[data-port-id]').forEach(p => {
      portEls[parseInt(p.dataset.portId)] = p;
    });

    this.nodes.push({ id: nodeId, name, opType, el, portEls, x, y });

    this._initNodeDrag(el, nodeId);
    this._initPortClicks(el, nodeId);

    log(`Added ${name} (node ${nodeId})`, 'info');
    this._hideEmptyHint();
    document.getElementById('canvas-empty-hint').classList.add('hidden');

    return nodeId;
  }

  // ── Build node DOM ────────────────────────────────────────────────────────
  _buildNodeEl(name, opType, meta, inputIds, outputIds, nodeId) {
    const el = document.createElement('div');
    el.classList.add('cn-node');
    el.dataset.nodeId = nodeId;

    // Header
    const header = document.createElement('div');
    header.classList.add('cn-header');

    const bar = document.createElement('div');
    bar.classList.add('cn-type-bar', meta.colorClass);

    const label = document.createElement('div');
    label.classList.add('cn-label');
    label.textContent = name;

    const delBtn = document.createElement('button');
    delBtn.classList.add('cn-delete');
    delBtn.innerHTML = '×';
    delBtn.title = 'Remove node';
    delBtn.addEventListener('click', e => {
      e.stopPropagation();
      this._removeNode(nodeId);
    });

    header.append(bar, label, delBtn);

    // Body — ports
    const body  = document.createElement('div');
    body.classList.add('cn-body');
    const ports = document.createElement('div');
    ports.classList.add('cn-ports');

// Input ports
    inputIds.forEach((pId, i) => {
      const row = document.createElement('div');
      row.classList.add('cn-port-row');

      const dot = document.createElement('div');
      dot.classList.add('cn-port');
      dot.dataset.portId   = pId;
      dot.dataset.isOutput = 'false';
      dot.title = `Port ${pId}`;

      // Hover to show value
      dot.addEventListener('mouseenter', () => {
        try {
          const data = this.circuit.pull_data(pId);
          if (data && data.length > 0) {
            const hex = Array.from(data).map(b => b.toString(16).padStart(2, '0')).join(' ');
            dot.title = `Value: ${hex}`;
          }
        } catch (e) { dot.title = `Error: ${String(e.message || e)}`; }
      });
      dot.addEventListener('mouseleave', () => {
        dot.title = `Port ${pId}`;
      });

      const lbl = document.createElement('span');
      lbl.classList.add('cn-port-label');
      lbl.textContent = meta.inputs[i] || `in${i}`;

      row.append(dot, lbl);
      ports.appendChild(row);
    });

    // Separator
    if (inputIds.length && outputIds.length) {
      const sep = document.createElement('div');
      sep.style.cssText = 'height:4px;border-top:1px solid var(--border-dim);margin:4px 0;';
      ports.appendChild(sep);
    }

    // Output ports
      outputIds.forEach((pId, i) => {
      const row = document.createElement('div');
      row.classList.add('cn-port-row', 'out');

      const lbl = document.createElement('span');
      lbl.classList.add('cn-port-label');
      lbl.textContent = meta.outputs[i] || `out${i}`;

      const dot = document.createElement('div');
      dot.classList.add('cn-port');
      dot.dataset.portId   = pId;
      dot.dataset.isOutput = 'true';
      dot.title = `Port ${pId}`;

      // Hover to show value
      dot.addEventListener('mouseenter', () => {
        try {
          const data = this.circuit.pull_data(pId);
          if (data && data.length > 0) {
            const hex = Array.from(data).map(b => b.toString(16).padStart(2, '0')).join(' ');
            dot.title = `Value: ${hex}`;
          }
        } catch (e) { dot.title = `Error: ${String(e.message || e)}`; }
      });
      dot.addEventListener('mouseleave', () => {
        dot.title = `Port ${pId}`;
      });

      row.append(lbl, dot);
      ports.appendChild(row);
    });

    body.appendChild(ports);
    el.append(header, body);
    return el;
  }

  // ── Node drag ─────────────────────────────────────────────────────────────
  _initNodeDrag(el, nodeId) {
    let dragging = false, ox = 0, oy = 0;

    el.addEventListener('mousedown', e => {
      if (e.target.classList.contains('cn-port') ||
          e.target.classList.contains('cn-delete')) return;

      e.stopPropagation();
      dragging = true;
      const rect = this.canvasEl.getBoundingClientRect();
      ox = e.clientX - rect.left - el.offsetLeft;
      oy = e.clientY - rect.top - el.offsetTop;

      this._selectNode(nodeId);

      const onMove = e => {
        if (!dragging) return;
        const rect = this.canvasEl.getBoundingClientRect();
        const nx = e.clientX - rect.left - ox;
        const ny = e.clientY - rect.top  - oy;
        el.style.left = Math.max(0, nx) + 'px';
        el.style.top  = Math.max(0, ny) + 'px';

        // Update node record
        const n = this.nodes.find(n => n.id === nodeId);
        if (n) { n.x = nx; n.y = ny; }

        this._redrawWires();
      };
      const onUp = () => {
        dragging = false;
        document.removeEventListener('mousemove', onMove);
        document.removeEventListener('mouseup', onUp);
      };
      document.addEventListener('mousemove', onMove);
      document.addEventListener('mouseup', onUp);
    });
  }

  // ── Port click — wiring ───────────────────────────────────────────────────
  _initPortClicks(el, nodeId) {
    el.querySelectorAll('.cn-port').forEach(portEl => {
      portEl.addEventListener('click', e => {
        e.stopPropagation();
        const portId   = parseInt(portEl.dataset.portId);
        const isOutput = portEl.dataset.isOutput === 'true';

        if (!this.wiringFrom) {
          // Start wiring from an output port
          if (!isOutput) {
            log('Start wiring from an output port', 'warn');
            return;
          }
          this.wiringFrom = { portId, el: portEl, nodeId, isOutput };
          portEl.classList.add('wiring-source');
          this.canvasEl.classList.add('is-wiring');
          document.getElementById('wire-status-box').classList.add('is-wiring');
          document.getElementById('btn-cancel-wire').style.display = 'block';
          document.getElementById('wire-mode-hint').textContent = 'Click an input port to connect';
          log(`Wiring from port ${portId}...`);
        } else {
          // Complete wiring to an input port
          if (isOutput) {
            log('Connect to an input port', 'warn');
            return;
          }
          if (this.wiringFrom.nodeId === nodeId) {
            log('Cannot wire a node to itself', 'warn');
            this._cancelWiring();
            return;
          }

          const fromPort = this.wiringFrom.portId;
          this._cancelWiring();
          this._addWire(fromPort, portId);
        }
      });
    });
  }

  // ── Add wire ──────────────────────────────────────────────────────────────
  _addWire(fromPort, toPort) {
    // Check duplicate
    if (this.wires.find(w => w.fromPort === fromPort && w.toPort === toPort)) {
      log('Wire already exists', 'warn');
      return;
    }

    try {
      this.circuit.add_connection(fromPort, toPort);
    } catch (error) {
      const message = String(error);
      document.getElementById('wire-mode-hint').textContent = message;
      log(message, 'warn');
      return;
    }

    const pathEl = document.createElementNS('http://www.w3.org/2000/svg','path');
    pathEl.classList.add('wire');
    pathEl.dataset.from = fromPort;
    pathEl.dataset.to   = toPort;
    pathEl.addEventListener('click', () => this._removeWire(fromPort, toPort));
    this.wireSvg.appendChild(pathEl);

    const wire = { fromPort, toPort, path: pathEl };
    this.wires.push(wire);

    // Mark ports as connected
    this._markPortConnected(fromPort, true);
    this._markPortConnected(toPort, true);

    this._redrawWire(wire);
    log(`Connected port ${fromPort} → ${toPort}`, 'info');
  }

  _removeWire(fromPort, toPort) {
    const idx = this.wires.findIndex(w => w.fromPort === fromPort && w.toPort === toPort);
    if (idx === -1) return;

    this.circuit.remove_connection(fromPort, toPort);
    this.wires[idx].path.remove();
    this.wires.splice(idx, 1);

    this._markPortConnected(fromPort, this.wires.some(w => w.fromPort === fromPort));
    this._markPortConnected(toPort,   this.wires.some(w => w.toPort === toPort));

    log(`Removed wire ${fromPort} → ${toPort}`);
  }

  _markPortConnected(portId, connected) {
    this.nodes.forEach(n => {
      const el = n.portEls[portId];
      if (el) el.classList.toggle('connected', connected);
    });
  }

  // ── Remove node ───────────────────────────────────────────────────────────
  _removeNode(nodeId) {
    const idx = this.nodes.findIndex(n => n.id === nodeId);
    if (idx === -1) return;

    const n = this.nodes[idx];

    this.circuit.remove_node(nodeId);
    if (this.wiringFrom?.nodeId === nodeId) this._cancelWiring();

    const allPortIds = Object.keys(n.portEls).map(Number);
    const affectedPorts = new Set();
    this.wires = this.wires.filter(w => {
      if (allPortIds.includes(w.fromPort) || allPortIds.includes(w.toPort)) {
        w.path.remove();
        affectedPorts.add(w.fromPort);
        affectedPorts.add(w.toPort);
        return false;
      }
      return true;
    });

    n.el.remove();
    this.nodes.splice(idx, 1);

    affectedPorts.forEach(portId => this._markPortConnected(
      portId, this.wires.some(w => w.fromPort === portId || w.toPort === portId)
    ));

    if (this.selectedNode === nodeId) this._selectNode(null);

    log(`Removed node ${n.name}`);

    if (this.nodes.length === 0) {
      document.getElementById('canvas-empty-hint').classList.remove('hidden');
    }
  }

  // ── Select node ───────────────────────────────────────────────────────────
  _selectNode(nodeId) {
    this.nodes.forEach(n => n.el.classList.remove('selected'));
    this.selectedNode = nodeId;
    if (nodeId !== null) {
      const n = this.nodes.find(n => n.id === nodeId);
      if (n) {
        n.el.classList.add('selected');
        this.inspector.inspect(nodeId, n);
      }
    } else {
      this.inspector.clear();
    }
  }

  // ── Cancel wiring ─────────────────────────────────────────────────────────
  _cancelWiring() {
    if (this.wiringFrom) {
      this.wiringFrom.el.classList.remove('wiring-source');
      this.wiringFrom = null;
    }
    if (this._wirePreview) {
      this._wirePreview.remove();
      this._wirePreview = null;
    }
    this.canvasEl.classList.remove('is-wiring');
    document.getElementById('wire-status-box').classList.remove('is-wiring');
    document.getElementById('btn-cancel-wire').style.display = 'none';
    document.getElementById('wire-mode-hint').textContent = 'Click an output port to start wiring';
  }

  // ── Wire path geometry ────────────────────────────────────────────────────
  _getPortCenter(portId, portEl) {
    const canvasRect = this.canvasEl.getBoundingClientRect();
    const portRect   = portEl.getBoundingClientRect();
    return {
      x: portRect.left + portRect.width  / 2 - canvasRect.left,
      y: portRect.top  + portRect.height / 2 - canvasRect.top,
    };
  }

  _makePath(x1, y1, x2, y2) {
    const cx = (x1 + x2) / 2;
    return `M ${x1} ${y1} C ${cx} ${y1}, ${cx} ${y2}, ${x2} ${y2}`;
  }

  _redrawWire(wire) {
    const fromEl = this._findPortEl(wire.fromPort);
    const toEl   = this._findPortEl(wire.toPort);
    if (!fromEl || !toEl) return;

    const a = this._getPortCenter(wire.fromPort, fromEl);
    const b = this._getPortCenter(wire.toPort,   toEl);
    wire.path.setAttribute('d', this._makePath(a.x, a.y, b.x, b.y));
  }

  _redrawWires() {
    this.wires.forEach(w => this._redrawWire(w));
    if (this._wirePreview && this.wiringFrom) {
      // Preview is handled by mousemove
    }
  }

  _findPortEl(portId) {
    for (const n of this.nodes) {
      if (n.portEls[portId]) return n.portEls[portId];
    }
    return null;
  }

  // ── Execution ─────────────────────────────────────────────────────────────
  step() {
    if (this.nodes.length === 0) {
      log('No nodes to evaluate', 'warn');
      return;
    }
    try {
      this.circuit.iterate();
    } catch (error) {
      log(`Evaluation failed: ${String(error.message || error)}`, 'warn');
      if (this.selectedNode !== null) {
        const n = this.nodes.find(n => n.id === this.selectedNode);
        if (n) this.inspector.inspect(this.selectedNode, n);
      }
      return;
    }
    this.stepCount++;
    document.getElementById('tb-step-count').textContent = this.stepCount;
    log(`Step ${this.stepCount} — evaluated ${this.nodes.length} node(s)`, 'info');

    // Flash evaluated nodes
    this.nodes.forEach(n => {
      n.el.classList.add('evaluating');
      setTimeout(() => n.el.classList.remove('evaluating'), 400);
    });

    // Mark active wires
    this.wires.forEach(w => w.path.classList.add('active'));

    // Refresh inspector
    if (this.selectedNode !== null) {
      const n = this.nodes.find(n => n.id === this.selectedNode);
      if (n) this.inspector.inspect(this.selectedNode, n);
    }
  }

  runAll() {
    try {
      this.circuit.run_rounds(3);
    } catch (error) {
      log(`Evaluation failed: ${String(error.message || error)}`, 'warn');
      if (this.selectedNode !== null) {
        const n = this.nodes.find(n => n.id === this.selectedNode);
        if (n) this.inspector.inspect(this.selectedNode, n);
      }
      return;
    }
    this.stepCount += 3;
    document.getElementById('tb-step-count').textContent = this.stepCount;
    log('Ran 3 rounds of evaluation', 'info');
    this.wires.forEach(w => w.path.classList.add('active'));
    if (this.selectedNode !== null) {
      const n = this.nodes.find(n => n.id === this.selectedNode);
      if (n) this.inspector.inspect(this.selectedNode, n);
    }
  }

  randomize() {
    if (this.nodes.length === 0) {
      log('Add nodes first', 'warn');
      return;
    }
    // Randomize all input ports (those with no incoming wire)
    const connectedInputs = new Set(this.wires.map(w => w.toPort));
    const ports = JSON.parse(this.circuit.to_json()).ports;

    this.nodes.forEach(n => {
      Object.entries(n.portEls).forEach(([portId, el]) => {
        const pid = parseInt(portId);
        const isInput = el.dataset.isOutput === 'false';
        if (isInput && !connectedInputs.has(pid)) {
          const port = ports.find(p => p.id === pid);
          const bytes = crypto.getRandomValues(new Uint8Array(Math.ceil(port.width / 8)));
          this.circuit.set_port_data(pid, bytes);
        }
      });
    });

    log('Randomized free input ports', 'info');
    if (this.selectedNode !== null) {
      const n = this.nodes.find(n => n.id === this.selectedNode);
      if (n) this.inspector.inspect(this.selectedNode, n);
    }
  }

  clear() {
    this._keyGenerationId++;
    if (this._cancelKeyWorker) this._cancelKeyWorker();
    this._generatedRsaLengths = null;
    this._generatedDsaLengths = null;
    document.getElementById('public-key-status').textContent = '';
    this.nodes.forEach(n => this.circuit.remove_node(n.id));
    this.nodes.forEach(n => n.el.remove());
    this.wires.forEach(w => w.path.remove());
    this.nodes = [];
    this.wires = [];
    this._cancelWiring();
    this._selectNode(null);
    this.stepCount = 0;
    document.getElementById('tb-step-count').textContent = '0';
    document.getElementById('canvas-empty-hint').classList.remove('hidden');
    log('Canvas cleared');
  }

  _hideEmptyHint() {
    document.getElementById('canvas-empty-hint').classList.add('hidden');
  }
}
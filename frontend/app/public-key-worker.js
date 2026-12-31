import initCryptoEngine, { CircuitWasm } from './crypto_engine_pkg/crypto_engine.js';

self.onmessage = async event => {
  if (event.data !== 'generate-dsa') return;
  let circuit;
  try {
    await initCryptoEngine();
    circuit = new CircuitWasm('DSA key generation');
    self.postMessage({ pair: circuit.generate_dsa_keypair() });
  } catch (error) {
    self.postMessage({ error: String(error.message || error) });
  } finally {
    if (circuit) circuit.free();
  }
};

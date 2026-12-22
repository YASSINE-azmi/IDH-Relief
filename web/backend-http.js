// The app's backend for the shared scanner and lab modules: everything runs
// natively on this laptop, behind the local API.
import { api, post } from './api.js';

const utf8b64 = (s) => btoa(String.fromCharCode(...new TextEncoder().encode(s)));

/** A found card in the shape the shared scanner shows. */
function report(found, ms) {
  const label = found.short_id
    ? `${found.short_id} — ${found.kind} card, ${found.tier} tier`
    : `${found.kind} card, ${found.tier} tier — sealed: unlock the keys to read it`;
  const signed = found.signed ? '\nsigned — signature not verified (needs v0.2.0)' : '';
  return {
    kind: 'bytes',
    payload_sha256: found.envelope_sha256,
    version: found.version,
    ecc: found.ecc,
    corrected: found.corrected,
    erasures: found.erasures,
    ms,
    image: null,
    bytes_b64: utf8b64((found.detail ? `${label}\n${found.detail}` : label) + signed),
  };
}

const reports = (r) => r.found.map((f) => report(f, r.ms));

// The server accepts 64 MB per upload; this leaves room for the form's own bytes.
const MAX_UPLOAD_MB = 63;

const count = (n) => Math.max(1, Math.trunc(n) || 1);

/**
 * `onStart` runs when a photo upload begins. `onScan` gets the server's
 * summary after every photo upload, and after a webcam frame that held a card.
 */
export function createHttpBackend(onStart, onScan) {
  return {
    caps: { maxTrials: 500, maxTrialsHighVersion: 500, defaultVersion: 40 },
    encode: (input, version, ecc) => post('/api/lab/encode', { input, version, ecc }),
    run: (params) => post('/api/lab/run', params),
    async sweep(params, param, range, steps, trials, onProgress, signal) {
      const { id } = await post('/api/lab/sweep', { params, param, range, steps: count(steps), trials: count(trials) });
      const path = `/api/lab/sweep/${id}`;
      let shown = 0;
      let done = false;
      while (!done && !signal?.aborted) {
        const r = await api(path);
        done = r.done;
        for (const point of r.points.slice(shown)) onProgress?.({ done: ++shown, total: r.total, point });
        if (!done) await new Promise((resolve) => setTimeout(resolve, 250));
      }
      // Stops the sweep if it still runs, and returns the points it finished.
      return api(path, { method: 'DELETE' });
    },
    async decodeFrame(blob) {
      const r = await api('/api/scan/frame', { method: 'POST', headers: { 'Content-Type': blob.type || 'image/jpeg' }, body: blob });
      if (r.found.length) onScan(r);
      return reports(r);
    },
    async decodeFiles(files) {
      onStart();
      if (files.reduce((sum, f) => sum + f.size, 0) > MAX_UPLOAD_MB * 1024 * 1024) {
        throw new Error(`these photos are over ${MAX_UPLOAD_MB} MB together: upload them in smaller batches.`);
      }
      const form = new FormData();
      for (const f of files) form.append('photos', f, f.name);
      const r = await api('/api/scan/photos', { method: 'POST', body: form });
      onScan(r);
      return reports(r);
    },
  };
}

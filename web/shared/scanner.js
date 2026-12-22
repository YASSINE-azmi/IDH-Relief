// Vendored from IDH-SMC idh-wasm/web/shared/scanner.js at commit f0a8873; change it there, then copy it here.
// The scanner: read codes from uploaded photos or from the camera. Payloads
// are shown with textContent only, so a code can never inject markup.
import { drawRgb, fromBase64 } from './image.js';

const MISSES_BEFORE_HINT = 20; // about 5 seconds of frames
const NO_CAMERA = 'Camera not available — upload a photo instead.';

function el(tag, props = {}, ...children) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
}

function describeBytes(b64) {
  const bytes = fromBase64(b64);
  try {
    return { text: new TextDecoder('utf-8', { fatal: true }).decode(bytes) };
  } catch {
    return { text: `${bytes.length} bytes (not UTF-8 text)` };
  }
}

function reportView(r) {
  const card = el('article', { className: 'found' });
  const meta = `${r.kind === 'image' ? 'Image' : 'Bytes'} · version ${r.version} · level ${r.ecc} · ${r.corrected} corrected · ${r.erasures} erased · ${r.ms.toFixed(0)} ms`;
  card.append(el('p', { className: 'meta', textContent: meta }));
  if (r.image) {
    const c = el('canvas', { className: 'pixel', ariaLabel: 'Decoded image' });
    drawRgb(c, r.image.w, r.image.h, r.image.data_b64);
    card.append(c);
  } else if (r.bytes_b64 != null) {
    card.append(el('pre', { textContent: describeBytes(r.bytes_b64).text }));
  }
  card.append(el('p', { className: 'hash', textContent: `SHA-256 ${r.payload_sha256}` }));
  return card;
}

export function mountScanner(root, { decodeFrame, decodeFiles }) {
  const files = el('input', { type: 'file', accept: 'image/*', multiple: true });
  const status = el('p', { className: 'status', role: 'status' });
  const results = el('div', { className: 'results' });

  const startBtn = el('button', { type: 'button', textContent: 'Start camera' });
  const stopBtn = el('button', { type: 'button', textContent: 'Stop camera', disabled: true });
  const video = el('video', { muted: true, playsInline: true, hidden: true, ariaLabel: 'Camera preview' });
  const camStatus = el('p', { className: 'status', role: 'status' });

  root.append(
    el('div', { className: 'card' },
      el('h2', {}, 'Upload photos'),
      el('label', { className: 'field' }, el('span', {}, 'Photos of codes'), files),
      status),
    el('div', { className: 'card' },
      el('h2', {}, 'Camera'),
      el('div', { className: 'row' }, startBtn, stopBtn),
      video,
      camStatus),
    el('div', { className: 'card' }, el('h2', {}, 'Codes found'), results),
  );

  function showResults(reports, source) {
    if (reports.length === 0) {
      results.replaceChildren();
      status.textContent = `No code found in ${source}.`;
      return;
    }
    results.replaceChildren(...reports.map(reportView));
    status.textContent = `${reports.length} code(s) found in ${source}.`;
  }

  files.addEventListener('change', async () => {
    if (files.files.length === 0) return;
    status.textContent = 'Decoding…';
    try {
      showResults(await decodeFiles([...files.files]), files.files.length === 1 ? 'the photo' : 'the photos');
    } catch (e) {
      status.textContent = `Error: ${e.message}`;
    }
  });

  let stream = null;
  let timer = 0;
  let busy = false;
  let misses = 0;

  function stop() {
    clearInterval(timer);
    stream?.getTracks().forEach((t) => t.stop());
    stream = null;
    video.hidden = true;
    startBtn.disabled = false;
    stopBtn.disabled = true;
  }

  async function grab() {
    if (busy || !video.videoWidth) return;
    busy = true;
    try {
      const c = el('canvas', { width: video.videoWidth, height: video.videoHeight });
      c.getContext('2d').drawImage(video, 0, 0);
      const blob = await new Promise((r) => c.toBlob(r, 'image/jpeg', 0.92));
      const reports = await decodeFrame(blob);
      if (reports.length > 0 && stream) {
        stop();
        camStatus.textContent = 'Code found.';
        showResults(reports, 'the camera frame');
      } else if (stream && ++misses === MISSES_BEFORE_HINT) {
        camStatus.textContent = 'No code found yet. Hold the code still and closer, or upload a photo instead.';
      }
    } catch (e) {
      camStatus.textContent = `Error: ${e.message}`;
    } finally {
      busy = false;
    }
  }

  startBtn.addEventListener('click', async () => {
    if (!navigator.mediaDevices?.getUserMedia) {
      camStatus.textContent = NO_CAMERA;
      return;
    }
    startBtn.disabled = true; // before the await, so a second click can't open a second stream
    try {
      stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment', width: { ideal: 1920 } } });
      video.srcObject = stream;
      video.hidden = false;
      await video.play();
    } catch {
      stop();
      camStatus.textContent = NO_CAMERA;
      return;
    }
    stopBtn.disabled = false;
    misses = 0;
    camStatus.textContent = 'Point the camera at a code…';
    timer = setInterval(grab, 250); // about 4 frames a second
  });
  stopBtn.addEventListener('click', () => {
    stop();
    camStatus.textContent = '';
  });
}

// Vendored from IDH-SMC idh-wasm/web/shared/lab.js at commit f0a8873; change it there, then copy it here.
// The robustness lab: encode something, photograph it with simulated damage,
// decode it, and check the result bit for bit. Works with any backend that
// implements the interface in README.md.
import { drawGray, fileToRgb, toBase64 } from './image.js';

const FIELDS = [
  // [name, label, min, max, step, default]
  ['tilt_deg', 'Tilt (degrees)', 0, 80, 1, 0],
  ['rotate_deg', 'Rotation (degrees)', -360, 360, 1, 0],
  ['px_per_module', 'Pixels per module', 1, 20, 0.5, 6],
  ['blur_sigma', 'Blur (sigma, px)', 0, 10, 0.1, 0],
  ['noise_sigma', 'Noise (gray levels)', 0, 100, 1, 0],
  ['salt_pepper', 'Salt and pepper (0–1)', 0, 1, 0.01, 0],
  ['gradient', 'Light fall-off (0–1)', 0, 1, 0.05, 0],
  ['occlusion', 'Covered area (0–1)', 0, 1, 0.01, 0],
  ['radial_k1', 'Lens distortion (k1)', -0.5, 0.5, 0.01, 0],
  ['jpeg_quality', 'JPEG quality (1–100, blank: none)', 1, 100, 1, ''],
];

const SWEEPABLE = ['tilt_deg', 'occlusion', 'blur_sigma', 'noise_sigma', 'gradient', 'jpeg_quality', 'px_per_module'];

function el(tag, props = {}, ...children) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
}

function field(label, input) {
  return el('label', { className: 'field' }, el('span', {}, label), input);
}

const whole = (v, min) => Math.max(min, Math.trunc(Number(v)) || min);

export function mountLab(root, backend) {
  const { caps } = backend;
  const capText = caps.maxTotalTrials
    ? `At most ${caps.maxTotalTrials} trials in total, shared between the points.`
    : `Trials per point are capped at ${caps.maxTrials}, or ${caps.maxTrialsHighVersion} for versions 65 and up.`;
  const text = el('textarea', { rows: 3, value: 'Water point B-12: 2,000 L, chlorinated 08:00' });
  const file = el('input', { type: 'file', accept: 'image/*' });
  const side = el('select', {}, ...[32, 48, 64, 96].map((s) => el('option', { value: s, textContent: `${s} px`, selected: s === 64 })));
  const kind = el('select', {}, el('option', { value: 'text', textContent: 'Text' }), el('option', { value: 'image', textContent: 'Image' }));
  const version = el('input', { type: 'number', min: 1, max: 80, placeholder: 'auto', value: caps.defaultVersion });
  const ecc = el('select', {}, ...[['L', 'Low (10 %)'], ['M', 'Medium (25 %)'], ['Q', 'Quartile (40 %)'], ['H', 'High (60 %)']].map(([v, t]) => el('option', { value: v, textContent: t, selected: v === 'Q' })));
  const seed = el('input', { type: 'number', min: 0, value: 1 });
  const inputs = Object.fromEntries(
    FIELDS.map(([name, , min, max, step, def]) => [name, el('input', { type: 'number', min, max, step, value: def })]),
  );

  const run = el('button', { type: 'button', textContent: 'Run' });
  const status = el('p', { className: 'status', role: 'status' });
  const codeCanvas = el('canvas', { className: 'pixel', width: 0, height: 0, ariaLabel: 'Encoded code' });
  const photoCanvas = el('canvas', { width: 0, height: 0, ariaLabel: 'Simulated photo' });
  const report = el('dl', { className: 'report' });

  const param = el('select', {}, ...SWEEPABLE.map((p) => el('option', { value: p, textContent: p, selected: p === 'occlusion' })));
  const from = el('input', { type: 'number', step: 'any', value: 0 });
  const to = el('input', { type: 'number', step: 'any', value: 0.3 });
  const steps = el('input', { type: 'number', min: 2, max: 20, value: 7 });
  const trials = el('input', { type: 'number', min: 1, max: caps.maxTrials, value: 10 });
  const sweepBtn = el('button', { type: 'button', textContent: 'Run sweep' });
  const cancel = el('button', { type: 'button', textContent: 'Cancel', disabled: true });
  const progress = el('progress', { max: 1, value: 0, ariaLabel: 'Sweep progress' });
  const sweepStatus = el('p', { className: 'status', role: 'status' });
  const chart = el('div', { className: 'chart' });

  const imageFields = el('div', { className: 'row', hidden: true }, field('Image file', file), field('Longest side', side));
  kind.addEventListener('change', () => {
    imageFields.hidden = kind.value !== 'image';
    text.closest('.field').hidden = kind.value === 'image';
  });

  root.append(
    el('div', { className: 'card' },
      el('h2', {}, 'Input'),
      el('div', { className: 'row' }, field('Content', kind), field('Version (1–80)', version), field('Error correction', ecc), field('Seed', seed)),
      field('Text', text),
      imageFields,
      el('h2', {}, 'Damage'),
      el('div', { className: 'grid' }, ...FIELDS.map(([name, label]) => field(label, inputs[name]))),
      el('div', { className: 'row' }, run),
      status),
    el('div', { className: 'card' },
      el('h2', {}, 'Result'),
      el('div', { className: 'pictures' }, el('figure', {}, codeCanvas, el('figcaption', {}, 'Code')), el('figure', {}, photoCanvas, el('figcaption', {}, 'Simulated photo'))),
      report),
    el('div', { className: 'card' },
      el('h2', {}, 'Sweep'),
      el('p', { className: 'hint', textContent: `Runs the settings above over a range of one damage value. ${capText}` }),
      el('div', { className: 'row' }, field('Parameter', param), field('From', from), field('To', to), field('Steps', steps), field('Trials per point', trials)),
      el('div', { className: 'row' }, sweepBtn, cancel, progress),
      sweepStatus,
      chart),
  );

  async function params() {
    let input;
    if (kind.value === 'image') {
      if (!file.files[0]) throw new Error('Choose an image file first.');
      input = { rgb: await fileToRgb(file.files[0], Number(side.value)) };
    } else {
      input = { bytes_b64: toBase64(new TextEncoder().encode(text.value)) };
    }
    const distortion = {};
    for (const [name] of FIELDS) {
      const v = inputs[name].value;
      if (v !== '') distortion[name] = Number(v);
    }
    return {
      input,
      version: version.value === '' ? null : whole(version.value, 1),
      ecc: ecc.value,
      distortion,
      seed: whole(seed.value, 0),
    };
  }

  function show(r) {
    const verdict = r.bit_exact ? 'bit-exact ✓' : r.output_sha256 ? 'decoded, but differs ✗' : 'not decoded ✗';
    const rows = [
      ['Result', verdict],
      ['Input SHA-256', r.input_sha256],
      ['Output SHA-256', r.output_sha256 ?? '—'],
      ['Version / level', `${r.version} / ${r.ecc}`],
      ['Corrected symbols', r.corrected],
      ['Erasures', r.erasures],
      ['Encode / simulate / decode', `${r.timings_ms.encode.toFixed(1)} / ${r.timings_ms.simulate.toFixed(1)} / ${r.timings_ms.decode.toFixed(1)} ms`],
    ];
    report.replaceChildren(...rows.flatMap(([k, v]) => [el('dt', { textContent: k }), el('dd', { textContent: String(v) })]));
    report.dataset.ok = r.bit_exact;
    drawGray(photoCanvas, r.photo.width, r.photo.height, r.photo.gray_b64);
  }

  run.addEventListener('click', async () => {
    run.disabled = true;
    status.textContent = 'Running…';
    try {
      const p = await params();
      const code = await backend.encode(p.input, p.version, p.ecc);
      drawGray(codeCanvas, code.image.width, code.image.height, code.image.gray_b64);
      show(await backend.run(p));
      status.textContent = '';
    } catch (e) {
      status.textContent = e.name === 'AbortError' ? 'Cancelled.' : `Error: ${e.message}`;
    } finally {
      run.disabled = false;
    }
  });

  let controller = null;
  sweepBtn.addEventListener('click', async () => {
    controller = new AbortController();
    sweepBtn.disabled = true;
    cancel.disabled = false;
    progress.value = 0;
    sweepStatus.textContent = 'Sweeping…';
    const shown = [];
    try {
      const p = await params();
      const n = Math.min(whole(trials.value, 1), caps.maxTrials);
      const r = await backend.sweep(p, param.value, [Number(from.value), Number(to.value)], whole(steps.value, 1), n,
        (pr) => {
          progress.value = pr.done / pr.total;
          shown.push(pr.point);
          drawChart(chart, shown, param.value);
        },
        controller.signal);
      drawChart(chart, r.points, param.value);
      const total = r.points.reduce((s, q) => s + q.trials, 0);
      sweepStatus.textContent = r.cancelled
        ? `Cancelled after ${r.points.length} point(s).`
        : `Done: ${r.points.length} points, ${total} trials (${r.points[0]?.trials ?? 0} per point).`;
    } catch (e) {
      sweepStatus.textContent = `Error: ${e.message}`;
    } finally {
      sweepBtn.disabled = false;
      cancel.disabled = true;
    }
  });
  cancel.addEventListener('click', () => controller?.abort());
}

/** Success rate against the swept value, as an inline SVG line chart. */
function drawChart(root, points, param) {
  if (points.length === 0) {
    root.replaceChildren();
    return;
  }
  const W = 480, H = 220, L = 44, B = 32, T = 10, R = 12;
  const xs = points.map((p) => p.x);
  const [lo, hi] = [Math.min(...xs), Math.max(...xs)];
  const sx = (x) => L + (hi === lo ? 0.5 : (x - lo) / (hi - lo)) * (W - L - R);
  const sy = (r) => T + (1 - r) * (H - T - B);
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', `0 0 ${W} ${H}`);
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', `Bit-exact decodes by ${param}: ` + points.map((p) => `${+p.x.toFixed(3)}: ${p.successes} of ${p.trials}`).join(', '));
  const add = (tag, attrs, text) => {
    const e = document.createElementNS(ns, tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
    if (text !== undefined) e.textContent = text;
    svg.append(e);
  };
  for (const r of [0, 0.5, 1]) {
    add('line', { x1: L, x2: W - R, y1: sy(r), y2: sy(r), class: 'gridline' });
    add('text', { x: L - 6, y: sy(r) + 4, 'text-anchor': 'end' }, `${r * 100} %`);
  }
  add('text', { x: L, y: H - 8 }, String(+lo.toFixed(3)));
  add('text', { x: W - R, y: H - 8, 'text-anchor': 'end' }, String(+hi.toFixed(3)));
  add('text', { x: (L + W - R) / 2, y: H - 8, 'text-anchor': 'middle' }, param);
  add('polyline', { points: points.map((p) => `${sx(p.x)},${sy(p.successes / p.trials)}`).join(' '), class: 'series' });
  for (const p of points) add('circle', { cx: sx(p.x), cy: sy(p.successes / p.trials), r: 3.5, class: 'dot' });
  root.replaceChildren(svg);
}

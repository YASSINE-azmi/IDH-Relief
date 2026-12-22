// The Cards screen: fill in a record, optionally add an image, make the card.
import { download, post } from './api.js';

const $ = (id) => document.getElementById(id);
/** The bits of a household's needs, lowest first. */
export const NEEDS = ['Water', 'Food', 'Medicine', 'Insulin', 'Dialysis', 'Oxygen', 'Baby supplies', 'Shelter', 'Mobility aid', 'Other'];
const num = (id) => ($(id).value === '' ? null : Number($(id).value));
const text = (id) => $(id).value.trim();

function base64(bytes) {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

function personRecord() {
  const triage = $('p-triage').value;
  return {
    Person: {
      name: text('p-name'),
      age: num('p-age'),
      group: $('p-group').value,
      sex: text('p-sex') || null,
      blood_type: text('p-blood') || null,
      allergies: text('p-allergies'),
      conditions: text('p-conditions'),
      medications: text('p-medications'),
      triage: triage ? { category: triage, at_min: 0, note: text('p-triage-note') } : null,
      relative_phone: text('p-phone'),
      note: text('c-note'),
    },
  };
}

function householdRecord() {
  const members = $('h-members').value.split('\n').map((l) => l.trim()).filter(Boolean).map((l) => {
    const [name, age, group] = l.split(',').map((p) => p.trim());
    const g = ['Adult', 'Child', 'Elderly'].find((x) => x.toLowerCase() === (group ?? '').toLowerCase()) ?? 'Adult';
    return { name, age: age ? Number(age) : null, group: g, person_id: null };
  });
  const needs = [...document.querySelectorAll('#h-needs input')].reduce((acc, c, i) => acc | (c.checked ? 1 << i : 0), 0);
  const lat = num('h-lat');
  const lon = num('h-lon');
  if ((lat === null) !== (lon === null)) throw new Error('Enter both latitude and longitude, or neither.');
  return {
    Household: {
      location_hint: text('h-location'),
      gps: lat !== null && lon !== null ? [lat, lon] : null,
      members,
      injured: [num('h-minor') ?? 0, num('h-serious') ?? 0, num('h-critical') ?? 0],
      trapped: num('h-trapped') ?? 0,
      needs,
      contact_phone: text('h-phone'),
      note: text('c-note'),
    },
  };
}

export function mountCards() {
  $('h-needs').append(...NEEDS.map((n) => {
    const label = document.createElement('label');
    const box = Object.assign(document.createElement('input'), { type: 'checkbox' });
    label.append(box, ` ${n}`);
    return label;
  }));
  $('c-kind').addEventListener('change', () => {
    for (const [id, kind] of [['c-person', 'Person'], ['c-household', 'Household']]) {
      // Disabled too: an invalid value in a hidden field would block the form without a message.
      $(id).hidden = $(id).disabled = $('c-kind').value !== kind;
    }
  });

  let lastId = '';
  $('card-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    const status = $('c-status');
    const button = e.target.querySelector('button[type="submit"]');
    const file = $('c-image').files[0];
    // Base64 grows uploads by a third; the server accepts 16 MB.
    if (file && file.size > 12 * 1024 * 1024) {
      status.textContent = 'That image is over 12 MB: choose a smaller photo.';
      return;
    }
    button.disabled = true;
    status.textContent = 'Making the card…';
    try {
      const body = {
        tier: $('c-tier').value,
        record: $('c-kind').value === 'Person' ? personRecord() : householdRecord(),
        image_kind: $('c-image-kind').value,
        image_b64: file ? base64(new Uint8Array(await file.arrayBuffer())) : null,
      };
      const r = await post('/api/cards', body);
      lastId = r.short_id;
      $('c-id').textContent = r.short_id;
      $('c-preview').src = `data:image/png;base64,${r.preview_png_b64}`;
      $('c-info').textContent = `${r.tier} card, version ${r.version}` + (r.image_side ? `, image ${r.image_side} × ${r.image_side} px stored exactly.` : ', no image.');
      $('c-suggestion').textContent = {
        use_full_tier: "The image didn't fit a Standard card even at 48 px: try the Full tier, or make the card without it.",
        no_image: "The image didn't fit: shorten the notes or make the card without it.",
      }[r.suggestion] ?? '';
      $('c-result').hidden = false;
      status.textContent = '';
    } catch (err) {
      status.textContent = `Error: ${err.message}`;
    } finally {
      button.disabled = false;
    }
  });
  $('c-pdf').addEventListener('click', () => download(`/api/cards/${lastId}.pdf`, `${lastId}.pdf`).catch((err) => {
    $('c-status').textContent = `Error: ${err.message}`;
  }));
}

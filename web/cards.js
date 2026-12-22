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

/** The group when none was chosen. */
const groupByAge = (age) => (age !== null && age < 18 ? 'Child' : 'Adult');

function personRecord() {
  const triage = $('p-triage').value;
  if (!triage && text('p-triage-note')) throw new Error('Choose a triage category for the triage note, or move the text to Note.');
  return {
    Person: {
      name: text('p-name'),
      age: num('p-age'),
      group: $('p-group').value || groupByAge(num('p-age')),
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

/** Adds an empty member row and puts the cursor in its name. */
function addMember() {
  const row = $('h-member').content.firstElementChild.cloneNode(true);
  row.querySelector('button').addEventListener('click', () => {
    row.remove();
    $('h-add-member').focus();
  });
  $('h-members').append(row);
  row.querySelector('input').focus();
}

/** The members, one per row. The browser has checked the fields. */
function members() {
  return [...$('h-members').children].map((row) => {
    const [name, age, group] = [...row.querySelectorAll('input, select')].map((f) => f.value.trim());
    const years = age === '' ? null : Number(age);
    return { name, age: years, group: group || groupByAge(years), person_id: null };
  });
}

function householdRecord() {
  const needs = [...document.querySelectorAll('#h-needs input')].reduce((acc, c, i) => acc | (c.checked ? 1 << i : 0), 0);
  const lat = num('h-lat');
  const lon = num('h-lon');
  if ((lat === null) !== (lon === null)) throw new Error('Enter both latitude and longitude, or neither.');
  return {
    Household: {
      location_hint: text('h-location'),
      gps: lat !== null && lon !== null ? [lat, lon] : null,
      members: members(),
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
  $('h-add-member').addEventListener('click', addMember);

  // While a card fails, the last one's PDF must not be taken for it.
  const hideLast = () => { $('c-result').hidden = true; };
  $('card-form').addEventListener('invalid', hideLast, true);

  let lastId = '';
  $('card-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    hideLast();
    const status = $('c-status');
    const button = e.target.querySelector('button[type="submit"]');
    const file = $('c-image').files[0];
    // Base64 grows uploads by a third; the server accepts 17 MB.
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
      $('c-info').textContent = `${r.tier} card, version ${r.version}` + (r.image_side ? `, image ${r.image_side} × ${r.image_side} px stored exactly.` : ', no image.')
        + (body.record.Household?.members.length ? ` Members: ${body.record.Household.members.map((m) => `${m.name} (${m.age ?? 'age unknown'}, ${m.group})`).join('; ')}.` : '');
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

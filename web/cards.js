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

const GROUPS = ['Adult', 'Child', 'Elderly'];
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

/**
 * A member from a line `name, age, group`, where age and group may be left
 * out. Anything else is an error: a guess would be sealed on the card unseen.
 */
function member(line) {
  const fail = (why) => { throw new Error(`Members, line “${line}”: ${why}`); };
  const [name, ...rest] = line.split(',').map((p) => p.trim());
  if (!name) fail('the name is missing (write Unknown if you don\'t know it).');
  if (rest.length > 2) fail('use at most two commas: name, age, group.');
  const groupOf = (s) => GROUPS.find((g) => g.toLowerCase() === s.toLowerCase());
  // `Leila, Child`: the age may be left out without its comma.
  const [age, group] = rest.length === 1 && groupOf(rest[0]) ? ['', rest[0]] : [rest[0] ?? '', rest[1] ?? ''];
  if (age && !(/^\d{1,3}$/.test(age) && Number(age) <= 130)) fail(`the age “${age}” must be a whole number of years, up to 130.`);
  if (group && !groupOf(group)) fail(`the group “${group}” must be Adult, Child or Elderly.`);
  const years = age ? Number(age) : null;
  return { name, age: years, group: groupOf(group) ?? groupByAge(years), person_id: null };
}

function householdRecord() {
  const members = $('h-members').value.split('\n').map((l) => l.trim()).filter(Boolean).map(member);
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

// The feedback panel: kind, text, an optional program CID (off until ticked), and a clear line on how it will be signed.
// Opened from the footer's "feedback" link. Built with DOM calls only.

import { h } from './util.js';
import { describeError } from './errors.js';
import { localKeyInfo, signEd25519 } from './auth.js';
import { KINDS, KIND_LABEL, MAX_TEXT, buildFeedback, problem, textLength, attestLine, confirmation } from './feedback-model.js';

export function feedbackBody(panels) {
  const app = panels.app;
  const id = () => ({ user: app.user || null, localKey: localKeyInfo() });
  const out = [h('p', { class: 'note' }, 'Tell us what is broken or what you would like. Anyone can send feedback. It is read by the site owner only and kept for a year.')];
  const kind = h('select', { id: 'fb-kind', 'aria-label': 'What kind of feedback' }, ...KINDS.map((k) => h('option', { value: k }, KIND_LABEL[k])));
  const text = h('textarea', { id: 'fb-text', rows: '7', maxlength: String(MAX_TEXT * 2), placeholder: 'What happened, or what do you want?', 'aria-label': 'Your feedback' });
  const count = h('span', { class: 'note', id: 'fb-count' }, `0 / ${MAX_TEXT}`);
  const cidBox = h('input', { type: 'checkbox', id: 'fb-cid' });
  const status = h('div', { role: 'status', id: 'fb-status', class: 'note' });
  const how = h('p', { class: 'note', id: 'fb-how' }, attestLine(id()));
  const send = h('button', { type: 'button', class: 'tb primary', id: 'fb-send' }, 'Send feedback');
  const refresh = () => { const n = textLength(text.value); count.textContent = `${n} / ${MAX_TEXT}`; how.textContent = attestLine(id()); };
  text.addEventListener('input', refresh);
  send.addEventListener('click', async () => {
    const f = { kind: kind.value, text: text.value };
    const bad = problem(f);
    if (bad) { status.replaceChildren(bad); return; }
    if (app.cid && cidBox.checked) f.cid = app.cid;
    f.page = location.pathname.slice(0, 200);
    f.app_version = (app.info && app.info.version ? String(app.info.version) : '').slice(0, 40) || undefined;
    send.disabled = true;
    status.replaceChildren('Sending…');
    try {
      const { body } = await buildFeedback(f, { ...id(), sign: signEd25519 });
      const r = await app.api.feedback(body);
      status.replaceChildren(confirmation(r));
      text.value = '';
      cidBox.checked = false;
      refresh();
    } catch (e) {
      const d = describeError(e);
      status.replaceChildren(h('div', { class: 'err' }, d.title));
    } finally {
      send.disabled = false;
    }
  });
  out.push(h('label', {}, 'Kind ', kind), h('label', {}, text), count);
  if (app.cid) out.push(h('label', { class: 'note fb-cid' }, cidBox, h('span', {}, 'Include the program I am looking at (its CID ', h('code', {}, app.cid.slice(0, 12) + '…'), ')')));
  out.push(h('p', { class: 'note' }, 'Sent: your message, its kind, this page\'s address and the app version. Nothing about your device, and no IP address is stored.'), how, send, status,
    h('p', { class: 'note' }, h('a', { href: '/privacy#feedback', class: 'link', target: '_blank', rel: 'noopener' }, 'Privacy: what is kept')));
  return out;
}

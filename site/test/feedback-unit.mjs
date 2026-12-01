// Feedback's page side (site/web/js/feedback-model.js): the text that is signed, who signs, what is sent when nobody can.
// node --test site/test/feedback-unit.mjs

import test from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { cleanText, textLength, feedbackMessage, problem, buildFeedback, attestLine, confirmation, MAX_TEXT, KINDS } from '../web/js/feedback-model.js';

const hex = (u8) => Buffer.from(u8).toString('hex');
function edKey() {
  const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519');
  const raw = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32);
  const sign = async (message) => ({ type: 'ed25519', address: hex(raw), signature: hex(crypto.sign(null, Buffer.from(message), privateKey)) });
  return { address: hex(raw), sign, publicKey };
}

test('the text is cleaned as the server cleans it', () => {
  assert.equal(cleanText('  a\r\nb\u0007c\t d \n'), 'a\nbc\t d');
  assert.equal(cleanText(null), '');
  assert.equal(textLength('😀😀'), 2, 'code points, as the server counts');
});

test('the signed message is five fixed lines and binds the kind, the cid, the time and the text', async () => {
  const m = await feedbackMessage({ kind: 'bug', cid: undefined, ts: 5, text: 'hi' });
  const sha = crypto.createHash('sha256').update('hi').digest('hex');
  assert.equal(m, `beatscript.app feedback v1\nkind: bug\ncid: -\nts: 5\ntext-sha256: ${sha}`);
  assert.notEqual(await feedbackMessage({ kind: 'bug', cid: 'zQ', ts: 5, text: 'hi' }), m);
});

test('problems are said before anything is sent', () => {
  assert.match(problem({ kind: 'x', text: 'a' }), /kind/);
  assert.match(problem({ kind: 'bug', text: '  ' }), /Write something/);
  assert.match(problem({ kind: 'bug', text: 'a'.repeat(MAX_TEXT + 3) }), /3 characters over/);
  assert.equal(problem({ kind: KINDS[0], text: 'ok' }), null);
});

test('a browser key signs automatically and the signature verifies over the message', async () => {
  const k = edKey();
  const { body, how, keyId } = await buildFeedback({ kind: 'bug', text: ' the kick clips ', cid: 'zCID' }, { user: null, localKey: k.address, sign: k.sign, now: () => 5_000_000 });
  assert.equal(how, 'signature');
  assert.equal(keyId, `ed25519:${k.address}`);
  assert.equal(body.text, 'the kick clips');
  assert.equal(body.sig.ts, 5000);
  const msg = await feedbackMessage({ kind: 'bug', cid: 'zCID', ts: 5000, text: 'the kick clips' });
  assert.ok(crypto.verify(null, Buffer.from(msg), k.publicKey, Buffer.from(body.sig.signature, 'hex')));
});

test('a signed-in account whose key is not here is attested by its session, not by a signature', async () => {
  const user = { id: 'eip155:0xabc', kind: 'eth', address: '0xabc' };
  const k = edKey();
  const r = await buildFeedback({ kind: 'other', text: 'hello' }, { user, localKey: k.address, sign: k.sign });
  assert.deepEqual([r.how, r.keyId, r.body.sig], ['session', 'eip155:0xabc', undefined]);
  // an ed25519 account but a different key in this browser: also the session
  const u2 = { id: `ed25519:${'ab'.repeat(32)}`, kind: 'ed25519', address: 'ab'.repeat(32) };
  assert.equal((await buildFeedback({ kind: 'other', text: 'x' }, { user: u2, localKey: k.address, sign: k.sign })).how, 'session');
});

test('with no identity it is sent unsigned and still sent', async () => {
  const r = await buildFeedback({ kind: 'request', text: 'a swing knob', page: '/', app_version: '1.2.3' }, {});
  assert.deepEqual([r.how, r.keyId, r.body.sig], ['none', null, undefined]);
  assert.deepEqual(r.body, { kind: 'request', text: 'a swing knob', client: 'web', page: '/', app_version: '1.2.3' });
});

test('a key that cannot sign falls back instead of failing the send', async () => {
  const r = await buildFeedback({ kind: 'bug', text: 'x' }, { localKey: 'ab'.repeat(32), sign: async () => { throw new Error('no key'); } });
  assert.equal(r.how, 'none');
  // a signer that answers with another key is not trusted
  const k = edKey();
  assert.equal((await buildFeedback({ kind: 'bug', text: 'x' }, { localKey: 'cd'.repeat(32), sign: k.sign })).how, 'none');
});

test('the lines the person reads say the truth', () => {
  assert.match(attestLine({}), /unsigned/);
  assert.match(attestLine({ localKey: 'ab'.repeat(32) }), /signed with it, with no extra step/);
  assert.match(attestLine({ user: { id: 'eip155:0xabc', kind: 'eth' } }), /counts as signed/);
  assert.match(confirmation({ ok: true, signed: false, id: 'fb_1' }), /unsigned.*fb_1/);
  assert.match(confirmation({ ok: true, signed: true, proof: 'signature', key_id: `ed25519:${'ab'.repeat(32)}`, id: 'fb_2' }), /signed with your key/);
});

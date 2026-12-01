// Feedback (docs/FEEDBACK.md): what is sent, and how it is signed. Pure: no DOM, no network, so it runs under node --test.
//
// Signing is optional and automatic. If this browser holds an identity (a key it made, or a signed-in account) the message
// is signed with no extra step; if not, it is sent unsigned. The server verifies a signature (a bad one is refused) and
// records `signed` and the key id; an unsigned message is accepted with tighter limits. The text signed is `feedbackMessage`,
// the same five lines the server rebuilds (crates/beatscript-serve/src/feedback.rs `message`).

export const KINDS = ['bug', 'request', 'other'];
export const KIND_LABEL = { bug: 'A bug', request: 'A request', other: 'Something else' };
export const MAX_TEXT = 4000;

/** The text as the server stores and signs it: CRLF as LF, control characters dropped (a newline and a tab kept), trimmed. */
export function cleanText(raw) {
  return String(raw ?? '').replace(/\r\n/g, '\n').replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/g, '').trim();
}

/** How many characters (code points) the cleaned text has: the server counts the same way. */
export const textLength = (raw) => [...cleanText(raw)].length;

export async function sha256Hex(text) {
  const d = await globalThis.crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

/** The five lines a key signs. `text` is the cleaned text. */
export async function feedbackMessage({ kind, cid, ts, text }) {
  return `beatscript.app feedback v1\nkind: ${kind}\ncid: ${cid || '-'}\nts: ${ts}\ntext-sha256: ${await sha256Hex(text)}`;
}

/** Why this cannot be sent yet, or null. */
export function problem({ kind, text }) {
  if (!KINDS.includes(kind)) return 'Pick what kind of feedback this is.';
  const n = textLength(text);
  if (n === 0) return 'Write something first.';
  if (n > MAX_TEXT) return `That is ${n - MAX_TEXT} characters over the ${MAX_TEXT} limit.`;
  return null;
}

/**
 * The request body, and how it is attested.
 *   fields: {kind, text, cid?, page?, app_version?, client?}; `cid` only when the person ticked the box
 *   id:     {user, localKey, sign}: the signed-in account (or null), this browser's key address (or null), and
 *           `sign(message)` -> {type, address, signature} (the browser key's signer)
 * Returns {body, how, keyId}: how is 'signature' (this browser's key signed it), 'session' (signed in, nothing signed it: the
 * server knows the account from the cookie) or 'none'.
 */
export async function buildFeedback(fields, { user = null, localKey = null, sign = null, now = () => Date.now() } = {}) {
  const text = cleanText(fields.text);
  const body = { kind: fields.kind, text, client: fields.client || 'web' };
  for (const k of ['cid', 'page', 'app_version']) if (fields[k]) body[k] = fields[k];
  // the key this browser holds, when it is the account's (or there is no account): signed with no prompt. A wallet account
  // is not asked to sign every note: the session cookie says who it is.
  const keyOk = !!(localKey && sign && (!user || (user.kind === 'ed25519' && user.address === localKey)));
  if (keyOk) {
    const ts = Math.floor(now() / 1000);
    try {
      const s = await sign(await feedbackMessage({ kind: body.kind, cid: body.cid, ts, text }));
      if (s && s.address === localKey) {
        body.sig = { type: s.type, address: s.address, signature: s.signature, ts };
        return { body, how: 'signature', keyId: `ed25519:${s.address}` };
      }
    } catch { /* no key to sign with: fall through to the session, or none */ }
  }
  if (user) return { body, how: 'session', keyId: user.id };
  return { body, how: 'none', keyId: null };
}

/** One line telling the person how this will go, before they send. */
export function attestLine({ user = null, localKey = null } = {}) {
  if (user && user.kind === 'ed25519' && localKey === user.address) return `Signed in: this will be signed with your key (${shortKey(user.id)}). No extra step.`;
  if (user) return `Signed in as ${shortKey(user.id)}: your account is attached, so this counts as signed.`;
  if (localKey) return `This browser has a key (${shortKey(`ed25519:${localKey}`)}): this will be signed with it, with no extra step.`;
  return 'Not signed in: this will be sent unsigned (no key attached), at up to 3 a hour. Signing in attaches your key.';
}

export const shortKey = (id) => (id && id.length > 20 ? `${id.slice(0, 14)}…${id.slice(-4)}` : id || '');

/** What the server answered, as a sentence. */
export function confirmation(r) {
  if (!r || !r.ok) return 'Sent.';
  const how = r.signed ? (r.proof === 'signature' ? `signed with your key (${shortKey(r.key_id)})` : `signed in as ${shortKey(r.key_id)}`) : 'unsigned';
  return `Thank you. Your feedback was received, ${how}. Reference ${r.id}.`;
}

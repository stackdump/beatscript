// What an assistant did, said to the listener: the one-line `note` an MCP tool (eval, load, stop, queue add and skip)
// puts on the session event. The page shows it as a flash at the top (auto-dismissed after NOTE_SHOW_MS, tapped away,
// at most NOTE_STACK at once: a fourth pushes the oldest out) and keeps the last NOTE_HISTORY in the MCP panel.
//
// The note is someone else's text: it is cleaned (control and invisible characters dropped, one line, at most NOTE_MAX
// characters) and only ever becomes a text node (renderNote), never markup.

import { cleanName } from './util.js';

export const NOTE_MAX = 280;
export const NOTE_SHOW_MS = 6000;
export const NOTE_STACK = 3;
export const NOTE_HISTORY = 20;

/** The event's note made safe to show: one line, at most NOTE_MAX characters; '' when there is none. */
export function cleanNote(v) {
  return typeof v === 'string' ? cleanName(v, NOTE_MAX) : '';
}

/** What a tool did, in a word, for the history list ("eval" -> "sent"). */
export function noteVerb(type) {
  return { eval: 'sent', load: 'loaded', stop: 'stopped', queue: 'queue', set: 'set' }[type] || String(type || '');
}

/**
 * The notes: the ones on screen (newest last, at most `stack`) and the history (newest first, at most `history`).
 * Pure: the page renders `shown` and calls dismiss when a note times out or is tapped.
 */
export class NoteFeed {
  constructor({ stack = NOTE_STACK, history = NOTE_HISTORY } = {}) {
    this.stack = stack;
    this.max = history;
    this.seq = 0;
    this.shown = [];
    this.history = [];
  }

  /** Add a note; answers {note, dropped}: the new note and the ones pushed off the screen to make room (null when it is empty). */
  push(text, type = '', at = Date.now()) {
    const t = cleanNote(text);
    if (!t) return null;
    const note = { id: ++this.seq, text: t, type: String(type || ''), at };
    this.shown.push(note);
    const dropped = this.shown.length > this.stack ? this.shown.splice(0, this.shown.length - this.stack) : [];
    this.history.unshift(note);
    if (this.history.length > this.max) this.history.length = this.max;
    return { note, dropped };
  }

  /** Take a note off the screen (it stays in the history). True when it was showing. */
  dismiss(id) {
    const i = this.shown.findIndex((n) => n.id === id);
    if (i < 0) return false;
    this.shown.splice(i, 1);
    return true;
  }
}

/**
 * One note as an element: a button-like box holding the text as a text node (so `<b>` stays the characters `<b>`), for
 * `doc` (the page's document; a test passes a fake). Tapping or Enter/Space calls onDismiss.
 */
export function renderNote(doc, note, onDismiss) {
  const el = doc.createElement('div');
  el.className = 'mcp-note';
  el.setAttribute('role', 'status');
  el.setAttribute('tabindex', '0');
  el.setAttribute('title', 'From your assistant (MCP). Tap to dismiss.');
  const who = doc.createElement('span');
  who.className = 'mcp-note-who';
  who.appendChild(doc.createTextNode('MCP'));
  const text = doc.createElement('span');
  text.className = 'mcp-note-text';
  text.appendChild(doc.createTextNode(cleanNote(note.text)));
  el.appendChild(who);
  el.appendChild(text);
  if (onDismiss) {
    el.addEventListener('click', () => onDismiss(note.id));
    el.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ' || e.key === 'Escape') onDismiss(note.id); });
  }
  return el;
}

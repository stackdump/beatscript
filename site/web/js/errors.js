// Words for errors: the API's {error:{code,message,retry_after,details}} shape, and the checker's
// diagnostics (line:col, message, expected, did-you-mean), and which of them are problems (severityKind). Pure, so the tests
// can pin the wording.

import { parseHelp } from './suggest.js';

export class ApiError extends Error {
  constructor({ status = 0, code = 'error', message = '', retryAfter = 0, details = null } = {}) {
    super(message || code);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.retryAfter = retryAfter;
    this.details = details;
  }
}

/** Build an ApiError from a response body (already parsed, or null) and its status. */
export function apiErrorFrom(status, body, retryAfterHeader) {
  const e = body && typeof body === 'object' && body.error && typeof body.error === 'object' ? body.error : {};
  const ra = Number(e.retry_after || retryAfterHeader || 0) || 0;
  const details = e.details || (body && (body.attempts || body.diagnostics) ? { attempts: body.attempts, diagnostics: body.diagnostics } : null);
  return new ApiError({ status, code: e.code || (status === 401 ? 'auth_required' : status === 429 ? 'rate_limited' : `http_${status}`), message: e.message || '', retryAfter: ra, details });
}

/** One diagnostic as a line: "3:14 error: expected ...". */
export function diagLine(d) {
  return `${d.line}:${d.col} ${d.severity || 'error'}: ${d.message}`;
}

/** The extra lines a diagnostic carries: what was expected, what was found, the help. */
export function diagDetails(d) {
  const out = [];
  if (d.expected && d.expected.length) out.push(`expected: ${d.expected.join(', ')}`);
  if (d.found) out.push(`found: ${d.found}`);
  if (d.help) out.push(helpLine(d.help));
  return out;
}

/**
 * A diagnostic's help as a line of its own: `did you mean` only where it is a replacement (it says so itself, or it is the word
 * or words the page offers to put there: suggest.js), else `help`, for advice, a template to copy or what plays the line.
 */
export function helpLine(help) {
  if (/^did you mean/i.test(help)) return help;
  return `${parseHelp(help).length ? 'did you mean' : 'help'}: ${help}`;
}

/** A diagnostic's message, with how often it is there and in which sections when it stands for several (collapse). */
export function diagMessage(d) {
  if (!(d.count > 1)) return d.message;
  const s = d.sections || [];
  const names = s.length > 1 ? `${s.slice(0, -1).join(', ')} and ${s[s.length - 1]}` : s[0];
  return `${d.message} (${d.count} times${s.length ? `, in section${s.length === 1 ? '' : 's'} ${names}` : ''})`;
}

/**
 * A check's report with the same finding at the same place listed once: {..., count, sections} (the sections the checker named,
 * in order), and the report's counts to match. A template that writes a line in two sections has both its warnings at the
 * template: one thing to read, and one to fix. The report itself when nothing is there twice.
 */
export function collapse(report) {
  const ds = report && report.diagnostics;
  if (!Array.isArray(ds)) return report;
  const by = new Map();
  for (const d of ds) {
    const key = JSON.stringify([severityKind(d.severity), d.line, d.col, d.end_col, d.message, d.help, d.expected, d.found]);
    const g = by.get(key);
    if (g) g.push(d);
    else by.set(key, [d]);
  }
  if (by.size === ds.length) return report;
  const diagnostics = [...by.values()].map((g) => (g.length === 1 ? g[0] : { ...g[0], count: g.length, sections: [...new Set(g.map((d) => d.section).filter(Boolean))] }));
  return { ...report, diagnostics, ...countKinds(diagnostics) };
}

/** The severities that are notes, not problems: what the check (or the generator, or the genre's conventions) noticed with
 *  nothing wrong, such as the generator's `e(4,16): the ontology's kick rhythm of ...`. */
const INFO_SEVERITIES = new Set(['info', 'information', 'note', 'hint', 'style']);

/**
 * What a diagnostic's severity is to the page: 'error' | 'warning' | 'info'. Info (info, note, hint, style) is shown in the
 * list in its own colour, never counted as a problem and never makes the dot red; only errors and warnings are problems. A
 * severity the page does not know, or none, is an error, as it always was.
 */
export function severityKind(severity) {
  const s = String(severity || 'error').toLowerCase();
  if (s === 'warning' || s === 'warn') return 'warning';
  return INFO_SEVERITIES.has(s) ? 'info' : 'error';
}

/** Whether a diagnostic is a problem (an error or a warning), not a note. */
export function isProblem(d) {
  return severityKind(d && d.severity) !== 'info';
}

/** A list of diagnostics counted by kind: {errors, warnings, infos}. */
export function countKinds(diagnostics) {
  const n = { errors: 0, warnings: 0, infos: 0 };
  for (const d of diagnostics || []) n[`${severityKind(d && d.severity)}s`]++;
  return n;
}

/**
 * The problems strip and the transport's badge for a check report and the lines the engine skipped (`notes`, each a problem):
 * {count, label, dot}. `label` is '' at 0 (the count is hidden), else `1 problem`, `3 problems`; `dot` is the dot's class,
 * 'error' for any error, 'warn' for warnings or skipped lines, '' (the plain dot) for none or notes only.
 */
export function problemBadge(report, notes = 0) {
  const k = countKinds(report && report.diagnostics);
  const count = k.errors + k.warnings + (notes | 0);
  return { count, label: count ? `${count} problem${count === 1 ? '' : 's'}` : '', dot: k.errors ? 'error' : count ? 'warn' : '' };
}

/** "2 errors, 1 warning" / "no problems". */
export function summary(report) {
  if (!report) return '';
  const k = countKinds(report.diagnostics);
  const e = report.errors ?? k.errors;
  const w = report.warnings ?? k.warnings;
  if (!e && !w) return 'no problems';
  const parts = [];
  if (e) parts.push(`${e} error${e === 1 ? '' : 's'}`);
  if (w) parts.push(`${w} warning${w === 1 ? '' : 's'}`);
  return parts.join(', ');
}

/**
 * What to show for an error: {title, lines[], kind, link?}. `lines` is more detail when there is any; `link` ({href, label}) is
 * where the person can do something about it.
 */
export function describeError(err) {
  const e = err instanceof ApiError ? err : new ApiError({ code: 'network', message: err && err.message ? err.message : String(err) });
  const lines = [];
  switch (e.code) {
    case 'rate_limited':
      return { kind: 'warn', title: e.retryAfter ? `rate limited, try again in ${Math.ceil(e.retryAfter)} s` : 'rate limited, try again in a little while', lines };
    case 'busy':
      return { kind: 'warn', title: e.retryAfter ? `all render slots are busy, try again in ${Math.ceil(e.retryAfter)} s` : 'all render slots are busy, try again shortly', lines };
    case 'auth_required':
    case 'bad_signature':
    case 'challenge_stale':
      return { kind: 'warn', title: e.code === 'auth_required' ? 'signed-in only: sign in first' : e.message || 'sign-in failed, try again', lines };
    case 'confirm_email':
      return { kind: 'warn', title: 'Storing a program here needs a confirmed email address.', lines, link: { href: '/confirm-email', label: 'Add or confirm it' } };
    case 'mail_limit':
      return { kind: 'warn', title: 'This site has sent all the confirmation emails it sends in one day. Try again after midnight UTC.', lines };
    case 'publishing_unavailable':
      return { kind: 'warn', title: 'Nothing can be stored on this server for now: it cannot send confirmation emails. Playing and self-contained links work.', lines };
    case 'not_configured':
      return { kind: 'info', title: e.message && e.message !== e.code ? e.message : 'not available on this server', lines };
    case 'restricted':
      return { kind: 'error', title: 'this program uses private or restricted sounds and cannot be stored or streamed', lines };
    case 'cid_mismatch':
      return { kind: 'error', title: e.message || "refused: the CID is not that text's CID", lines };
    case 'not_found':
      return { kind: 'error', title: e.message || 'not found', lines };
    case 'network':
      return { kind: 'error', title: `cannot reach the server (${e.message})`, lines };
    default:
      return { kind: 'error', title: e.message || `error ${e.status || ''} ${e.code}`.trim(), lines };
  }
}

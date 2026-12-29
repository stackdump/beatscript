# Email confirmation

Nothing is stored at, or served from, a public address on beatscript.app unless the caller is signed in to an account with a confirmed email
address. This page is for whoever runs the server. The code is `crates/beatscript-serve/src/accounts.rs`; the paths it guards are in
[connector-directory/publish-audit.md](connector-directory/publish-audit.md).

## What the server needs

Without all of these, confirmation and publishing are closed for everyone, confirmed accounts included. Playing, checking and self-contained links
go on working. The server says at start which one is missing.

| setting | what it is |
|---|---|
| `BEATSCRIPT_EMAIL_KEYS` | `<id>:<64 hex digits>`, comma-separated, the current one first. Encrypts addresses (XChaCha20-Poly1305). |
| `BEATSCRIPT_EMAIL_MAC_KEY` | 64 hex digits, another key. The HMAC-SHA256 that counts emails and keys per address. |
| `BEATSCRIPT_RESEND_API_KEY` | Resend's API key ("Resend" below). Read from the environment only; there is no flag for it. |
| `BEATSCRIPT_MAIL_FROM` (`-mail-from`) | the sender, such as `BeatScript <confirm@mail.beatscript.app>`, on the domain verified at Resend |
| `BEATSCRIPT_MAIL_DAILY_CAP` (`-mail-daily-cap`) | optional: the most confirmation emails in one UTC day, 80 unless set |
| `-mail-command` (`BEATSCRIPT_MAIL_COMMAND`) | instead of Resend: a sendmail-style program that takes the message on its standard input, such as `/usr/bin/msmtp -t` |
| `-mail-outbox DIR` | development only: writes each message to a file. Refused unless `-public-url` is this machine. |

Make the two `EMAIL` keys once, on the server, each with `openssl rand -hex 32`. Put them, and Resend's key, in a file that only the service's user can read (mode 0600), outside
the data directory and outside every backup of it, and load it into the service's environment. (On pflow.dev that file is `~/.env-services/beatscript`.) Keep a copy somewhere else that is private, such as a
password manager. Never put them in the repository, a flag or a log.

- **Rotation**: put a new `id:key` in front in `BEATSCRIPT_EMAIL_KEYS` and keep the old one after it. New records use the first; old ones still open.
- **A lost encryption key**: accounts stay confirmed. Their owners see "Email confirmed" without the masked address.
- **A changed HMAC key**: accounts stay confirmed, but addresses confirmed before no longer count toward the limit of ten.

## What is kept

`<data>/accounts.json` (0600): for each account, when its address was confirmed, the encrypted address with its nonce and key id, and its HMAC. The
account's id is bound to the ciphertext, so a record copied to another account does not open. An unconfirmed address is deleted when its link expires
(30 minutes). The limits are constants in `accounts.rs`: 5 links an hour an account, 3 emails an hour an address, 10 links an hour
and 20 a day a network address, 10 keys an address. `<data>/mail-count.json` holds the day's number of emails and nothing else.

## Several keys on one account

An account can hold up to ten keys (`src/accounts/keys.rs`). The confirmed address, the right to publish, playlists, drafts and marks belong to the
account. MCP tokens, connected apps and paired phones belong to the key that made them, and act as its account. Stored programs name no owner, so linking
moves none of them.

**Linking** needs both keys. Two accounts that share an email address are not linked by it.

1. A signed-in key asks for a code (Account, or Mobile, which goes on to it when a phone has paired): a link to `/link-key` and its QR code. It works once, for 10 minutes, and is kept in memory only.
2. The other key signs in on that page, is shown what would move, and agrees.
3. The first key is shown the same and approves. Both sides send back a digest of what they were shown. If anything changed in between (a key, the
   address, the number of playlists, drafts or marks), the link is refused and starts again.

If both accounts have a confirmed address, the first key's stays and the other is deleted. A link is refused when the playlists, drafts and marks would
not all fit in one account, or when the address would then have more than ten keys. The limit of ten counts keys, over every account with that address.

**Removing** a key ends its sessions, open pages, MCP tokens, app connections and paired phones at once, and gives its place back. What it stored or
signed before stays as it is. The last key cannot be removed: that is deleting the account. A removed key can sign in again after a minute or two, as a
new, empty account. Its id and the time of removal are kept for seven days, as long as a session cookie made before the removal could last.

**There is no recovery.** An account whose only key is lost is lost. The site asks people to link a second key once their address is confirmed, and warns
for as long as there is one key.

**On disk.** An account is named by one of its keys. An account with one key and no name for it is stored as before linking, so there is no migration
to run. `accounts.json` becomes `"version": 2` with the first link, name or removal. After a link, or after the removal of the key that names the account,
files move to the new name. The move is recorded first, and a server that stopped halfway finishes it when it starts.

**Going back** to a server from before linking: it refuses a version 2 file, so publishing is closed there until the file is taken back. Stop the server,
then, with the two email keys in the environment:

```
beatscript-serve unlink-accounts --data <data>           # says what it would do
beatscript-serve unlink-accounts --data <data> --apply   # keeps the old file as accounts.json.linked
```

Each key is then an account of its own, still confirmed if its account was. Playlists, drafts and marks stay with the key that named the account.

## Resend

Matt chose Resend on 2026-12-28. The sender is `src/accounts/mail.rs`: one `POST https://api.resend.com/emails` with a plain-text message.

- A refusal (4xx, a used-up quota) is final. A timeout (10 s), a 5xx or `rate_limit_exceeded` is tried once more with the same `Idempotency-Key`, so
  nobody gets two.
- The person who asked sees that the email could not be sent, and can send it again. An email that surely was not sent counts toward no limit.
- The log has the status and Resend's error name, never the address, the link or the key.
- Resend's free plan stops at 100 emails a day (UTC) and 3,000 a month. This server stops at 80 a day, which also stays under the month, and says
  "try again after midnight UTC". On a paid plan, raise `BEATSCRIPT_MAIL_DAILY_CAP`. Other mail sent from the same Resend account shares its quota.

The sending domain is `mail.beatscript.app`, a subdomain, so that this mail's reputation and records stay apart from beatscript.app. It was
verified at Resend on 2026-12-28. Its records are at Amazon Route 53, where beatscript.app's DNS is hosted, and a public lookup that day found them:

| name | record |
|---|---|
| `resend._domainkey.mail` | TXT, the DKIM key, `p=…` |
| `send.mail` | leads to `send.forge.rmta.net`: SPF (`v=spf1 include:_spf.forge.rmta.net ~all`) and the MX for bounces |
| `_dmarc` | TXT `v=DMARC1; p=none;`. It covers the subdomain. Change to `p=quarantine` once test mail passes. |

beatscript.app has no MX of its own and had no TXT record before, so nothing clashes.

Before the first deploy with this, a person:

1. checks that **open tracking and click tracking are off** for the domain at Resend (the default). Click tracking would send the confirmation link through
   Resend's own address. Receiving stays off too.
2. checks that the API key has **Sending access** only, restricted to `mail.beatscript.app`. It then cannot read mail that was sent.
3. adds the settings to `~/.env-services/beatscript` on pflow.dev (a link to `btw-bitwrap`, mode 0600), one per line. `BEATSCRIPT_RESEND_API_KEY` is
   already there.

   ```
   BEATSCRIPT_EMAIL_KEYS=k1:<64 hex digits from openssl rand -hex 32>
   BEATSCRIPT_EMAIL_MAC_KEY=<64 other hex digits, from a second openssl rand -hex 32>
   BEATSCRIPT_MAIL_FROM="BeatScript <confirm@mail.beatscript.app>"
   ```

   A shell reads this file (`~/services` runs `set -a; . <file>; set +a` before it starts the program), so there are no spaces around `=` and the
   quotes around the sender are needed. `k1` is a name of your choice for the key.
4. runs `~/services restart beatscript`. A restart reads the file again; a running server does not. The log then says
   `publishing is open to accounts with a confirmed email`, or which setting is missing.
5. confirms an address of their own first, and looks at the message's headers: SPF, DKIM and DMARC should say `pass`.

Resend stores the address and the message for 30 days, in the United States. The privacy page says so.

Read on 2026-12-28: [send an email](https://resend.com/docs/api-reference/emails/send-email), [errors](https://resend.com/docs/api-reference/errors),
[quotas and retention](https://resend.com/docs/knowledge-base/account-quotas-and-limits), [Route 53](https://resend.com/docs/guides/dns/route53),
[tracking](https://resend.com/docs/dashboard/domains/tracking), [key permissions](https://resend.com/docs/dashboard/api-keys/permissions),
[where data is stored](https://resend.com/docs/knowledge-base/downloading-documents).

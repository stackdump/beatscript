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
| `-mail-command` (`BEATSCRIPT_MAIL_COMMAND`) | a sendmail-style program that takes the message on its standard input, such as `/usr/bin/msmtp -t` |
| `-mail-from` (`BEATSCRIPT_MAIL_FROM`) | the sender, such as `BeatScript <confirm@mail.beatscript.app>` |
| `-mail-outbox DIR` | development only: writes each message to a file. Refused unless `-public-url` is this machine. |

Make the two keys once, on the server, each with `openssl rand -hex 32`. Put them in a file that only the service's user can read (mode 0600), outside
the data directory and outside every backup of it, and load it into the service's environment. Keep a copy somewhere else that is private, such as a
password manager. Never put them in the repository, a flag or a log.

- **Rotation**: put a new `id:key` in front in `BEATSCRIPT_EMAIL_KEYS` and keep the old one after it. New records use the first; old ones still open.
- **A lost encryption key**: accounts stay confirmed. Their owners see "Email confirmed" without the masked address.
- **A changed HMAC key**: accounts stay confirmed, but addresses confirmed before no longer count toward the limit of ten.

## What is kept

`<data>/accounts.json` (0600): for each account, when its address was confirmed, the encrypted address with its nonce and key id, and its HMAC. The
account's id is bound to the ciphertext, so a record copied to another account does not open. An unconfirmed address is deleted when its link expires
(30 minutes). The limits are constants in `accounts.rs`: 5 links an hour an account, 3 emails an hour an address, 10 links an hour a network address,
10 keys an address.

## Choosing a mail sender

Nothing is chosen, and no account was made. Any of these works through `msmtp` and SMTP. Prices were read on 2026-12-28 from search results, not by
signing up: check the live page. beatscript.app had no MX, SPF or DMARC record that day, and its DNS is on Amazon Route 53.

| | Amazon SES | Postmark | Resend |
|---|---|---|---|
| cost | $0.16 per 1,000 on the default plan for new accounts, $0.10 on the one without plan features; no monthly fee | free for 100 a month, then about $15 a month for 10,000 | free for 3,000 a month and 100 a day, then $20 a month for 50,000 |
| DKIM | three CNAMEs, `<token>._domainkey.<domain>` | one TXT, `<selector>._domainkey.<domain>` | one TXT, `resend._domainkey.<domain>` |
| SPF | a sending subdomain (`bounce.<domain>`): TXT `v=spf1 include:amazonses.com ~all` and MX `10 feedback-smtp.<region>.amazonses.com` | none of its own: CNAME `pm-bounces.<domain>` to `pm.mtasv.net` carries it | on `send.<domain>`: TXT `v=spf1 include:amazonses.com ~all` and the MX its dashboard gives |
| DMARC | TXT `_dmarc.<domain>`: `v=DMARC1; p=none;` first, `p=quarantine` once reports are clean | the same | the same |
| note | the site is on AWS and its DNS on Route 53, so no new company gets the addresses; a new account starts in a sandbox and has to ask to leave it | known for transactional mail; the free tier is small | the simplest set-up; it sends through SES |

Send from a subdomain, `mail.beatscript.app`, so that the main domain's records stay as they are.

Sources: [SES pricing](https://aws.amazon.com/ses/pricing/), [SES pricing plans](https://aws.amazon.com/about-aws/whats-new/2026/07/amazon-ses-pricing-plans/),
[SES set-up](https://docs.aws.amazon.com/ses/latest/dg/getting-started-sending.html), [Postmark pricing](https://postmarkapp.com/pricing),
[Postmark Return-Path](https://postmarkapp.com/support/article/910-how-do-i-add-a-custom-return-path), [Resend pricing](https://resend.com/pricing),
[Resend domains](https://resend.com/docs/add-a-domain).

# Connector directory: checklist

Status at 2026-12-23: **not submitted, and not ready to be.** The changes this draft describes are on a branch and not deployed. Matt
submits from the developer portal; nothing in this repository touches claude.ai. The portal's fields are in
[`listing.json`](listing.json).

## Before submitting

- [ ] Publishing needs an account with a confirmed email address (branch `feat/confirmed-publish`, [`publish-audit.md`](publish-audit.md)).
      The directory rejected the connector because a tool published at a public address with no user account behind it. Merge and deploy that branch,
      with the two email keys and Resend set up ([`../EMAIL-CONFIRMATION.md`](../EMAIL-CONFIRMATION.md)).
- [ ] Make and confirm the reviewer's test account (below).
- [ ] Merge and deploy the branch. Until then the live site still serves the speech model, `check` and `listen` still record lyric
      words, and `https://beatscript.app/docs/mcp`, the listing's documentation URL, answers 404.
- [ ] Remove the speech files from the live host (below).
- [ ] Answer the AI media question (below).
- [ ] Run every tool from Claude as a custom connector. The portal asks for confirmation that this was done.
- [ ] Reviewer access (below).
- [ ] Confirm the category labels in the portal's picker. "Designs & media" comes from pflow's draft and is unchecked.
- [ ] Decide the slug. `beatscript` is in the draft, and a slug is permanent once published.
- [ ] Check the icon in the portal. The draft names `site/web/icons/icon-512.png`; the docs give no size.
- [ ] Read the Software Directory Terms, the design guidelines and the authentication page. They were not read for this draft.

## The AI media acknowledgment

The portal has an acknowledgment about AI media generation. It is not ticked here. The directory policy (section 4.B, read
2026-12-23) lists as not supported: "Software that uses AI models to generate images, video, or audio content", and names speech,
text-to-speech and music models, unless Anthropic permits it in writing.

What is true of BeatScript once the branch is deployed:

- **No MCP tool uses a generative audio model.** `generate`, `genre_template`, `flip` and `station` are fixed rules from a seed.
  `render`, `listen` and the page's player synthesize sound from the program with ordinary signal code.
- **The sung voice (`sing`) is a formant synthesizer**: code, with no trained model and no recorded speaker.
- **Spoken samples (`sample NAME from say "..."`) did use a speech model**, Phonon 31M, in the visitor's browser. The site no longer
  loads or serves it, no tool makes or plays a clip, and `check` says so. The words stay in the language.
- **Outside the connector, still in the project:** the command line tool can make spoken clips when built for it, a site run on
  one's own machine can be started with `-local-speech`, and the desktop booth can play samples from ACE-Step, a music model
  (`sample ... from ace`). None of the three is reachable from beatscript.app or its MCP server. The site has a docs page on using ACE-Step on
  one's own machine (`/docs/stems-and-ace`).
- **A route for finished audio exists and is off.** `POST /api/publish` and `PUT /api/publish/audio/<sha256>` ([TRACKS.md](../TRACKS.md)) take audio
  files signed by one publisher key, Matt's, and serve them at `/t/<sha256>` and `/c/<name>`. They answer only when the server is started with
  `-publisher-key` (or `BEATSCRIPT_PUBLISHER_KEY`); `deploy/deploy.sh` does not set the flag. A track there could have been made with ACE-Step: a bundle's
  lineage can name an ACE take, its model and its prompt. No MCP tool reaches it. If the key is ever set, the site hosts such audio, and the
  answer to this acknowledgment has to say so.
- **Claude writes the program.** It is text (notes and structure), and the synthesizer plays it. Whether Anthropic counts that
  as music made by an AI model is a judgment for them: ask mcp-review@anthropic.com before ticking.

## Data handling

- Read-only tools store nothing: check, fmt, expand, open, listen, flip, station, genre_template, list_examples, instruments,
  macros, lineage, get, queue_list, devices, marks. A test calls each one and compares the disk before and after (`get` is read by hand).
- Stored publicly, only for a signed-in account with a confirmed email address: programs given to share, render and record, what generate makes,
  and artifact and embed with `store` true. Every other caller gets a link that carries the program, or `auth_required` / `confirm_email`.
- Email address: encrypted at rest, used only for the confirmation link, sent through Resend (which keeps its logs for 30 days), never in a tool's answer. Deleted when the link expires unconfirmed, when it is
  replaced, or with the account.
- Lyric words: generate, render, record and share record unusual words from the lyrics of a program the site stores publicly, with the
  pronunciation, the CID and the time, and nothing about the caller. No expiry; removed by hand on request. A call that stores nothing records no words. Words recorded before this change stay, some with a CID the site does not answer. The policy (1.E) allows only the data a tool needs for its function, so this is the point a reviewer may ask about.
- Marks and drafts: private to the account; the marks tool returns them to the assistant holding the account's token.
- Logs: 30 days, a keyed hash of the address, no request bodies. Privacy policy: <https://beatscript.app/privacy>.

## Reviewer test steps

No account is needed for steps 1 to 4 and 6. Step 5 needs the test account.

1. Add `https://beatscript.app/mcp` as a custom connector.
2. Ask: "Show me the BeatScript example programs and open first-beat." (`list_examples`)
3. Ask: "Check this BeatScript program: `tempo 120` then `deck A: kick x ~ x ~`." (`check` answers ok and a CID.) Then change `kick`
   to `kik`: it answers an error with its line and column.
4. Ask: "Listen to that program and tell me how loud it is." (`listen`)
5. Publishing. Before signing in, ask: "Render this BeatScript program to audio: `tempo 120` then `deck A: kick x ~ x ~`." The connector asks
   you to sign in. Sign in with the test account and ask again: the program is stored at `https://beatscript.app/p/<CID>`. To see the refusal for
   an account with no confirmed address, sign in with a new browser key instead: the answer is `confirm_email` with a link.
6. Ask: "Make a techno track from seed 42 and give me a page I can play." (`generate`, `artifact`; nothing is stored unless you are signed in with
   the test account.) Press Play on the page. For the tab tools: open <https://beatscript.app>, choose Sign in and a browser key, then connect
   with that identity. Ask: "Play that track on my BeatScript tab", then "What is playing?", then "Stop it."
   (`eval` or `load`, `get`, `stop`)
7. `push_private` and a `devices` list with something in it need a paired Android phone or desktop booth. Without one, `devices` answers an empty
   list and `push_private` answers that the device is unknown.

## The reviewer's test account

BeatScript has no passwords, so a test account is a key, not a name and a password. The plan:

1. After the deploy, Matt makes a wallet key for this use alone, holding nothing, and signs in at <https://beatscript.app> with it.
2. Matt adds an address they own and confirms it, so the account can publish before the reviewer starts.
3. Matt plays one program and makes one playlist, so the account has sample data.
4. The key goes to the reviewer in the portal's private credentials field, with these steps: import it in a wallet extension, open
   <https://beatscript.app>, choose *Sign in with a wallet*, then connect the connector. It is never put in this repository.
5. After the review, Matt deletes the account at <https://beatscript.app/confirm-email>.

A reviewer who prefers an account of their own makes a browser key and confirms their own address. That takes the same page and one email.

## Questions only Matt can answer

1. Is the AI media acknowledgment true as the facts above stand, and should Anthropic be asked first?
2. Company name, website and primary contact for the portal.
3. Is `myork@stackdump.com` the support contact, or a separate address?
4. Is there to be a terms page? The site has none, and `terms_url` is empty.
5. Is a wallet key in the portal's credentials field acceptable to the reviewers (the test account above)? The portal's own wording for that field was not read.
6. Does the lexicon harvest stay on for the listing? Should the words already recorded from programs the site does not store be taken out?
7. The other acknowledgments: directory guidelines, first-party API use, financial transactions, prompt injection, conversation data
   collection, public documentation.

## The live host, after the deploy

The deploy stops fetching the speech files and the server stops serving them, but the old copies stay on disk: about 75 MB in
`site/web/speech` under the app's folder on the pflow.dev host. Delete that folder by hand. A rollback to the build before this
change would serve them again while they are there. A browser that already fetched them keeps them in its own cache
(`beatscript-speech-v1`) until its site data is cleared; the page no longer reads it.

## Already met

Checked live on 2026-12-23, read-only, against `beatscript-serve-75356be`:

- Streamable HTTP over HTTPS at `https://beatscript.app/mcp`; 27 tools, every one with a title and hints; the longest name is
  14 characters. After this branch: 28 (`queue_list`, which reads what `queue` changes), the longest name still 14.
- `/.well-known/oauth-protected-resource` and `/.well-known/oauth-authorization-server` answer 200: authorization code and refresh token,
  PKCE S256, public clients, dynamic registration.
- `/privacy`, `/mcp` and `/healthz` answer 200.

## Sources

Read 2026-12-23: [submit a connector](https://claude.com/docs/connectors/building/submission),
[pre-submission checklist](https://claude.com/docs/connectors/building/review-criteria),
[directory policy](https://support.claude.com/en/articles/13145358-anthropic-software-directory-policy).

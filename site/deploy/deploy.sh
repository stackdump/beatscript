#!/usr/bin/env bash
# One-time host steps for beatscript.app on pflow.dev: the nginx vhost, its certificate, the btw_front upstream,
# and the retired Go server's clean-up. A DEPLOY is not here: it is deploy/deploy.sh at the root of this repo (build,
# ship, ~/services, restart, live checks, all from one pin). The steps below that shipped files from the old three-repo
# layout (host, artifacts, docs) now refuse and point there.
#
#   site/deploy/deploy.sh restart     restart beatscript only (stop, start), /healthz on :18099
#   site/deploy/deploy.sh upstream    install conf.d/btw-front.conf (upstream btw_front -> :18099) if it is missing
#   site/deploy/deploy.sh retire-go         one time (done): stop the Go server, drop its btw-bitwrap entry from ~/services
#                                               (backup first; refuses unless btw_front -> :18099 and beatscript-serve is healthy)
#   site/deploy/deploy.sh retire-go-binary  one time (done), after retire-go: delete the old Go binary ./btw-bitwrap-io
#   site/deploy/deploy.sh nginx-http-beatscript   beatscript.app, port-80 vhost only (ACME), reload
#   site/deploy/deploy.sh cert-beatscript         certbot (webroot), one cert for beatscript.app (CERT_NAMES to add names; re-run later to --expand); needs DNS A -> this host
#   site/deploy/deploy.sh nginx-full-beatscript   the real beatscript.app vhost (443 + proxy to btw_front), nginx -t, reload
#   site/deploy/deploy.sh verify-beatscript       curl https://beatscript.app
#   site/deploy/deploy.sh verify-assetlinks       beatscript.app: 200, application/json, no redirect, the repo's fingerprints, and no
#                                                    ASSETLINKS_FILE in the running server's env; exits nonzero on any miss
#   site/deploy/deploy.sh services-env-unset      patch ~/services so a restart unsets variables deleted from ~/.env-services/<name> (idempotent, backup)
#
# The beatscript-serve binary, the wasm and the docs are built and installed by deploy/deploy.sh, which also owns the
# beatscript service's ~/services entry and CMD (it was btw-rust until the rename: deploy/deploy.sh renames it, in one
# guarded deploy) and runs the live checks.
# `build` is kept as a no-op so an older runbook that calls it still runs; `services` and `public-url` (which wrote
# the Go server's ~/services entry) refuse, as do the steps that set up or patched the old bitwrap.io vhosts
# (nginx-http, cert, nginx-full, verify, nginx-redirect-btw, nginx-assetlinks): beatscript.app is the only host
# (2026-12-05), and this script never touches another site's nginx.
#
# The names btw_front (the nginx upstream), btw-bitwrap (the env file) and ~/Workspace/btw-bitwrap-io (the data dir)
# are the host's own, from before the move; they are only names, and renaming them is a host change, not a deploy.
#
# Env: HOST (default pflow.dev), BRANCH (default main). The service's secrets are NEVER read here: they are on the host
# in ~/.env-services/btw-bitwrap (mode 0600; ~/.env-services/beatscript links to it) and only ever sourced by ~/services.
set -euo pipefail

HOST=${HOST:-pflow.dev}
BRANCH=${BRANCH:-main}
HERE=$(cd "$(dirname "$0")" && pwd)
GO=$(cd "$HERE/../.." && pwd)
REMOTE_DIR='$HOME/Workspace/btw-bitwrap-io'
SERVICE=beatscript   # btw-rust before the rename (deploy/deploy.sh's cutover)
PORT=18099

step=${1:-}
run() { ssh -o BatchMode=yes "$HOST" "$@"; }

case "$step" in
host)
  echo "host: retired: deploy/deploy.sh (repo root) builds, ships and checks beatscript.app from one pin" >&2; exit 1 ;;
build)
  echo "build: nothing to build on the host: deploy/deploy.sh (repo root) builds and installs beatscript-serve."
  ;;
artifacts)
  echo "artifacts: retired: deploy/deploy.sh (repo root) builds, ships and checks beatscript.app from one pin" >&2; exit 1 ;;
nginx-http|cert|nginx-full|verify|nginx-redirect-btw|nginx-assetlinks)
  echo "$step: retired: beatscript.app is the only host, and this script no longer sets up or patches the bitwrap.io" >&2
  echo "vhosts (they are left as they are on the host). Use the *-beatscript steps." >&2
  exit 1 ;;
services|public-url)
  echo "$step: retired with the Go server (it wrote the btw-bitwrap entry in ~/services). beatscript's entry is" >&2
  echo "written by deploy/deploy.sh (repo root)." >&2
  exit 1 ;;
retire-go)
  # (Done before the rename, and kept as it ran: btw-rust below is the service's name then; with no btw-bitwrap entry
  # left it says "already retired" and touches nothing.)
  # One time: stop the retired Go server and take its btw-bitwrap entry out of ~/services (backup first). Refuses
  # unless nginx's btw_front names beatscript-serve (:18099) and beatscript-serve answers /healthz. Touches nothing of btw-rust:
  # not its entry, not ~/.env-services/btw-bitwrap (btw-rust's env links to it), not data/. Idempotent.
  run "bash -s -- '${FRONT_CONF:-/etc/nginx/conf.d/btw-front.conf}'" <<'EOS'
set -euo pipefail
conf=$1; f=$HOME/services
grep -Eq '^\s*server 127\.0\.0\.1:18099;' "$conf" || { echo "$conf does not send btw_front to 127.0.0.1:18099: not retiring Go" >&2; exit 1; }
curl -sf -m 5 http://127.0.0.1:18099/healthz >/dev/null || { echo "beatscript-serve on :18099 is not healthy: not retiring Go" >&2; exit 1; }
if ! grep -q '"btw-bitwrap"' "$f"; then echo "no btw-bitwrap entry in $f: already retired"; exit 0; fi
b="$f.bak-retire-go-$(date +%Y%m%d%H%M%S)"; cp -p "$f" "$b"; echo "backup: $b"
"$f" stop btw-bitwrap
python3 - "$f" <<'PY'
import sys
p = sys.argv[1]; s = open(p).read()
cuts = ['    ["btw-bitwrap"]="18097|beatscript.app|$HOME/Workspace/btw-bitwrap-io"\n',
        next(l for l in s.splitlines(keepends=True) if l.startswith('        btw-bitwrap)'))]
for c in cuts:
    assert s.count(c) == 1, "anchor: " + c.strip()
    s = s.replace(c, "")
o = ' "btw-bitwrap" "btw-rust")'
assert s.count(o) == 1, "SERVICE_ORDER anchor"
s = s.replace(o, ' "btw-rust")')
assert '"btw-bitwrap"' not in s and '\n        btw-bitwrap)' not in s
assert '["btw-rust"]="18099|' in s and '\n        btw-rust)' in s, "btw-rust entry missing"
open(p, "w").write(s); print("removed the btw-bitwrap entry (SERVICES, SERVICE_ORDER, CMD)")
PY
bash -n "$f" && echo "services syntax ok"
diff "$b" "$f" || true
if curl -s -m 3 -o /dev/null http://127.0.0.1:18097/healthz; then echo "something still answers on :18097" >&2; exit 1; fi
echo ":18097 closed"; curl -s -m 5 http://127.0.0.1:18099/healthz; echo
EOS
  ;;
retire-go-binary)
  # One time, after retire-go: delete the Go binary the old build step left in the checkout (untracked, ~21 MB).
  # Refuses while ~/services still names it.
  run "set -e; cd $REMOTE_DIR; if grep -q 'btw-bitwrap-io -addr' ~/services; then echo '~/services still runs ./btw-bitwrap-io: run retire-go first' >&2; exit 1; fi; if [ -e btw-bitwrap-io ]; then ls -l btw-bitwrap-io; rm -f btw-bitwrap-io; echo 'removed ./btw-bitwrap-io'; else echo 'no ./btw-bitwrap-io: already removed'; fi"
  ;;
upstream)
  scp -q "$HERE/nginx/btw-front.conf" "$HOST:/tmp/btw-front.conf"
  run bash -s <<'EOS'
set -euo pipefail
if [ -f /etc/nginx/conf.d/btw-front.conf ]; then grep -n 'server 127' /etc/nginx/conf.d/btw-front.conf; echo "btw-front.conf already there: left as it is"; exit 0; fi
sudo -n install -m 644 /tmp/btw-front.conf /etc/nginx/conf.d/btw-front.conf
if sudo -n nginx -t; then sudo -n systemctl reload nginx && echo "nginx reloaded (upstream btw_front -> 127.0.0.1:18099)"; else
  echo "nginx -t FAILED: removing btw-front.conf"; sudo -n rm -f /etc/nginx/conf.d/btw-front.conf; sudo -n nginx -t; exit 1; fi
EOS
  ;;
docs)
  echo "docs: retired: deploy/deploy.sh (repo root) builds, ships and checks beatscript.app from one pin" >&2; exit 1 ;;
restart)
  run "~/services stop $SERVICE; sleep 1; ~/services start $SERVICE; sleep 3; curl -s -m 5 http://127.0.0.1:$PORT/healthz; echo"
  ;;
nginx-http-beatscript)
  scp -q "$HERE/nginx/beatscript.app.http.conf" "$HOST:/tmp/beatscript.app"
  run bash -s <<'EOS'
set -euo pipefail
sudo -n install -m 644 /tmp/beatscript.app /etc/nginx/sites-available/beatscript.app
[ -e /etc/nginx/sites-enabled/beatscript.app ] || sudo -n ln -s /etc/nginx/sites-available/beatscript.app /etc/nginx/sites-enabled/beatscript.app
sudo -n nginx -t && sudo -n systemctl reload nginx && echo "nginx reloaded (beatscript.app http stage)"
EOS
  ;;
cert-beatscript)
  run "sudo -n certbot certonly --webroot -w /var/www/acme ${CERT_NAMES:--d beatscript.app} --expand --non-interactive --agree-tos --keep-until-expiring 2>&1 | tail -15; sudo -n certbot certificates 2>/dev/null | grep -A3 'Name: beatscript.app'"
  ;;
nginx-full-beatscript)
  scp -q "$HERE/nginx/beatscript.app.conf" "$HOST:/tmp/beatscript.app"
  run bash -s <<'EOS'
set -euo pipefail
[ -f /etc/nginx/conf.d/btw-front.conf ] || { echo 'no /etc/nginx/conf.d/btw-front.conf (upstream btw_front): run deploy.sh upstream first' >&2; exit 1; }
sudo -n test -e /etc/letsencrypt/live/beatscript.app/fullchain.pem
sudo -n cp /etc/nginx/sites-available/beatscript.app /etc/nginx/sites-available/beatscript.app.bak.http
sudo -n install -m 644 /tmp/beatscript.app /etc/nginx/sites-available/beatscript.app
if sudo -n nginx -t; then sudo -n systemctl reload nginx && echo "nginx reloaded (beatscript.app full vhost)"; else
  echo "nginx -t FAILED: restoring the http-stage vhost"; sudo -n cp /etc/nginx/sites-available/beatscript.app.bak.http /etc/nginx/sites-available/beatscript.app; sudo -n nginx -t; exit 1; fi
EOS
  ;;
services-env-unset)
  # ~/services only ever added variables to a service's window shell, so one deleted from ~/.env-services/<name>
  # survived every restart (BTW_ASSETLINKS_FILE shadowed the embedded assetlinks.json). Idempotent; see the script.
  run python3 - < "$HERE/services-env-unset.py"
  ;;
verify-assetlinks)
  # Exits nonzero unless beatscript.app answers 200 application/json with no redirect, package app.beatscript and
  # exactly the fingerprints in the repo's embedded list, AND the running beatscript-serve carries no assetlinks
  # override in its environment (a leftover BTW_/BEATSCRIPT_ASSETLINKS_FILE shadows the list: 2026-11-26).
  want=$(python3 -c 'import json,sys; print(len(json.load(open(sys.argv[1]))[0]["target"]["sha256_cert_fingerprints"]))' \
    "$GO/crates/beatscript-serve/src/public/assetlinks.json")
  tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT; bad=0
  for h in beatscript.app; do
    printf '%-20s ' "$h"
    if ! out=$(curl -sS -m 15 -o "$tmp" -w '%{http_code} %{content_type} redirects=%{num_redirects}' "https://$h/.well-known/assetlinks.json"); then
      echo "curl failed"; bad=1; continue; fi
    if body=$(python3 -c 'import json,sys; v=json.load(open(sys.argv[1])); t=v[0]["target"]; print(len(t["sha256_cert_fingerprints"]), "fingerprints,", t["package_name"])' "$tmp" 2>/dev/null); then :; else body="body is not the statement"; fi
    echo "$out  $body"
    case "$out" in "200 application/json"*" redirects=0") ;; *) echo "  FAIL: want 200, application/json, no redirect" >&2; bad=1 ;; esac
    case "$body" in "$want fingerprints, app.beatscript") ;; *) echo "  FAIL: want $want fingerprints, app.beatscript" >&2; bad=1 ;; esac
  done
  printf '%-20s ' "serve env"
  # shellcheck disable=SC2016
  if run 'p=$(pgrep -f "[b]eatscript-serve.* -addr 127.0.0.1:'$PORT'" | head -1); [ -n "$p" ] || { echo "no beatscript-serve process"; exit 3; }
          if tr "\0" "\n" < /proc/$p/environ | grep -qE "^(BTW|BEATSCRIPT)_ASSETLINKS_FILE="; then echo "pid $p HAS an ASSETLINKS_FILE override"; exit 4; fi
          echo "pid $p: no ASSETLINKS_FILE override"'; then :; else echo "  FAIL: see above" >&2; bad=1; fi
  [ "$bad" = 0 ] && echo "verify-assetlinks: ok" || { echo "verify-assetlinks: FAILED" >&2; exit 1; }
  ;;
verify-beatscript)
  for h in beatscript.app; do
    for u in / /healthz /api/info /llms.txt; do
      printf '%-20s %-12s ' "$h" "$u"; curl -s -o /dev/null -m 15 -w '%{http_code} %{content_type}\n' "https://$h$u"
    done
  done
  ;;
*)
  sed -n 2,36p "$0"; exit 2 ;;
esac

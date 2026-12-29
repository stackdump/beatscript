#!/usr/bin/env bash
# deploy/test-services-env.sh: site/deploy/services-env-unset.py against a synthetic ~/services. A variable deleted from
# ~/.env-services/<name> must be gone after a restart, however late the window's shell runs what was typed into it: tmux
# here is a stub that keeps the typed line, and the line runs in one long-lived shell after send_env has returned.
set -euo pipefail
cd "$(dirname "$0")/.."
patch=$PWD/site/deploy/services-env-unset.py
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
mkdir -p "$T/bin"
cat > "$T/bin/tmux" <<'S'
#!/usr/bin/env bash
# tmux send-keys -t WINDOW LINE Enter
printf '%s\n' "$4" >> "$TYPED"
S
chmod +x "$T/bin/tmux"

# services HOME SHAPE: a ~/services whose send_env is SHAPE (orig or raced), as the patch script has it
services() {
  mkdir -p "$1/.env-services"
  { printf '#!/usr/bin/env bash\nSESSION=servers\nENV_DIR="$HOME/.env-services"\n'
    python3 - "$patch" "$2" <<'P'
import ast, sys
for n in ast.parse(open(sys.argv[1]).read()).body:
    if isinstance(n, ast.Assign) and n.targets[0].id == sys.argv[2]:
        print(n.value.value)
P
    printf 'send_env "$1"\n'; } > "$1/services"
  chmod 755 "$1/services"
}
apply() { HOME=$1 python3 "$patch"; }
# after HOME: app started twice, GONE deleted from its env file in between. One shell is the window for both starts, and runs
# each typed line only after send_env has returned. Prints KEEP and GONE as the second start would inherit them.
after() {
  rm -f "$1/.env-services/.keys-app" "$1/typed"
  env -u KEEP -u GONE HOME="$1" TYPED="$1/typed" STUB="$T/bin" bash -euc '
    e=$HOME/.env-services/app
    start() { env -u KEEP -u GONE PATH="$STUB:$PATH" "$HOME/services" app; eval "$(tail -n 1 "$TYPED")"; }
    printf "KEEP=1\nexport GONE=secret\n" > "$e"; start
    [ "$KEEP $GONE" = "1 secret" ] || { echo "the first start did not load the file"; exit 0; }
    printf "KEEP=2\n# GONE=secret\n" > "$e"; start
    echo "KEEP=${KEEP-unset} GONE=${GONE-unset}"'
}
is() { [ "$2" = "$3" ] || { echo "FAIL $1: '$2', want '$3'" >&2; exit 1; }; echo "ok   $1"; }

for shape in orig raced; do
  h=$T/$shape; services "$h" "$shape"
  is "$shape, unpatched: the deleted variable stays (the bug)" "$(after "$h")" "KEEP=2 GONE=secret"
  apply "$h" >/dev/null
  is "$shape, patched: the deleted variable is gone" "$(after "$h")" "KEEP=2 GONE=unset"
  is "$shape: the key file holds names only, mode 0600" "$(cat "$h/.env-services/.keys-app") $(stat -c %a "$h/.env-services/.keys-app")" "KEEP 600"
  is "$shape: no value was typed" "$(grep -c secret "$h/typed" || true)" 0
  is "$shape: a second run changes nothing" "$(apply "$h")" "services-env-unset: already patched"
  is "$shape: one backup, mode kept" "$(ls "$h"/services.bak-env-unset-* | wc -l) $(stat -c %a "$h/services")" "1 755"
done
h=$T/other; mkdir -p "$h"; printf 'send_env() { :; }\n' > "$h/services"
if apply "$h" 2>/dev/null; then echo "FAIL an unknown send_env was not refused" >&2; exit 1; fi
is "an unknown send_env is refused and left alone" "$(cat "$h/services")" 'send_env() { :; }'
echo "services-env: all passed"

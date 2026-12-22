#!/bin/bash
# Cargo runner for macOS: puts the dev binary into a real .app bundle, signs it, and launches
# it through LaunchServices so macOS treats it as Tapo Controller rather than the terminal.
#
# Cargo also uses this script as the runner for test binaries, so anything that is not the
# app binary is executed directly with its arguments and exit code unchanged.

set -u

if [ "$#" -lt 1 ]; then
  echo "run-dev-macos.sh: waiting for a Cargo binary to run" >&2
  exit 1
fi

exe="$1"
exe_name="$(basename "$exe")"
exe_parent="$(basename "$(dirname "$exe")")"

# Only the app binary built by `cargo run` (target/debug/tapo-controller) is bundled.
if [ "$exe_name" != "tapo-controller" ] || [ "$exe_parent" != "debug" ]; then
  exec "$@"
fi

LOCAL_CERT_NAME="Tapo Controller Local Signing"

script_dir="$(cd "$(dirname "$0")" && pwd)"
tauri_dir="$(cd "$script_dir/.." && pwd)"
config_file="$tauri_dir/tauri.conf.json"

config_values="$(node -e '
  const fs = require("fs");
  const c = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
  process.stdout.write([c.productName, c.version, c.identifier].join("\t"));
' "$config_file")"
IFS=$'\t' read -r product_name version identifier <<< "$config_values"

if [ -z "${product_name:-}" ] || [ -z "${version:-}" ] || [ -z "${identifier:-}" ]; then
  echo "run-dev-macos.sh: could not read productName, version and identifier from $config_file" >&2
  exit 1
fi

bundle="$tauri_dir/target/debug/$product_name.app"
bundle_exec="$bundle/Contents/MacOS/$exe_name"
plist="$bundle/Contents/Info.plist"

trim() {
  local s="$1"
  s="${s#"${s%%[![:space:]]*}"}"
  s="${s%"${s##*[![:space:]]}"}"
  printf '%s' "$s"
}

pids_for_executable() {
  local wanted="$1" line pid rest comm
  ps -axo pid=,comm= 2>/dev/null | while IFS= read -r line; do
    line="$(trim "$line")"
    [ -n "$line" ] || continue
    pid="${line%% *}"
    rest="${line#"$pid"}"
    comm="$(trim "$rest")"
    if [ "$comm" = "$wanted" ]; then
      printf '%s\n' "$pid"
    fi
  done
}

kill_pids() {
  local pids="$1" pid remaining tries=0 alive=0
  [ -n "$pids" ] || return 0
  for pid in $pids; do
    if [ -n "$pid" ]; then
      kill "$pid" 2>/dev/null || true
    fi
  done
  while [ "$tries" -lt 50 ]; do
    alive=0
    for pid in $pids; do
      if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
        alive=1
      fi
    done
    [ "$alive" -eq 0 ] && return 0
    sleep 0.1
    tries=$((tries + 1))
  done
  for pid in $pids; do
    if [ -n "$pid" ]; then
      kill -9 "$pid" 2>/dev/null || true
    fi
  done
}

# A Tauri rebuild sends SIGKILL to Cargo, which cannot be trapped. Make sure only an old copy
# of this exact dev bundle executable is stopped, never an installed copy elsewhere.
old_pids="$(pids_for_executable "$bundle_exec")"
if [ -n "$old_pids" ]; then
  kill_pids "$old_pids"
fi

rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"

cp "$exe" "$bundle_exec"
chmod +x "$bundle_exec"
cp "$tauri_dir/icons/icon.icns" "$bundle/Contents/Resources/icon.icns"
cp "$tauri_dir/Info.plist" "$plist"

plist_set() {
  local key="$1"
  shift
  if ! plutil -replace "$key" "$@" "$plist" >/dev/null 2>&1; then
    plutil -insert "$key" "$@" "$plist" >/dev/null
  fi
}

plist_set CFBundleInfoDictionaryVersion -string "6.0"
plist_set CFBundleIdentifier -string "$identifier"
plist_set CFBundleName -string "$product_name"
plist_set CFBundleDisplayName -string "$product_name"
plist_set CFBundleExecutable -string "$exe_name"
plist_set CFBundleIconFile -string "icon.icns"
plist_set CFBundlePackageType -string "APPL"
plist_set CFBundleShortVersionString -string "$version"
plist_set CFBundleVersion -string "$version"
plist_set NSHighResolutionCapable -bool true

if ! plutil -lint "$plist" >/dev/null 2>&1; then
  echo "run-dev-macos.sh: generated Info.plist is not valid: $plist" >&2
  exit 1
fi

# Pick an identity in order: APPLE_SIGNING_IDENTITY, an Apple Development identity, then the
# local self-signed certificate created by `npm run setup:mac-signing`. Never enable the
# hardened runtime for the dev bundle. Signing must never prevent the app from launching.
sign_bundle() {
  local identity="$1"
  codesign --force --sign "$identity" --identifier "$identifier" --timestamp=none "$bundle" >/dev/null 2>&1
}

signed=0
signing_source=""
try_signing_identity() {
  local identity="$1" source="$2"
  if [ "$signed" -eq 0 ] && [ -n "$identity" ]; then
    if sign_bundle "$identity"; then
      signed=1
      signing_source="$source"
    fi
  fi
}

if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
  try_signing_identity "$APPLE_SIGNING_IDENTITY" "APPLE_SIGNING_IDENTITY"
fi
if [ "$signed" -eq 0 ]; then
  valid_identities="$(security find-identity -v -p codesigning 2>/dev/null || true)"
  apple_development="$(printf '%s\n' "$valid_identities" | sed -n 's/^[[:space:]]*[0-9][0-9]*) [0-9A-Fa-f]* "\(Apple Development[^"]*\)".*/\1/p' | head -n 1)"
  try_signing_identity "$apple_development" "Apple Development"
fi
if [ "$signed" -eq 0 ]; then
  all_identities="$(security find-identity -p codesigning 2>/dev/null || true)"
  if ! printf '%s\n' "$all_identities" | grep -F "\"$LOCAL_CERT_NAME\"" >/dev/null 2>&1; then
    # First run without any identity: create the local certificate once, like a normal app
    # setting itself up. If the keychain is locked or this fails, fall back to ad-hoc below.
    repo_dir="$(cd "$tauri_dir/.." && pwd)"
    setup_script="$repo_dir/scripts/setup-mac-signing.sh"
    if [ -f "$setup_script" ]; then
      bash "$setup_script" >&2 || true
    fi
    all_identities="$(security find-identity -p codesigning 2>/dev/null || true)"
  fi
  if printf '%s\n' "$all_identities" | grep -F "\"$LOCAL_CERT_NAME\"" >/dev/null 2>&1; then
    try_signing_identity "$LOCAL_CERT_NAME" "local self-signed certificate"
  fi
fi

if [ "$signed" -ne 1 ]; then
  echo "Tapo Controller dev signing: signed ad-hoc, so macOS may ask for permissions again after each rebuild. Run 'npm run setup:mac-signing' once to fix this." >&2
  if ! sign_bundle "-"; then
    echo "Tapo Controller dev signing: ad-hoc signing failed; launching anyway." >&2
  fi
else
  echo "Tapo Controller dev signing: $signing_source" >&2
fi

# Lets us test bundling and signing without launching the app.
if [ "${TAPO_DEV_BUNDLE_ONLY:-0}" = "1" ]; then
  exit 0
fi

out_file="$(mktemp "${TMPDIR:-/tmp}/tapo-controller-dev-out.XXXXXX")"
err_file="$(mktemp "${TMPDIR:-/tmp}/tapo-controller-dev-err.XXXXXX")"
: > "$out_file"
: > "$err_file"

tail_out_pid=""
tail_err_pid=""
open_pid=""
app_pid=""
watchdog_pid=""
runner_pid="$$"
cargo_pid="$PPID"

cleanup() {
  local code="${1:-$?}"
  trap - EXIT INT TERM HUP

  if [ -n "$watchdog_pid" ]; then
    kill "$watchdog_pid" 2>/dev/null || true
    watchdog_pid=""
  fi
  if [ -n "$tail_out_pid" ]; then
    kill "$tail_out_pid" 2>/dev/null || true
    tail_out_pid=""
  fi
  if [ -n "$tail_err_pid" ]; then
    kill "$tail_err_pid" 2>/dev/null || true
    tail_err_pid=""
  fi

  if [ -n "$app_pid" ] && kill -0 "$app_pid" 2>/dev/null; then
    local comm
    comm="$(trim "$(ps -p "$app_pid" -o comm= 2>/dev/null || true)")"
    if [ "$comm" = "$bundle_exec" ]; then
      kill "$app_pid" 2>/dev/null || true
      local tries=0
      while kill -0 "$app_pid" 2>/dev/null && [ "$tries" -lt 30 ]; do
        sleep 0.1
        tries=$((tries + 1))
      done
      if kill -0 "$app_pid" 2>/dev/null; then
        kill -9 "$app_pid" 2>/dev/null || true
      fi
    fi
  fi

  if [ -n "$open_pid" ]; then
    kill "$open_pid" 2>/dev/null || true
    open_pid=""
  fi

  rm -f "$out_file" "$err_file"
  exit "$code"
}

trap 'cleanup $?' EXIT
trap 'cleanup 130' INT
trap 'cleanup 143' TERM
trap 'cleanup 129' HUP

tail -n +1 -f "$out_file" &
tail_out_pid=$!
tail -n +1 -f "$err_file" >&2 &
tail_err_pid=$!

open -n -W --stdout "$out_file" --stderr "$err_file" "$bundle" &
open_pid=$!

# Remember the exact process we launched, so this runner never touches a newer copy.
tries=0
while [ "$tries" -lt 100 ]; do
  pids="$(pids_for_executable "$bundle_exec")"
  if [ -n "$pids" ]; then
    app_pid="$(printf '%s\n' "$pids" | head -n 1)"
    break
  fi
  if ! kill -0 "$open_pid" 2>/dev/null; then
    break
  fi
  sleep 0.1
  tries=$((tries + 1))
done

# A Tauri rebuild can kill Cargo with SIGKILL, which is not trappable. The watchdog notices
# that the parent chain is gone and stops the app and `open` so no copy is left behind.
if [ -n "$app_pid" ]; then
  (
    while kill -0 "$runner_pid" 2>/dev/null && kill -0 "$cargo_pid" 2>/dev/null; do
      sleep 0.25
    done
    if kill -0 "$app_pid" 2>/dev/null; then
      kill "$app_pid" 2>/dev/null || true
      sleep 0.2
      kill -9 "$app_pid" 2>/dev/null || true
    fi
    if [ -n "$open_pid" ]; then
      kill "$open_pid" 2>/dev/null || true
    fi
  ) &
  watchdog_pid=$!
fi

wait "$open_pid"
open_status=$?
open_pid=""
# Give tail a moment to show the last lines the app wrote.
sleep 0.15
cleanup "$open_status"

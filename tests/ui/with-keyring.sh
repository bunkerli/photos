#!/usr/bin/env bash
set -euo pipefail

# Runs a command on a headless Linux machine with a Secret Service that asks for nothing: its own
# session bus, home folder for keyrings, and an unlocked login keyring. The Flutter app keeps its
# sign-in there (flutter_secure_storage), and would otherwise block on a password prompt.
#   tests/ui/with-keyring.sh <command> [args…]     (with `true`: only checks that it works)
if [[ -z ${WITH_KEYRING:-} ]]; then
  export WITH_KEYRING=1
  XDG_DATA_HOME=$(mktemp -d)
  export XDG_DATA_HOME
  exec dbus-run-session -- "$0" "$@"
fi

# The password must not be empty: without one the login keyring is not made, and the first write prompts.
echo test-keyring | gnome-keyring-daemon --unlock --components=secrets >/dev/null
printf works | timeout 30 secret-tool store --label=check check keyring || { echo "the keyring does not take a secret without asking" >&2; exit 1; }
[[ $(timeout 30 secret-tool lookup check keyring) == works ]] || { echo "the keyring does not give the secret back" >&2; exit 1; }
exec "$@"

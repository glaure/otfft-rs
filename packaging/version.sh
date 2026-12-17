#!/usr/bin/env bash
# Prints the version of the app (from bench-app/Cargo.toml). With a tag argument, fails if the tag is not v<version>.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
v=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/bench-app/Cargo.toml" | head -n 1)
if [ -z "$v" ]; then echo "no version in bench-app/Cargo.toml" >&2; exit 1; fi
if [ "${1:-}" != "" ] && [ "$1" != "v$v" ]; then
  echo "tag $1 does not match the app version $v" >&2
  exit 1
fi
echo "$v"

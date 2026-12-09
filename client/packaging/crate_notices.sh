#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
# Writes the license notices of the Rust crates built into the olive-drab
# program for one target, such as x86_64-pc-windows-msvc, to a file:
#
#     client/packaging/crate_notices.sh x86_64-pc-windows-msvc crates.txt
#
# Run it from the repository's top folder. It needs cargo, with the crates
# fetched (`cargo fetch --locked`), and jq. Each crate gets its license and
# its license file: its MIT license file, when it may be used under the MIT
# license, as the builds use it; or else every license file it has. Crates
# that only run while it builds, such as serde_derive, are left out, since
# none of their code is in the program.
set -eu

if [ $# -ne 2 ]; then
  echo "Usage: $0 <target> <out file>" >&2
  exit 2
fi
target=$1
out=$2
meta=$(mktemp)
trap 'rm -f "$meta"' EXIT
cargo metadata --locked --format-version 1 > "$meta"

{
  echo "The olive-drab program is built from Olive Drab's own crates, under the"
  echo "GNU AGPL 3.0 or later, and these crates, under the licenses that follow."
  cargo tree --locked -p olive-drab -e normal,no-proc-macro --target "$target" \
    --prefix none --format '{p}' | sed 's/ (.*//' | sort -u |
  while read -r name version; do
    version=${version#v}
    package=$(jq -c --arg n "$name" --arg v "$version" \
      '.packages[] | select(.name == $n and .version == $v)' "$meta")
    # Olive Drab's own crates come from the repository, not a registry.
    if [ "$(printf '%s' "$package" | jq -r '.source')" = null ]; then
      continue
    fi
    license=$(printf '%s' "$package" | jq -r '.license // "not given"')
    dir=$(dirname "$(printf '%s' "$package" | jq -r '.manifest_path')")
    files=$(ls "$dir" | grep -iE '^(licen[cs]e|copying|notice|unlicense)' || true)
    mit=$(printf '%s\n' "$files" | grep -iE '^licen[cs]e-mit' | head -n 1 || true)
    if [ -n "$mit" ] && printf '%s' "$license" | grep -qE '(^|[ (])MIT([ )]|$)'; then
      files=$mit
    fi
    echo
    echo
    echo "$name $version"
    echo "License: $license"
    if [ -z "$files" ]; then
      echo "(The crate has no license file.)"
    fi
    printf '%s\n' "$files" | while read -r file; do
      [ -n "$file" ] || continue
      echo
      cat "$dir/$file"
    done
  done
} > "$out"
echo "Wrote the Rust crates' license notices for $target to $out."

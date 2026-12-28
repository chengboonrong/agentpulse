#!/usr/bin/env bash
# Prints ios=true when the change from BASE to HEAD can affect the iOS app, its UI tests
# or CI, and ios=false only when Git lists every changed path and none of them can.
# Fails open: any Git error prints ios=true.
set -uo pipefail
base=${1:?usage: $0 <base-commit>}
list=$(mktemp)
trap 'rm -f "$list"' EXIT

# NUL-separated, so names are raw: without -z Git quotes non-ASCII and other unusual
# names ("ios/Caf\303\251.swift"), which would not match the patterns below.
if ! git diff --no-renames --name-only -z "$base" HEAD > "$list"; then
    echo "Cannot diff $base..HEAD; running iOS." >&2
    echo ios=true
    exit 0
fi

ios=false
while IFS= read -r -d '' path; do
    printf '%q\n' "$path" >&2
    if [[ $path =~ ^(ios/|link/|macos/|scripts/ci-ios\.sh$|scripts/ci-changes(-test)?\.sh$|\.github/workflows/ci\.yml$) ]]; then
        ios=true
    fi
done < "$list"
echo "ios=$ios"

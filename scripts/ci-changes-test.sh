#!/usr/bin/env bash
# Checks scripts/ci-changes.sh against one-commit changes in a scratch repository.
set -euo pipefail
gate=$(cd "$(dirname "$0")" && pwd)/ci-changes.sh
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
cd "$repo"
git init -q
git config user.email ci@example.invalid
git config user.name CI
mkdir -p ios docs
echo a > ios/Existing.swift
echo a > docs/existing.md
git add -A
git commit -qm base

failures=0
expect() { # expect <true|false> <description>; judges the last commit
    local got
    got=$("$gate" HEAD^ 2>/dev/null)
    if [[ $got == "ios=$1" ]]; then echo "ok    $got  $2"; else echo "FAIL  $got  $2 (want ios=$1)"; failures=$((failures + 1)); fi
}
add() { # add <expected> <path>
    mkdir -p "$(dirname "$2")"
    echo x > "$2"
    git add -A
    git commit -qm "add $2"
    expect "$1" "add $(printf '%q' "$2")"
}

add true  'ios/Café.swift'
add true  'ios/中文.swift'
add true  'ios/with space.swift'
add true  'ios/quote"d.swift'
add true  $'ios/tab\tname.swift'
add true  'link/Sources/AgentPulsePhone/Résumé.swift'
add true  'macos/Shared/Payload2.swift'
add true  'scripts/ci-ios.sh'
add true  'scripts/ci-changes.sh'
add true  '.github/workflows/ci.yml'
add false 'README.md'
add false 'site/Café.html'
add false 'crates/agentpulse-core/src/中文.rs'
add false 'docs/ios/notes.md'
add false 'iosx/file.txt'
add false $'docs/line\nios/x.md'

git rm -q ios/Existing.swift && git commit -qm delete
expect true 'delete ios/Existing.swift'
git mv docs/existing.md docs/moved.md && git commit -qm rename
expect false 'rename docs/existing.md to docs/moved.md'
git mv 'ios/Café.swift' 'docs/Café.swift' && git commit -qm rename-out
expect true 'rename ios/Café.swift out of ios/'
git commit -q --allow-empty -m empty
expect false 'empty commit'

got=$("$gate" 0000000000000000000000000000000000000000 2>/dev/null)
if [[ $got == ios=true ]]; then echo "ok    $got  unknown base"; else echo "FAIL  $got  unknown base"; failures=$((failures + 1)); fi

(( failures == 0 )) || { echo "$failures failed" >&2; exit 1; }

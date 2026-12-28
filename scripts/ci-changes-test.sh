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
check() { # check <expected> <description> <command...>
    local want=$1 what=$2 got
    shift 2
    got=$("$@" 2>/dev/null)
    if [[ $got == "ios=$want" ]]; then echo "ok    $got  $what"; else echo "FAIL  $got  $what (want ios=$want)"; failures=$((failures + 1)); fi
}
blob=$(echo x | git hash-object -w --stdin)
add() { # add <expected> <path>...: one commit adding every path, exactly as written
    local p
    for p in "${@:2}"; do git update-index --add --cacheinfo 100644,"$blob","$p"; done
    git commit -qm add
    check "$1" "add$(printf ' %q' "${@:2}")" "$gate" HEAD^
}

# iOS inputs, unknown paths and case variants run iOS.
add true  'ios/Café.swift'
add true  'ios/中文.swift'
add true  'ios/with space.swift'
add true  'ios/quote"d.swift'
add true  $'ios/tab\tname.swift'
add true  'link/Sources/AgentPulsePhone/Résumé.swift'
add true  'macos/Shared/Payload2.swift'
add true  'macos/project.yml'
add true  'macos/Widgets/Info.plist'
add true  'scripts/ci-ios.sh'
add true  'scripts/ci-changes.sh'
add true  'scripts/new-tool.sh'
add true  '.github/workflows/ci.yml'
add true  '.github/workflows/new.yml'
add true  '.gitattributes'
add true  'package.json'
add true  '.nvmrc'
add true  'NEW.md'
add true  'iosx/file.txt'
add true  'IOS/App/X.swift'
add true  'Docs/x.md'
add true  'Readme.md'
add true  'docs/a.md' 'ios/b.swift'
# Paths the iOS jobs never read skip it.
add false 'README.md'
add false 'README.zh-Hans.md'
add false 'Cargo.lock'
add false 'site/Café.html'
add false 'crates/agentpulse-core/src/中文.rs'
add false 'docs/ios/notes.md'
add false 'docs/.gitattributes'
add false $'docs/line\nios/x.md'
add false 'macos/README.md'
add false 'scripts/install.sh'
add false '.github/workflows/site.yml'
add false 'relay/src/x.ts' 'android/app/x.kt' 'docs/y.md'

git update-index --force-remove ios/Existing.swift && git commit -qm delete
check true 'delete ios/Existing.swift' "$gate" HEAD^
git update-index --force-remove docs/existing.md && git update-index --add --cacheinfo 100644,"$blob",docs/moved.md && git commit -qm rename
check false 'rename docs/existing.md to docs/moved.md' "$gate" HEAD^
git update-index --force-remove 'ios/Café.swift' && git update-index --add --cacheinfo 100644,"$blob",'docs/Café.swift' && git commit -qm rename-out
check true 'rename ios/Café.swift out of ios/' "$gate" HEAD^
git commit -q --allow-empty -m empty
check true 'empty change list' "$gate" HEAD^

# Faults: an unknown base, no temp file, an unreadable or truncated list.
check true 'unknown base' "$gate" 0000000000000000000000000000000000000000
check true 'no temp file' env TMPDIR=/nonexistent "$gate" HEAD^
git update-index --add --cacheinfo 100644,"$blob",docs/z.md && git commit -qm docs
check false 'docs-only commit used by the faults below' "$gate" HEAD^
faulty=$repo/.faulty.sh
# shellcheck disable=SC2016 # sed scripts, not shell expansions
sed 's#^path=""$#rm -f "$list"; path=""#' "$gate" > "$faulty"
check true 'list removed before reading' bash "$faulty" HEAD^
# shellcheck disable=SC2016
sed 's#> "\$list" ||#> /dev/null; printf "docs/a\\0docs/b" > "$list" ||#' "$gate" > "$faulty"
check true 'list ends mid-name' bash "$faulty" HEAD^

(( failures == 0 )) || { echo "$failures failed" >&2; exit 1; }

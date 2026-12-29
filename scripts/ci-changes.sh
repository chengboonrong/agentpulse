#!/usr/bin/env bash
# Prints ios=false only when Git lists a non-empty change from BASE to HEAD and every
# changed path is on SAFE: paths the iOS jobs never read. Anything else, including new,
# unknown or differently cased paths and any error, prints ios=true.
#
# The iOS jobs read ios/, link/, macos/ (Shared, AppIcon.icon, project.yml and
# Widgets/Info.plist via ios/project.yml and ios/check-localization.py),
# scripts/ci-ios.sh, the workflow, and root files (checkout reads .gitattributes,
# setup-node reads package.json, tools search upward for config). None of the SAFE
# paths is referenced by any of them.
set -uo pipefail
SAFE='^((android|assets|Casks|crates|design|docs|relay|research|site|\.impeccable)/.+|(ios|link|macos)/README\.md|scripts/(app-store-qr\.swift|bundle\.sh|check-site\.py|e2e-android-app\.sh|e2e-android\.sh|e2e-common\.sh|e2e-ios\.sh|e2e-phones\.sh|install\.sh)|\.github/workflows/site\.yml|README(\.[A-Za-z-]+)?\.md|DESIGN\.md|PRODUCT\.md|LICENSE-(APACHE|MIT)|Cargo\.(toml|lock))$'

run_ios() { echo "$1; running iOS." >&2; echo ios=true; exit 0; }
base=${1:?usage: $0 <base-commit>}
list=$(mktemp) || run_ios "Cannot create a temp file"
trap 'rm -f "$list"' EXIT

# NUL-separated, so names are raw: without -z Git quotes non-ASCII names.
git diff --no-renames --name-only -z "$base" HEAD > "$list" || run_ios "Cannot diff $base..HEAD"
[[ -s $list ]] || run_ios "Empty change list"
path=""
while IFS= read -r -d '' path; do
    printf '%q\n' "$path" >&2
    [[ $path =~ $SAFE ]] || run_ios "$(printf '%q' "$path") is not on the safe list"
    path=""
done < "$list" || run_ios "Cannot read the change list"
[[ -z $path ]] || run_ios "Change list ends mid-name"
echo ios=false

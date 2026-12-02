#!/bin/sh
# Install the latest signed release. Pass an applications directory to override /Applications.
set -eu

die() { printf 'error: %s\n' "$*" >&2; exit 1; }

[ "$#" -le 1 ] || die "usage: sh install.sh [applications-directory]"
[ "$(uname -s)" = Darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] ||
    die "AgentPulse requires Apple Silicon."
macos_version=$(sw_vers -productVersion)
[ "${macos_version%%.*}" -ge 14 ] || die "AgentPulse requires macOS 14 or later."

install_dir=${1:-/Applications}
mkdir -p -- "$install_dir"
install_dir=$(cd -- "$install_dir" && pwd -P)
app="$install_dir/AgentPulse.app"
require_fresh_install() {
    [ ! -e "$app" ] && [ ! -L "$app" ] || die "AgentPulse already exists at $app. Update it from the app or Homebrew."
}
require_fresh_install

work=$(mktemp -d "$install_dir/.agentpulse-install.XXXXXX")
mount="$work/mount"
mounted=0
cleanup() {
    if [ "$mounted" -eq 1 ]; then
        hdiutil detach -quiet "$mount" || hdiutil detach -quiet -force "$mount" || return 1
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

dmg="$work/AgentPulse.dmg"
curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
    --output "$dmg" https://github.com/chengboonrong/agentpulse/releases/latest/download/AgentPulse.dmg
spctl --assess --type open --context context:primary-signature "$dmg"
mkdir "$mount"
# hdiutil can be interrupted after mounting but before it returns.
mounted=1
if ! hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount" "$dmg"; then
    rmdir "$mount" 2>/dev/null && mounted=0
    die "Could not mount the AgentPulse disk image."
fi

staged="$work/AgentPulse.app"
ditto "$mount/AgentPulse.app" "$staged"
codesign --verify --deep --strict \
    -R='anchor apple generic and identifier "io.github.chengboonrong.AgentPulse" and certificate leaf[subject.OU] = M3M48TK6VE' \
    "$staged"
hdiutil detach -quiet "$mount"
mounted=0

require_fresh_install
mv -n "$staged" "$install_dir/"
[ ! -e "$staged" ] || die "Another install created $app."
printf 'Installed %s\n' "$app"

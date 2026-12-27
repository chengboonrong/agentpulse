#!/usr/bin/env bash
# Build once, then run the offline DEBUG fixtures on fresh simulators.
set -euo pipefail
cd "$(dirname "$0")/.."
export E2E_TELEMETRY_DISABLED=1 AGENT_DEVICE_NO_UPDATE_NOTIFIER=1

xcodebuild -version
sdk=$(xcrun --sdk iphonesimulator --show-sdk-version)
echo "iOS Simulator SDK $sdk"
xcrun --sdk watchsimulator --show-sdk-path
xcrun simctl list runtimes

# Some runtimes support only a subset of devices. Pick the newest compatible
# pair, keeping the iPad wide enough for the three-column landscape layout.
devices=$(xcrun simctl list runtimes -j | jq -er --arg sdk "$sdk" '
    def version: split(".") | map(tonumber) | .[:2];
    [.runtimes[] | select(.isAvailable and .platform == "iOS")
     | select((.version | version) <= ($sdk | version))
     | first(.supportedDeviceTypes[] | select(.name | test("^iPhone [0-9]+ Pro$"))) as $phone
     | first(.supportedDeviceTypes[] | select(.name | startswith("iPad Pro 11-inch"))) as $pad
     | {version: (.version | version), ids: [.identifier, $phone.identifier, $pad.identifier]}]
    | max_by(.version) // error("No compatible iOS runtime with iPhone Pro and 11-inch iPad Pro")
    | .ids | @tsv')
read -r runtime phone pad <<< "$devices"
echo "Selected $runtime, $phone, $pad"

python3 ios/check-localization.py
npm ci --prefix ios/e2e --no-audit --no-fund
if [[ ${1:-both} == ipad ]]; then
    unset AGENTPULSE_ORIENTATION_APP
    project=ios/AgentPulsePhone.xcodeproj
    build=target/ios
    xcodegen generate --spec ios/project.yml --project ios
else
    # The iPhone harness reads foreground scene orientation in a disposable
    # Debug build. Keep the normal local project and app untouched.
    build=$(mktemp -d "${TMPDIR:-/tmp}/agentpulse-orientation.XXXXXX")
    export AGENTPULSE_ORIENTATION_PROJECT="${build##*/}"
    project="ios/$AGENTPULSE_ORIENTATION_PROJECT.xcodeproj"
    trap 'rm -rf "$build"' EXIT
    [[ ! -e "$project" && ! -L "$project" ]] || exit 1
    trap 'rm -rf "$project" "$build"' EXIT
    xcodegen generate --spec ios/e2e/iphone.yml --project-root ios --project ios
    export AGENTPULSE_ORIENTATION_APP="$build/Build/Products/Debug-iphonesimulator/AgentPulse.app"
fi
echo "Building AgentPulse (Debug) for iOS Simulator"
xcodebuild -quiet -project "$project" -scheme AgentPulse -configuration Debug \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath "$build" -jobs 2 ARCHS="$(uname -m)" build

# Temporary diagnostic for the iPhone suite: which reads fell back to the XCTest
# runner, when it bound the app, and whether a slow snapshot penalized it.
# Prints allowlisted marker names and categorical fields only, never raw lines.
runner_markers() {
    echo "iPhone runner markers (UTC offset as logged)"
    find "$1" -name runner.log -exec awk '
        match($0, /AGENT_DEVICE_RUNNER_(LISTENER_READY|COMMAND_(ACCEPTED|COMPLETED|FAILED)|(HOST_)?ACTIVATE[A-Z_]*|TARGET_CACHE_[A-Z]+|SNAPSHOT_[A-Z_]+|PRIVATE_AX_[A-Z_]+|MAIN_THREAD_WORK_[A-Z]+|ABANDONED_WORK_DRAINED|SYSTEM_MODAL_PROBE_[A-Z]+|SYNTHESIZED_DISPATCH)/) {
            if (/ command=appState /) { probes++; next }
            line = $2 " " substr($0, RSTART + 20, RLENGTH - 20)
            for (i = 3; i <= NF; i++)
                if ($i ~ /^(command|ok|state|priorState|reason|backend|tier|operation|slice|kind|stage|nodes|elapsedMs|orientation)=[A-Za-z0-9_.-]+$/) line = line " " $i
            if (++count <= 160) print line
        }
        END { print "markers=" count + 0 " appState=" probes + 0 }' {} +
}

run_suite() (
    suite=$1
    minimum=$2
    work=$(mktemp -d "${TMPDIR:-/tmp}/agentpulse-ios.XXXXXX")
    export AGENT_DEVICE_STATE_DIR="$work"
    sim=""
    cleanup() {
        local status=$?
        if [[ "$suite" == iphone ]]; then runner_markers "$work" || true; fi
        ios/e2e/node_modules/.bin/agent-device daemon stop --clean || status=1
        if [[ -n "$sim" ]]; then
            xcrun simctl shutdown "$sim" 2>/dev/null || true
            xcrun simctl delete "$sim" || status=1
        fi
        rm -rf "$work"
        exit "$status"
    }
    trap cleanup EXIT

    sim=$(xcrun simctl create "AgentPulse $suite" "$3" "$runtime")
    if [[ "$suite" == iphone ]]; then
        export AGENTPULSE_IPHONE="$sim"
    else
        export AGENTPULSE_IPAD="$sim"
    fi

    echo "Running $suite on $sim"
    xcrun simctl bootstatus "$sim" -b | tail -n 5
    # bootstatus can finish with hundreds of tasks still queued on a hosted
    # runner (actions/runner-images#15553). Let the boot storm subside before XCTest.
    if [[ ${GITHUB_ACTIONS:-} == true ]]; then
        deadline=$((SECONDS + 720))
        while (( SECONDS < deadline )); do
            load=$(sysctl -n vm.loadavg | awk '{print int($2)}')
            echo "One-minute load after boot: $load"
            (( load < 40 )) && break
            sleep 15
        done
    fi
    # Cold hosted simulators can take longer than e2e's 5s to read the first screen.
    output=".e2e/ci-$suite"
    npm --prefix ios/e2e run "test:$suite" -- --retries 0 --action-timeout 90000 \
        --assertion-timeout 30000 --output "$output" || {
        result=$?
        for trace in ios/e2e/"$output"/results/*/trace.md; do
            if [[ -f "$trace" ]]; then head -n 90 "$trace"; fi
        done
        exit "$result"
    }
    # e2e can exit successfully with skipped tests.
    jq -er --argjson minimum "$minimum" '
        (.run.results[] | select(.selected) | "\(.status)  \(.titlePath | join(" "))"),
        (.run.summary | if .passed >= $minimum and .passed == .selected then .
         else error("Expected at least \($minimum) tests and no skips: \(.)") end)' \
        "ios/e2e/$output/report.json"
)

case "${1:-both}" in
    iphone) run_suite iphone 1 "$phone" ;;
    ipad) run_suite ipad 3 "$pad" ;;
    both) run_suite iphone 1 "$phone"; run_suite ipad 3 "$pad" ;;
    *) echo "Usage: $0 [iphone|ipad]" >&2; exit 2 ;;
esac

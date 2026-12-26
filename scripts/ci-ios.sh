#!/usr/bin/env bash
# Build once, then run the offline DEBUG fixtures on two fresh simulators.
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
xcodegen generate --spec ios/project.yml --project ios

run_suite() (
    suite=$1
    minimum=$2
    work=$(mktemp -d "${TMPDIR:-/tmp}/agentpulse-ios.XXXXXX")
    export AGENT_DEVICE_STATE_DIR="$work"
    sim=""
    cleanup() {
        local status=$?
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
        echo "Building AgentPulse (Debug) for iOS Simulator"
        xcodebuild -quiet -project ios/AgentPulsePhone.xcodeproj -scheme AgentPulse -configuration Debug \
            -destination "platform=iOS Simulator,id=$sim" -derivedDataPath target/ios -jobs 2 build
    else
        export AGENTPULSE_IPAD="$sim"
    fi

    echo "Running $suite on $sim"
    xcrun simctl bootstatus "$sim" -b | tail -n 5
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

run_suite iphone 1 "$phone"
run_suite ipad 3 "$pad"

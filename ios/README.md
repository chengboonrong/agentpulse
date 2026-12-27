# iPhone, iPad and Apple Watch apps

The AgentPulse iPhone and iPad app and its home-screen widgets (SwiftUI, iOS 17+), the phone side of
[docs/mobile.md](../docs/mobile.md). Local builds are for the simulator, with no team;
TestFlight builds come from `fastlane beta` (below).

| Path | What |
|---|---|
| `project.yml` | XcodeGen spec. The generated `AgentPulsePhone.xcodeproj` is not committed. |
| `App/` | The app: Macs list, a Mac's view, a session's view (iPad), Pair (VisionKit scanner, or a paste field where there is no camera), the `agentpulse://pair` link, DEBUG fixtures. |
| `check-localization.py` | Verifies that every shipped iOS string has `en`, `zh-Hans`, `zh-Hant`, `ja`, and `ms` translations with matching format placeholders. |
| `e2e/` | UI tests of the iPad and iPhone layouts on the fixtures ([below](#ui-tests-ipad-and-iphone-layouts)). |
| `Notifications/` | Notification service extension: decrypts alert text using the shared pairings and Keychain. |
| `Widget/` | Small and medium widgets for the first paired Mac: `GET down` every 15 minutes through the relay, else the last stored state, always "as of". |

The iOS targets are `AgentPulse` (app), `AgentPulseWidget` (widgets), and
`AgentPulseNotifications` (notification service extension). The app and widgets use
`macos/Shared/` (the widget payload and views); all three use `link/`'s `AgentPulsePhone`
(pairing, the relay, the direct connection, the store in the App Group
`group.io.github.chengboonrong.AgentPulse` with the secrets in the Keychain under that group).

## Apple Watch

The iPhone app embeds `AgentPulseWatch` and `AgentPulseWatchWidget` (watchOS 10+).
The watch shows the first Mac paired in AgentPulse on its companion iPhone. The app
shows agent counts, estimated cost and the sprint runner. Add the rectangular
AgentPulse widget to the Smart Stack or a watch face that supports it. The widget
shows a still frame and gives agents that need attention priority.

The iPhone forwards its last accepted snapshot via Watch Connectivity. Opening the
watch app or pulling to refresh asks a reachable iPhone for an update. The watch app
and widget share the last snapshot on the watch, and mark it last known after the
existing 75-minute widget age limit. WidgetKit controls refresh timing.

For Simulator testing, pair an iPhone and a watchOS simulator and build the `AgentPulse`
scheme. Its build products include the watch app in `Debug-watchsimulator`. For device
signing, enable the existing App Group on both Watch App IDs,
`io.github.chengboonrong.AgentPulse.phone.watchkitapp` and
`io.github.chengboonrong.AgentPulse.phone.watchkitapp.Widgets`.

## Build and run in the simulator

```sh
xcodegen generate --spec ios/project.yml --project ios
UDID=$(xcrun simctl create "AgentPulse Test" com.apple.CoreSimulator.SimDeviceType.iPhone-18-Pro com.apple.CoreSimulator.SimRuntime.iOS-27-0)
xcrun simctl boot $UDID
xcodebuild -project ios/AgentPulsePhone.xcodeproj -scheme AgentPulse \
    -destination "platform=iOS Simulator,id=$UDID" -derivedDataPath target/ios build
xcrun simctl install $UDID target/ios/Build/Products/Debug-iphonesimulator/AgentPulse.app
xcrun simctl launch $UDID io.github.chengboonrong.AgentPulse.phone
```

For an iPad, create the simulator from an iPad device type instead (`xcrun simctl list
devicetypes | grep iPad`), for example
`com.apple.CoreSimulator.SimDeviceType.iPad-Pro-11-inch-M5-16GB`, or pick an existing one by
name: `-destination "platform=iOS Simulator,name=iPad Pro 11-inch (M5)"`. One build runs on
both.

The simulator has no camera, so Pair shows a paste field. A relay at `http://localhost` is
allowed for testing; anything else must be `https`.

## iPad layout

At compact width (iPhone, and an iPad app in Slide Over or a narrow Split View) the app is
the iPhone flow: Macs, then a Mac pushed on top. At regular width (iPad full screen, wide
Split View, Stage Manager) it is a three-column `NavigationSplitView`: the Macs, the
selected Mac (the first one until you choose), and the session selected in that Mac's
list. In portrait the Macs column opens from the sidebar button. The selected Mac stays
selected across size changes. iPhone runs in portrait and landscape; iPad in all four
orientations, which multitasking requires. The widgets are the same small and medium
views on both.

## Fixtures (Debug builds only)

`xcrun simctl launch $UDID io.github.chengboonrong.AgentPulse.phone -AgentPulseFixture <name>`
shows a screen from fixture data without network: `macs`, `mac`, `mac-old-format`,
`mac-new-format`, `mac-update`, `session` (a selected session, shown in its column on
iPad), `settings`, `notifications`, `notifications-denied`, `notifications-undetermined`,
`pair-confirm`, `pair-code`, `empty`. `xcrun simctl ui $UDID appearance dark` for dark mode,
`xcrun simctl io $UDID screenshot <png>` to capture.

## UI tests (iPad and iPhone layouts)

Run `scripts/ci-ios.sh` from the repo root to reproduce CI with Xcode 26.4+, iOS and
watchOS simulator SDKs, an iOS runtime, XcodeGen, jq and Node 26. It checks localization,
builds once and runs both suites on fresh simulators, one at a time. Pass `iphone`
or `ipad` to run just that suite, as the two CI runners do. After a failed suite,
`ios/e2e/.e2e/ci-<suite>/` holds the e2e trace and, in `runner/`, agent-device's full runner
log; CI keeps that directory for 7 days as the `ios-<suite>-failure-<attempt>` artifact.

`e2e/` is an [e2e](https://github.com/e2e-inc/e2e) project that checks the layouts on
the fixtures, with locators only (no model, no network). It needs Node 22.22.3+ or 24.8+,
and the Debug build above in `target/ios`, which each test installs. The targets name the
`iPad Pro 11-inch (M5)` and `iPhone 18 Pro` simulators by default. Override them with
`AGENTPULSE_IPAD` and `AGENTPULSE_IPHONE` (names or UDIDs from `xcrun simctl list devices`).

```sh
cd ios/e2e && npm ci
npx e2e doctor
npm run test:ipad      # portrait: Mac + session column; landscape: all three columns
npm run test:iphone    # compact: the Macs list pushes a Mac
npm run test:ipad -- --video   # MP4 per test in .e2e/results/<test>/attempt-1/video/
```

The CLI sends anonymous usage data; `E2E_TELEMETRY_DISABLED=1` turns it off.

## End to end

```sh
AGENTPULSE_E2E_PORT=8797 scripts/e2e-ios.sh
```

Runs the Mac side of `scripts/e2e-phones.sh` (throwaway keychain, the e2e driver, a local
relay), builds and installs the Debug app in a new simulator, pairs through the relay,
waits until the Mac sees the app's `seen` and its direct connection, screenshots the Mac
view (`target/e2e-ios.png`), then relaunches the app with the DEBUG-only
`-AgentPulseE2ERemove YES` to remove the Mac and checks that the Mac deleted the pairing at
the relay. The simulator is deleted at the end. The link goes in as the DEBUG-only
launch argument `-AgentPulseE2ELink`, because `simctl openurl` makes the simulator ask
"Open in AgentPulse?", and `-AgentPulseE2EAutoConfirm YES` skips the app's own question;
all three are compiled out of Release builds.

## TestFlight

```sh
export APP_STORE_CONNECT_API_KEY_KEY_ID=<key id>
export APP_STORE_CONNECT_API_KEY_ISSUER_ID=<issuer id>
export APP_STORE_CONNECT_API_KEY_KEY_FILEPATH=~/.appstoreconnect/private_keys/AuthKey_<key id>.p8
cd ios && fastlane beta
```

`fastlane/Fastfile` archives the Release app with automatic signing for the team in
`macos/signing.local` (or `AGENTPULSE_TEAM_ID`), using the workspace version from
`Cargo.toml` and the latest TestFlight build number for that version + 1, writes the `.ipa` to `target/ios/`
and uploads it. The API key needs the App Manager or Admin role. One-time setup in the
developer portal and App Store Connect: the App Group above registered on the team and
ticked on both App IDs (`io.github.chengboonrong.AgentPulse.phone` and `.phone.Widgets`),
and an App Store Connect app record for the first bundle id. The app declares
`ITSAppUsesNonExemptEncryption = NO`: it only uses the system's CryptoKit.

## App Store

With the same API key exported, after `fastlane beta` has a build for the version and it
has finished processing:

```sh
cd ios && fastlane listing   # text in fastlane/metadata/, screenshots in fastlane/screenshots/
cd ios && fastlane submit    # attach the version's latest TestFlight build, submit for review
```

The App Store version is named after the `Cargo.toml` version; `listing` renames the
editable one to match. The listing's primary language is en-GB. Screenshots are the Debug
fixtures (above) on an iPhone 6.9" and an iPad 13" simulator, light and dark, with
`xcrun simctl status_bar <udid> override --time 9:41`. Release after approval is manual
("Release This Version"). Age rating, App Privacy ("Data Not Collected"), pricing (Free)
and content rights are set once in App Store Connect; the privacy policy is
`site/privacy.html`.

## Push notifications on real devices

One-time setup in the Apple developer portal:

- Enable Push Notifications on the app App ID,
  `io.github.chengboonrong.AgentPulse.phone`.
- Register the extension App ID,
  `io.github.chengboonrong.AgentPulse.phone.Notifications`, and enable the same
  App Group, `group.io.github.chengboonrong.AgentPulse`, on it by hand in the portal.
- Under Keys, create an APNs authentication key, enable Apple Push Notifications
  service (APNs), and download the `.p8` file. Record its key ID and your team ID.
- Regenerate provisioning profiles for the app and extension (automatic signing
  handles this for TestFlight).

Configure the relay's `APNS_KEY_P8`, `APNS_KEY_ID`, `APNS_TEAM_ID` and
`APNS_TOPIC` secrets; the topic is the app bundle id. See
[Push gateway](../docs/mobile.md#push-gateway) for the gateway protocol.
Debug builds use `development`. TestFlight and App Store builds use `production`,
because export rewrites `aps-environment`. The `development` value in the app
entitlements file is intended. A Release build run from Xcode must not be used to
test alerts: development signing gives it a sandbox token while the app sends
`production`.

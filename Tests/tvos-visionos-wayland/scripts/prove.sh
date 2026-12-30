#!/usr/bin/env bash
# Build tip apps, install on simulator, screenshot evidence.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REPO="$(cd "$ROOT/../.." && pwd)"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode-27.2.app/Contents/Developer}"
PLATFORM="${1:-tvos}"
EVIDENCE="${REPO}/docs/evidence/carol-tvos-visionos-wayland"
ARTIFACTS="${ARTIFACTS:-/opt/cursor/artifacts}"
mkdir -p "$EVIDENCE" "$ARTIFACTS"

build_tip_lib() {
  local target="$1" sdk="$2"
  (
    cd "$ROOT/tip-compositor"
    SDKROOT="$(xcrun --sdk "$sdk" --show-sdk-path)" \
      cargo build --release --target "$target"
  )
}

gen_project() {
  (cd "$ROOT" && xcodegen generate)
}

case "$PLATFORM" in
  tvos)
    build_tip_lib aarch64-apple-tvos-sim appletvsimulator
    gen_project
    UDID="$(xcrun simctl list devices available | sed -n 's/.*Apple TV 4K (4th generation) (\([A-F0-9-]*\)).*/\1/p' | head -1)"
    if [[ -z "${UDID}" ]]; then
      UDID="$(xcrun simctl create 'Wawona Tip Apple TV' 'com.apple.CoreSimulator.SimDeviceType.Apple-TV-4K-3rd-generation-4K' 'com.apple.CoreSimulator.SimRuntime.tvOS-27-2')"
    fi
    echo "Using tvOS UDID=$UDID"
    xcrun simctl boot "$UDID" 2>/dev/null || true
    DERIVED="$ROOT/build/DerivedData-tv"
    rm -rf "$DERIVED"
    xcodebuild \
      -project "$ROOT/WawonaTvVisionTip.xcodeproj" \
      -scheme WawonaTvTip \
      -destination "platform=tvOS Simulator,id=$UDID" \
      -derivedDataPath "$DERIVED" \
      -configuration Debug \
      CODE_SIGNING_ALLOWED=NO \
      build | tee "$EVIDENCE/tvos-xcodebuild.log" | tail -40
    APP="$(find "$DERIVED" -name 'WawonaTvTip.app' -type d | head -1)"
    test -n "$APP"
    xcrun simctl install "$UDID" "$APP"
    xcrun simctl launch "$UDID" com.aspauldingcode.WawonaTvTip || true
    sleep 3
    xcrun simctl io "$UDID" screenshot "$EVIDENCE/tvos-tip-present.png"
    cp "$EVIDENCE/tvos-tip-present.png" "$ARTIFACTS/tvos-tip-present.png"
    echo "tvOS screenshot -> $EVIDENCE/tvos-tip-present.png"
    ;;
  visionos)
    build_tip_lib aarch64-apple-visionos-sim xrsimulator
    gen_project
    UDID="$(xcrun simctl list devices available | sed -n 's/.*Apple Vision Pro (\([A-F0-9-]*\)).*/\1/p' | head -1)"
    if [[ -z "${UDID}" ]]; then
      UDID="$(xcrun simctl create 'Wawona Tip Vision' 'com.apple.CoreSimulator.SimDeviceType.Apple-Vision-Pro' 'com.apple.CoreSimulator.SimRuntime.xrOS-27-2' 2>/dev/null || true)"
    fi
    if [[ -z "${UDID}" ]]; then
      echo "No visionOS simulator runtime/device yet" >&2
      exit 2
    fi
    echo "Using visionOS UDID=$UDID"
    xcrun simctl boot "$UDID" 2>/dev/null || true
    DERIVED="$ROOT/build/DerivedData-vision"
    rm -rf "$DERIVED"
    xcodebuild \
      -project "$ROOT/WawonaTvVisionTip.xcodeproj" \
      -scheme WawonaVisionTip \
      -destination "platform=visionOS Simulator,id=$UDID" \
      -derivedDataPath "$DERIVED" \
      -configuration Debug \
      CODE_SIGNING_ALLOWED=NO \
      build | tee "$EVIDENCE/visionos-xcodebuild.log" | tail -40
    APP="$(find "$DERIVED" -name 'WawonaVisionTip.app' -type d | head -1)"
    test -n "$APP"
    xcrun simctl install "$UDID" "$APP"
    xcrun simctl launch "$UDID" com.aspauldingcode.WawonaVisionTip || true
    sleep 3
    xcrun simctl io "$UDID" screenshot "$EVIDENCE/visionos-tip-present.png"
    cp "$EVIDENCE/visionos-tip-present.png" "$ARTIFACTS/visionos-tip-present.png"
    echo "visionOS screenshot -> $EVIDENCE/visionos-tip-present.png"
    ;;
  *)
    echo "usage: $0 tvos|visionos" >&2
    exit 1
    ;;
esac

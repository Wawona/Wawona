#!/bin/bash
set -eu
sdk=$(xcrun --sdk iphonesimulator --show-sdk-path)
platform=$(xcrun --sdk iphonesimulator --show-sdk-platform-path)
xcrun --sdk iphonesimulator swiftc -j 1 -sdk "$sdk" -target arm64-apple-ios17.0-simulator -parse-as-library -emit-library -F "$platform/Developer/Library/Frameworks" -L "$platform/Developer/usr/lib" -I "$platform/Developer/usr/lib" -lXCTestSwiftSupport -module-cache-path "$2/modules" "$1" -o "$2/Tests.dylib"

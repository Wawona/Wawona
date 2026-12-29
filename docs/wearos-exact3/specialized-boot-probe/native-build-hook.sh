# Temporary test hook, after the UNCHANGED production plan flag selection
# and native product link emission, before ANY original cdylib/Kotlin packaging.
(
    set -e
    test "$abi" = x86_64
    test "$use_core" = 1
    test "$profile" = host-dev
    test "$has_page" = 0
    test "$has_ibc" = 1
    test -n "$links" && test -s "$links"
    case " $rustflags " in *" --cfg exact_core_product "*) ;; *) exit 1;; esac
    case " $rustflags " in *" --cfg exact_page "*) exit 1;; *) ;; esac
    out="$EXACT_PRODUCT_PROBE_OUT"
    test -d "$out" && test -f "$out/wear-platform-identity.patch"
    test "$(git -C "$root" write-tree)" = 4d4c6d36070de7399cb65ab62c7bd7c5dc3cb6b0
    cp "$links" "$out/core-links.rs"
    cp "$stage/plan-flags" "$out/plan-flags"
    cp "$stage/assets/app.plan" "$out/app.plan"
    cp "$stage/assets/app.ibc" "$out/app.ibc"
    printf '%s\n' "$rustflags" > "$out/canonical-rustflags.txt"
    printf '%s\n' "$link_cfg" > "$out/canonical-link-cfg.txt"
    printf '%s\n' "$cargo_feature_flags" > "$out/canonical-features.txt"
    printf 'has_page=%s has_ibc=%s abi=%s profile=%s\n' "$has_page" "$has_ibc" "$abi" "$profile" | tee "$out/canonical-selection.txt"
    export "CARGO_TARGET_${target_upper}_LINKER=$clang" \
        "CC_${target_env}=$clang" "AR_${target_env}=$ar_bin" \
        EXACT_CORE_LINKS="$out/core-links.rs" CARGO_TARGET_DIR="$out/cargo" \
        RUSTFLAGS="$rustflags --cfg exact_product_boot_probe"
    for variant in baseline fixed; do
        if [ "$variant" = fixed ]; then
            # Apply only the already-reviewed two-line correction. The test
            # module append remains unstaged; compute exact PRODUCT tree.
            git -C "$root" apply --cached --check "$out/wear-platform-identity.patch"
            git -C "$root" apply --check "$out/wear-platform-identity.patch"
            git -C "$root" apply --cached "$out/wear-platform-identity.patch"
            git -C "$root" apply "$out/wear-platform-identity.patch"
            test "$(git -C "$root" write-tree)" = c6e917380aa29140d4f900f40a2b0b53305cc1a6
        fi
        git -C "$root" write-tree > "$out/$variant-source-tree.txt"
        # Intentional same word splitting and native target/feature set as
        # canonical cargo build; only a diagnostic executable, not an APK.
        cargo build --locked --manifest-path "$root/Cargo.toml" --profile "$profile" \
            --config "profile.${profile}.strip=false" -p exact-android $cargo_feature_flags \
            --target "$rust_target" --example exact_wear_product_boot_probe
        cp "$CARGO_TARGET_DIR/$rust_target/$profile/examples/exact_wear_product_boot_probe" "$out/probe-$variant"
        check_nm="$ndk/toolchains/llvm/prebuilt/$ndk_host/bin/llvm-nm"
        "$check_nm" --defined-only "$out/probe-$variant" > "$out/$variant-symbols.txt"
        ! grep -F Java_exact_android_PageNative_ "$out/$variant-symbols.txt"
    done
    (cd "$out" && sha256sum probe-baseline probe-fixed app.plan app.ibc core-links.rs > probe-inputs.sha256)
)
exit 0

//! Wawona's build and repository tasks: `cargo xtask <command>`.

mod android_run;
mod appium;
mod artifact;
mod backend;
mod bench_mac;
mod ci;
mod deps;
mod exact_agent;
mod exact_host;
mod exact_source;
mod gen;
mod gate;
mod gfx;
mod graph;
mod install;
mod ios_dev;
mod lab;
mod macho;
mod package;
mod parity;
mod product;
mod proof_mac;
mod prove;
mod secrets;
mod ship;
mod slices;
mod testflight;
mod tip;
mod toolchain;
#[path = "../../native_link.rs"]
mod native_link;
mod tools;
mod ui_matrix;
mod util;
mod verify;
mod wlcs;
mod wlcs_run;
mod workspace;
mod xcode;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "cargo xtask", about = "Wawona build and repository tasks")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Build libwawona for one slice into .build/backend/<slice>.
    Backend(backend::Args),
    /// Fetch prebuilt dependency slices into .deps (or pack/push them in CI).
    #[command(args_conflicts_with_subcommands = true)]
    Deps {
        #[command(subcommand)]
        cmd: Option<deps::Cmd>,
        #[command(flatten)]
        get: deps::GetArgs,
    },
    /// Build an app via Exact bun host (simulator unless --device).
    Build(product::Args),
    /// Build Exact tip then launch. macOS / Apple sims / Wear / Android. `--no-rebuild` skips the build.
    Run(product::RunArgs),
    /// Contract UI loop: Exact rebuild + open. No deps, no libwawona, no backend.
    /// Edit `exact/apps/wawona/app.contract` (and `modules/apple`), then `cargo ui`.
    Ui(product::UiArgs),
    /// Exact agent driver (bun under cargo). Drive or grade Exact Contract UI. Never computer-use.
    #[command(subcommand)]
    Agent(exact_agent::Cmd),
    /// Run tests: rust, ios (Exact host) or android.
    Test(product::Args),
    /// Validate the committed Exact 3 handoff and emit the full framework SHA.
    ExactSourcePin,
    /// Write `.deps/macosx/dyld_library_path` from the shared `lib_dirs` reader.
    WriteSliceDyld,
    /// Run `cargo test` with the host slice on the linker and the dynamic loader.
    /// Arguments after `--` are cargo test arguments.
    RustTest {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        cargo_args: Vec<String>,
    },
    /// Archive via Exact IPA/AAB (Fastlane consumes the IPA).
    Archive(product::ArchiveArgs),
    /// Mode B wrappers and the macOS DMG.
    #[command(subcommand)]
    Package(package::Cmd),
    /// Repository gates (`--list` names them).
    Verify(verify::Args),
    /// Verification findings: emit one, or summarize them.
    #[command(subcommand)]
    Report(verify::report::Cmd),
    /// The Appium UI suite and its offline checks.
    #[command(subcommand)]
    Appium(appium::Cmd),
    /// Policy gates on built apps and archives (graphics matrix, Mode A/B firewall, size).
    #[command(subcommand)]
    Artifact(artifact::Cmd),
    /// GitHub Actions bookkeeping.
    #[command(subcommand)]
    Ci(ci::Cmd),
    /// Prepare optional path crates if present (retired coreutils/waypipe; libghostty).
    #[command(subcommand)]
    Workspace(workspace::Cmd),
    /// Regenerate committed files from their sources.
    #[command(subcommand)]
    Gen(gen::Cmd),
    /// Run one Verification report lane (`--help` lists them).
    Prove(prove::Args),
    /// Runtime smokes and lab drives of a built product.
    #[command(subcommand)]
    Lab(lab::Cmd),
    /// Release secrets: check, run a command with them, sync to GitHub, fastlane match, rulesets.
    #[command(subcommand)]
    Secrets(secrets::Cmd),
    /// Install the Release macOS build to /Applications with its launch agents, Mode B helper and CLI wrappers.
    Install {
        /// The Wawona.app to install (default: this checkout's Release build).
        #[arg(long)]
        app: Option<std::path::PathBuf>,
    },
    /// Remove what `install` put on this Mac and restore Aqua.
    Uninstall {
        #[arg(long, hide = true)]
        privileged: bool,
    },
    /// The host-PATH wrappers for the executables bundled in Wawona.app.
    #[command(subcommand)]
    Cli(install::Cli),
    /// Build (when stale), check and clean-launch the tip app every UI proof uses.
    Tip(tip::Args),
    /// Legacy Xcode build-phase shims (no-op / backend staging after Exact cutover).
    #[command(subcommand)]
    Xcode(xcode::Cmd),
    /// Mac rootless / freshness proof (fail closed).
    #[command(subcommand)]
    Proof(proof_mac::Cmd),
    /// Mac present benches (JSON artifacts).
    #[command(subcommand)]
    Bench(bench_mac::Cmd),
    /// Repository graphs (G1 file ledger).
    #[command(subcommand)]
    Graph(graph::Cmd),
    /// Forced Vulkan ICD builds (KosmicKrisp / MoltenVK).
    #[command(subcommand)]
    Gfx(gfx::Cmd),
    /// Per-product compile + link gates (slim host-Wayland).
    #[command(subcommand)]
    Gate(gate::Cmd),
    /// Ship channels: matrix, downloads manifest, preflight.
    #[command(subcommand)]
    Ship(ship::Cmd),
    /// Seed `$HOME/.ios-sdks/iPhoneOS.sdk` for zero-local-Xcode iOS builds.
    SetupSdk,
    /// Retired: refused. Use `cargo xtask tip ios` (Exact host). No objc2 IPA.
    IosDev,
    /// Build `libwawona.a` for Exact / Fastlane App Store CI (no UIKit host).
    IosStaticlib,
    /// Capture and verify cross-platform UI matrix evidence (pure Rust, replaces Python script).
    UiMatrix(ui_matrix::Args),
}

fn main() -> Result<()> {
    if let Some(r) = tools::dispatch() {
        return r;
    }
    match Cli::parse().cmd {
        Cmd::Backend(a) => backend::main(a),
        Cmd::Deps { cmd, get } => deps::main(cmd.unwrap_or(deps::Cmd::Get(get))),
        Cmd::Build(a) => product::build(a),
        Cmd::Run(a) => product::run_app(a),
        Cmd::Ui(a) => product::ui(a),
        Cmd::Agent(c) => exact_agent::main(c),
        Cmd::ExactSourcePin => exact_source::print_pin(),
        Cmd::WriteSliceDyld => deps::write_dyld_library_path_sidecar(&util::root().join(".deps/macosx")),
        Cmd::Test(a) => product::test(a),
        Cmd::RustTest { cargo_args } => rust_test(cargo_args),
        Cmd::Archive(a) => product::archive(a),
        Cmd::Package(c) => package::main(c),
        Cmd::Verify(a) => verify::main(a),
        Cmd::Report(c) => verify::report::main(c),
        Cmd::Appium(c) => appium::main(c),
        Cmd::Artifact(c) => artifact::main(c),
        Cmd::Ci(c) => ci::main(c),
        Cmd::Workspace(c) => workspace::main(c),
        Cmd::Gen(c) => gen::main(c),
        Cmd::Prove(a) => prove::main(a),
        Cmd::Lab(c) => lab::main(c),
        Cmd::Secrets(c) => secrets::main(c),
        Cmd::Install { app } => install::install(app),
        Cmd::Uninstall { privileged } => install::uninstall(privileged),
        Cmd::Cli(c) => install::cli(c),
        Cmd::Tip(a) => tip::main(a),
        Cmd::Xcode(c) => xcode::main(c),
        Cmd::Proof(c) => proof_mac::run_cmd(proof_mac::Args { cmd: c }),
        Cmd::Bench(c) => bench_mac::run_cmd(bench_mac::Args { cmd: c }),
        Cmd::Graph(c) => graph::main(c),
        Cmd::Gfx(c) => gfx::run(gfx::Args { cmd: c }),
        Cmd::Gate(c) => gate::main(c),
        Cmd::Ship(c) => ship::main(c),
        Cmd::SetupSdk => ios_dev::setup_sdk(),
        Cmd::IosDev => ios_dev::ios_dev(),
        Cmd::IosStaticlib => ios_dev::ios_staticlib(),
        Cmd::UiMatrix(a) => ui_matrix::main(a),
    }
}

fn rust_test(cargo_args: Vec<String>) -> Result<()> {
    backend::host_cargo_test(&cargo_args)
}

#[cfg(test)]
mod native_link_tests {
    #[test]
    fn wrong_architecture_is_rejected() {
        let mut header = [0u8; 8];
        header[0..4].copy_from_slice(&0xfeed_facfu32.to_le_bytes());
        header[4..8].copy_from_slice(&0x0100_0007u32.to_le_bytes());
        let arch = crate::native_link::macho_arch(&header).unwrap();
        assert!(crate::native_link::require_arch("aarch64", arch).is_err());
    }

    /// Real LC_ID_DYLIB layout: no dependency on an old laptop's Nix slice.
    #[test]
    fn dylib_install_name_handles_relative_id_and_truncation() {
        let id = b"@rpath/libfixture.1.dylib\0";
        let command_size = (24 + id.len() + 7) & !7;
        let mut image = vec![0u8; 32 + command_size];
        for (offset, value) in [
            (0, 0xfeed_facfu32),
            (4, 0x0100_000c),
            (12, 6),
            (16, 1),
            (20, command_size as u32),
            (32, 0xd),
            (36, command_size as u32),
            (40, 24),
        ] {
            image[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        image[56..56 + id.len()].copy_from_slice(id);
        assert_eq!(crate::native_link::dylib_install_name(&image).as_deref(), Some("@rpath/libfixture.1.dylib"));
        assert_eq!(crate::native_link::dylib_install_name(&image[..image.len() - 1]), None);
    }

    #[test]
    fn unmanaged_prefixes_are_rejected() {
        assert!(crate::native_link::reject_unmanaged_prefix("/opt/homebrew/lib").is_err());
        assert!(crate::native_link::reject_unmanaged_prefix("/nix/store/abc/lib").is_err());
    }

    // Git's index preserves exact spelling on both APFS and Linux. Test
    // fixture lookup against it, rather than relying on case-insensitive stat.
    #[test]
    fn native_link_fixture_has_exact_tracked_case() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let files = std::process::Command::new("git")
            .current_dir(root).args(["ls-files", "-z"]).output().unwrap();
        assert!(files.status.success());
        let files = files.stdout.split(|byte| *byte == 0).collect::<Vec<_>>();
        assert!(files.contains(&b"Tests/fixtures/native-slice-lib-dirs-regression.json".as_slice()));
        assert!(!files.contains(&b"tests/fixtures/native-slice-lib-dirs-regression.json".as_slice()));
    }

    #[test]
    fn dyld_path_matches_fixture_lib_dirs_order() {
        let raw = include_str!("../../Tests/fixtures/native-slice-lib-dirs-regression.json");
        let dirs = crate::native_link::lib_dirs(raw).unwrap();
        assert_eq!(dirs, ["/tmp/wawona-fixture/pkg/bar/lib", "/tmp/wawona-fixture/pkg/foo/lib"]);
        let dyld = crate::native_link::dyld_library_path(raw).unwrap();
        assert_eq!(dyld, "/tmp/wawona-fixture/pkg/bar/lib:/tmp/wawona-fixture/pkg/foo/lib");
        let serde_dirs: Vec<String> = serde_json::from_str::<crate::backend::SliceJson>(raw).unwrap().lib_dirs;
        assert_eq!(serde_dirs.join(":"), dyld);
    }

    struct TestRoot(std::path::PathBuf);
    impl TestRoot {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = loop {
                let path = std::env::temp_dir().join(format!(
                    "wawona-native-link-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match std::fs::create_dir(&path) {
                    Ok(()) => break path,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("create test root: {e}"),
                }
            };
            Self(path)
        }
    }
    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn stale_sidecar_is_overwritten_by_writer() {
        let fixture = TestRoot::new();
        let deps = fixture.0.join(".deps/macosx");
        std::fs::create_dir_all(&deps).unwrap();
        let raw = include_str!("../../Tests/fixtures/native-slice-lib-dirs-regression.json");
        std::fs::write(deps.join("slice.json"), raw).unwrap();
        let good = crate::native_link::dyld_library_path(raw).unwrap();
        let sidecar = deps.join("dyld_library_path");
        std::fs::write(&sidecar, "STALE_SIDEcar_VALUE\n").unwrap();
        crate::deps::write_dyld_library_path_sidecar(&deps).expect("rewrite sidecar");
        assert_eq!(std::fs::read_to_string(&sidecar).unwrap().trim_end(), good);
        assert_eq!(crate::backend::macosx_dyld_library_path_with_extra(&fixture.0, None).unwrap(), good);
        let extra = "/tmp/wawona-fixture-extra/lib";
        assert_eq!(
            crate::backend::macosx_dyld_library_path_with_extra(&fixture.0, Some(extra)).unwrap(),
            format!("{good}:{extra}")
        );
        std::fs::remove_file(deps.join("slice.json")).unwrap();
        assert!(crate::backend::macosx_dyld_library_path_with_extra(&fixture.0, None).is_err());
    }

    // Native proof is mandatory in the macOS package job AFTER deps get.
    // Host-only xtask tests must not require or mutate a prebuilt SDK slice.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires the real `cargo xtask deps get macosx --build` source slice; invoked by packages.yml"]
    fn live_macosx_source_slice_matches_native_link() {
        use std::path::Path;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let deps = root.join(".deps/macosx");
        let raw = std::fs::read_to_string(deps.join("slice.json")).expect("macosx source slice");
        let sidecar_file = deps.join("dyld_library_path");
        let sidecar = std::fs::read_to_string(&sidecar_file).expect("generated sidecar");
        let dirs = crate::native_link::lib_dirs(&raw).unwrap();
        let slice_root = deps.canonicalize().unwrap();
        for dir in &dirs {
            assert!(
                Path::new(dir)
                    .canonicalize()
                    .unwrap()
                    .starts_with(&slice_root),
                "external lib dir: {dir}"
            );
        }
        assert_eq!(sidecar.trim_end(), dirs.join(":"));
        assert_eq!(
            crate::backend::macosx_dyld_library_path_with_extra(root, None).unwrap(),
            sidecar.trim_end()
        );
        // The current source recipe deliberately builds a minimal static XKB
        // archive, not a historical dylib tree or Pixman dependency.
        let archives: Vec<_> = dirs
            .iter()
            .map(|d| Path::new(d).join("libxkbcommon.a"))
            .filter(|p| p.is_file())
            .collect();
        assert_eq!(archives.len(), 1, "exactly one admitted XKB static archive");
        let archive = &archives[0];
        assert!(archive.canonicalize().unwrap().starts_with(&slice_root));
        assert_eq!(&std::fs::read(archive).unwrap()[..8], b"!<arch>\n");
        let listing = std::process::Command::new("xcrun")
            .args(["ar", "-t"])
            .arg(archive)
            .output()
            .unwrap();
        assert!(listing.status.success() && !listing.stdout.is_empty());
        assert!(std::process::Command::new("xcrun")
            .args(["lipo", "-verify_arch", "arm64"])
            .arg(archive)
            .status()
            .unwrap()
            .success());
        let xkb = deps.join("bundle/Resources/share/X11/xkb");
        assert_eq!(crate::backend::macosx_xkb_config_root(root).unwrap(), xkb);
        assert!(xkb.join("LICENSE.debian").is_file());
        // Actual linked native keymap compilation from the generated database,
        // deliberately excluding host defaults. A directory of empty files
        // or an incomplete source tar cannot pass this test.
        let fixture = TestRoot::new();
        let c = fixture.0.join("keymap.c");
        let exe = fixture.0.join("keymap");
        std::fs::write(
            &c,
            r#"
#include <xkbcommon/xkbcommon.h>
#include <xkbcommon/xkbcommon-keysyms.h>
int main(int argc, char **argv) {
    if (argc != 2) return 1;
    struct xkb_context *ctx = xkb_context_new(XKB_CONTEXT_NO_DEFAULT_INCLUDES);
    if (!ctx || !xkb_context_include_path_append(ctx, argv[1])) return 2;
    struct xkb_rule_names names = {.rules = "evdev", .model = "pc105", .layout = "us"};
    struct xkb_keymap *map = xkb_keymap_new_from_names(ctx, &names, XKB_KEYMAP_COMPILE_NO_FLAGS);
    if (!map) return 3;
    struct xkb_state *state = xkb_state_new(map);
    if (!state) return 4;
    xkb_keycode_t code = xkb_keymap_key_by_name(map, "AC01");
    int ok = code != XKB_KEYCODE_INVALID && xkb_state_key_get_one_sym(state, code) == XKB_KEY_a;
    xkb_state_unref(state);
    xkb_keymap_unref(map);
    xkb_context_unref(ctx);
    return ok ? 0 : 5;
}
"#).unwrap();
        let include = archive.parent().unwrap().parent().unwrap().join("include");
        assert!(std::process::Command::new("xcrun").args(["--sdk", "macosx", "clang", "-I"]).arg(include).arg(&c).arg(archive).arg("-o").arg(&exe).status().unwrap().success());
        assert!(std::process::Command::new(exe).arg(xkb).status().unwrap().success());
    }
}

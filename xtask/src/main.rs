//! Wawona's build and repository tasks: `cargo xtask <command>`.

mod android_run;
mod android_xkb;
mod appium;
mod artifact;
mod backend;
mod bench_mac;
mod ci;
mod deps;
mod exact_agent;
mod exact_host;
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
    /// Proof-only Android x86_64 UI repackaging from the immutable verified core (not a release build).
    AndroidRepackageVerified { core: std::path::PathBuf },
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
        Cmd::AndroidRepackageVerified { core } => {
            let apk = exact_host::repackage_verified_android_x86_64(&core)?;
            println!("{}", apk.display());
            Ok(())
        },
        Cmd::Run(a) => product::run_app(a),
        Cmd::Ui(a) => product::ui(a),
        Cmd::Agent(c) => exact_agent::main(c),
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

    #[test]
    fn slice_lib_dirs_cover_more_than_one_library() {
        // This integration test requires a real macOS slice at runtime. Do
        // not make all other target unit tests require that local artifact at
        // compile time. A missing slice still fails this test when selected.
        let path = crate::util::root().join(".deps/macosx/slice.json");
        let raw = std::fs::read_to_string(&path).expect("macOS slice required for this integration test");
        let dirs = crate::native_link::lib_dirs(&raw).unwrap();
        assert!(dirs.len() > 1, "{}", dirs.len());
        let xkb = dirs.iter().find(|d| d.contains("libxkbcommon")).expect("xkb");
        let pixman = dirs.iter().find(|d| d.contains("pixman")).expect("pixman");
        assert_ne!(xkb, pixman);
        let file = std::path::Path::new(xkb).join("libxkbcommon.0.dylib");
        let bytes = std::fs::read(&file).unwrap();
        let id = crate::native_link::dylib_install_name(&bytes).unwrap();
        assert!(id.starts_with("/nix/store/"), "{id}");
        assert_ne!(id, file.display().to_string());
        assert!(file.starts_with(env!("CARGO_MANIFEST_DIR").trim_end_matches("/xtask")));
    }

    #[test]
    fn unmanaged_prefixes_are_rejected() {
        assert!(crate::native_link::reject_unmanaged_prefix("/opt/homebrew/lib").is_err());
        assert!(crate::native_link::reject_unmanaged_prefix("/nix/store/abc/lib").is_err());
    }

    #[test]
    fn dyld_path_matches_fixture_lib_dirs_order() {
        // Keep the pure ordering regression test self-contained rather than
        // referring to an untracked generated fixture.
        let raw = r#"{"lib_dirs":["/tmp/wawona-fixture/pkg/bar/lib","/tmp/wawona-fixture/pkg/foo/lib"]}"#;
        let dirs = crate::native_link::lib_dirs(raw).unwrap();
        assert_eq!(
            dirs,
            [
                "/tmp/wawona-fixture/pkg/bar/lib",
                "/tmp/wawona-fixture/pkg/foo/lib"
            ]
        );
        let dyld = crate::native_link::dyld_library_path(raw).unwrap();
        assert_eq!(
            dyld,
            "/tmp/wawona-fixture/pkg/bar/lib:/tmp/wawona-fixture/pkg/foo/lib"
        );
        let serde_dirs: Vec<String> = serde_json::from_str::<crate::backend::SliceJson>(raw)
            .unwrap()
            .lib_dirs;
        assert_eq!(serde_dirs.join(":"), dyld);
    }

    #[test]
    fn stale_sidecar_is_overwritten_by_writer() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let deps = root.join(".deps/macosx");
        let json = std::fs::read_to_string(deps.join("slice.json")).expect("macosx slice");
        let good = crate::native_link::dyld_library_path(&json).unwrap();
        let sidecar = deps.join("dyld_library_path");
        std::fs::write(&sidecar, "STALE_SIDEcar_VALUE\n").unwrap();
        crate::deps::write_dyld_library_path_sidecar(&deps).expect("rewrite sidecar");
        let got = std::fs::read_to_string(&sidecar).unwrap().trim_end().to_string();
        assert_eq!(got, good);
    }

    #[test]
    fn live_macosx_sidecar_matches_native_link() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let deps = root.join(".deps/macosx");
        let json = std::fs::read_to_string(deps.join("slice.json")).expect("macosx slice");
        let sidecar = std::fs::read_to_string(deps.join("dyld_library_path"))
            .unwrap_or_else(|_| {
                crate::deps::write_dyld_library_path_sidecar(&deps).expect("write sidecar");
                std::fs::read_to_string(deps.join("dyld_library_path")).expect("dyld sidecar")
            })
            .trim_end()
            .to_string();
        assert_eq!(
            crate::native_link::dyld_library_path(&json).unwrap(),
            sidecar
        );
        // The cargo runner may already export this path. The function appends
        // a caller path, so the base comparison clears it first.
        std::env::remove_var("DYLD_LIBRARY_PATH");
        assert_eq!(crate::backend::macosx_dyld_library_path(root).unwrap(), sidecar);
    }
}

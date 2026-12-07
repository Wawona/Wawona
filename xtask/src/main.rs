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
mod tools;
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
    /// Prepare the path crates of a Wawona workspace (coreutils, waypipe, libghostty).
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
    /// Build ldid-signed device IPA from the pure-Rust iOS host (no xcodebuild).
    IosDev,
    /// Build `libwawona.a` (`ios-rust-host`) for XcodeGen / Fastlane App Store CI.
    IosStaticlib,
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
        Cmd::Test(a) => product::test(a),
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
    }
}

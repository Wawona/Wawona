//! `cargo xtask package appimage`: the Linux AppImage from a cargo build of
//! `wawona-linux-ui` and the appimagetool release pinned in toolchain.toml.
//! GTK 4 and libadwaita come from the host distribution, as the AppImage
//! names them as runtime dependencies rather than bundling them.

use crate::util::{cmd, root, run, write};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

#[derive(clap::Args)]
pub struct Args {
    /// Where to write the image (default: dist/Wawona-<arch>.AppImage).
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// The UI starts the compositor host and the tray as sibling executables.
const BINS: [&str; 3] = ["wawona-linux-ui", "wawona-linux-compositor-host", "wawona-linux-tray"];

const DESKTOP: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=Wawona\n\
Comment=Wayland compositor\n\
Exec=wawona-linux-ui\n\
Icon=wawona\n\
Categories=System;\n\
Terminal=false\n";

const APPRUN: &str = "#!/bin/sh\n\
HERE=\"$(dirname \"$(readlink -f \"$0\")\")\"\n\
exec \"$HERE/usr/bin/wawona-linux-ui\" \"$@\"\n";

pub fn main(a: Args) -> Result<()> {
    if !cfg!(target_os = "linux") {
        bail!("package appimage runs on Linux (it builds the GTK host)");
    }
    let arch = std::env::consts::ARCH;
    let root = root();
    let mut build = cmd("cargo");
    build.current_dir(&root).args(["build", "--release", "--locked", "--features", "linux-ui"]);
    for b in BINS {
        build.args(["--bin", b]);
    }
    run(&mut build)?;
    let appdir = root.join("target/appimage/Wawona.AppDir");
    let _ = std::fs::remove_dir_all(&appdir);
    std::fs::create_dir_all(appdir.join("usr/bin"))?;
    for b in BINS {
        std::fs::copy(root.join("target/release").join(b), appdir.join("usr/bin").join(b))?;
    }
    write(appdir.join("wawona.desktop"), DESKTOP)?;
    std::fs::copy(root.join("src/resources/Wawona-iOS-Default-1024x1024@1x.png"), appdir.join("wawona.png"))?;
    write(appdir.join("AppRun"), APPRUN)?;
    chmod_x(&appdir.join("AppRun"))?;

    let tool = appimagetool(arch)?;
    let out = match a.out {
        Some(p) => p,
        None => root.join(format!("dist/Wawona-{arch}.AppImage")),
    };
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    // appimagetool is itself an AppImage; extract-and-run avoids FUSE on CI.
    run(cmd(&tool).env("ARCH", arch).env("APPIMAGE_EXTRACT_AND_RUN", "1").arg(&appdir).arg(&out))?;
    println!("{}", out.display());
    Ok(())
}

fn appimagetool(arch: &str) -> Result<PathBuf> {
    let pin = crate::toolchain::load()?.appimagetool;
    let want = pin.sha256.get(arch).with_context(|| format!("toolchain.toml has no appimagetool sha256 for {arch}"))?;
    let url = format!(
        "https://github.com/AppImage/appimagetool/releases/download/{}/appimagetool-{arch}.AppImage",
        pin.version
    );
    let file = root().join(format!("target/deps-src/appimagetool-{}-{arch}.AppImage", pin.version));
    std::fs::create_dir_all(file.parent().unwrap())?;
    if !file.exists() || crate::deps::sha256_file(&file)? != *want {
        let tmp = file.with_extension("part");
        let mut body = ureq::get(&url).call().with_context(|| format!("GET {url}"))?.into_body();
        std::io::copy(&mut body.as_reader(), &mut std::fs::File::create(&tmp)?)?;
        let got = crate::deps::sha256_file(&tmp)?;
        if got != *want {
            let _ = std::fs::remove_file(&tmp);
            bail!("appimagetool sha256 {got} does not match toolchain.toml {want}");
        }
        std::fs::rename(&tmp, &file)?;
    }
    chmod_x(&file)?;
    Ok(file)
}

fn chmod_x(p: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

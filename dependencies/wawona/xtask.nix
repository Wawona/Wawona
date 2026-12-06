# cargo xtask for derivations that prepare a Cargo workspace
# (workspace-src.nix). Call it from buildPackages: it runs on the builder.
{ lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "wawona-xtask";
  version = "0";
  # Path dep wawona-bridge lives beside xtask; the Nix src must include both.
  src = lib.cleanSourceWith {
    src = ../..;
    filter = path: _:
      let
        root = toString ../..;
        relPath = lib.removePrefix (root + "/") (toString path);
      in
        (lib.hasPrefix "xtask/" relPath
          || relPath == "xtask"
          || lib.hasPrefix "crates/wawona-bridge/" relPath
          || relPath == "crates/wawona-bridge"
          || relPath == "crates")
        && !(lib.hasInfix "/target/" relPath);
  };
  cargoRoot = "xtask";
  cargoLock.lockFile = ../../xtask/Cargo.lock;
  doCheck = false;
}
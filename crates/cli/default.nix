# The nargs CLI and its lints, built with the toolchain in rust-toolchain.toml.
{ pkgs, crane, rust-overlay }:
let
  inherit (pkgs) lib;
  fs = lib.fileset;

  toolchain = (rust-overlay.lib.mkRustBin { } pkgs).fromRustupToolchainFile ../../rust-toolchain.toml;
  craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;

  common = {
    pname = "nargs";
    version = "0.0.0";

    # The whole workspace: cargo loads every member's manifest and targets.
    src = fs.toSource {
      root = ../..;
      fileset = fs.unions [
        ../../Cargo.toml
        ../../Cargo.lock
        ./Cargo.toml
        ./src
        ../pbt/Cargo.toml
        ../pbt/src
      ];
    };

    cargoExtraArgs = "-p nargs";
    strictDeps = true;
  };

  # Lints cover the property tests too.
  workspace = common // { cargoExtraArgs = "--workspace"; };
in
{
  inherit toolchain craneLib;

  # Dependencies build once (cargoArtifacts); editing the CLI rebuilds only its crate.
  package = craneLib.buildPackage (common // {
    cargoArtifacts = craneLib.buildDepsOnly common;
    meta.mainProgram = "nargs";
  });

  clippy = craneLib.cargoClippy (workspace // {
    cargoArtifacts = craneLib.buildDepsOnly workspace;
    cargoClippyExtraArgs = "--all-targets -- -D warnings";
  });

  fmt = craneLib.cargoFmt (common // { cargoExtraArgs = "--all"; });
}

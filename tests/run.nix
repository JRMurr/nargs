# All test suites, run against the host nix daemon inside bubblewrap.
# The sandbox fixes PATH (real nix, no system iets or nix wrapper) and HOME;
# the daemon socket and /nix/store are bound in, the repo is bound read-write.
# Not a flake check: the build sandbox has no daemon socket to bind.
# Linux only (bubblewrap).
{ pkgs, nixpkgs, nargs, craneLib }:
let
  inherit (pkgs) lib;

  # Property tests as `#[hegel::main]` binaries, built here so the sandbox needs no cargo.
  # Dependencies build once (cargoArtifacts); editing pbt rebuilds only its crate.
  pbtArgs = {
    pname = "nargs-pbt";
    version = "0.0.0";
    src = craneLib.cleanCargoSource ../.;
    cargoExtraArgs = "-p nargs-pbt";
    doCheck = false;
  };
  pbt = craneLib.buildPackage (pbtArgs // { cargoArtifacts = craneLib.buildDepsOnly pbtArgs; });

  # The CLI under property test; tests/cli.sh builds its own.
  dev = nargs.lib.mkCli pkgs { name = "dev"; file = "commands.nix"; inputs = "none"; };

  properties = [ "resolves-nix" "resolves-iets" "completes-nix" "completes-iets" "parses-nix" "parses-iets" ];

  tools = with pkgs; [
    nix
    git
    bash
    coreutils
    findutils
    gnugrep
    gnused
    diffutils
    jq
  ];

  # Run inside the sandbox from the repo root; "$@" goes to each property binary.
  suites = pkgs.writeShellScript "nargs-test-suites" ''
    set -euo pipefail
    echo "== nix flake check"
    nix flake check

    echo "== tests/cli.sh"
    bash tests/cli.sh

    for property in ${lib.escapeShellArgs properties}; do
      echo "== crates/pbt: $property"
      NARGS_DEV=${lib.getExe dev} ${pbt}/bin/$property --database crates/pbt/.hegel "$@"
    done
  '';
in
pkgs.writeShellApplication {
  name = "nargs-test";
  runtimeInputs = [ pkgs.bubblewrap pkgs.git ];
  text = ''
    repo=$(git rev-parse --show-toplevel)

    exec bwrap \
      --ro-bind /nix/store /nix/store \
      --bind /nix/var/nix/daemon-socket /nix/var/nix/daemon-socket \
      --bind "$repo" "$repo" \
      --ro-bind-try /etc/resolv.conf /etc/resolv.conf \
      --ro-bind-try /etc/hosts /etc/hosts \
      --ro-bind-try /etc/passwd /etc/passwd \
      --symlink ${pkgs.coreutils}/bin/env /usr/bin/env \
      --symlink ${pkgs.bash}/bin/sh /bin/sh \
      --dev /dev \
      --proc /proc \
      --tmpfs /tmp \
      --chdir "$repo" \
      --clearenv \
      --setenv PATH ${lib.makeBinPath tools} \
      --setenv HOME /tmp/home \
      --setenv NIX_REMOTE daemon \
      --setenv NIX_PATH nixpkgs=${nixpkgs} \
      --setenv NIX_CONFIG "experimental-features = nix-command flakes" \
      --setenv NIX_SSL_CERT_FILE ${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt \
      ${suites} "$@"
  '';
}

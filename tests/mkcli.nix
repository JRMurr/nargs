# Eval-only tests for lib/mkcli.nix, through the flake's mkCli.
{ pkgs, mkCli }:
let
  inherit (pkgs) lib;
  builds = args: (builtins.tryEval (mkCli pkgs ({ name = "dev"; file = "commands.nix"; } // args)).drvPath).success;

  failures = lib.runTests {
    testInputsValid = {
      expr = map (inputs: builds { inherit inputs; }) [ "auto" "flake" "none" ];
      expected = [ true true true ];
    };

    # A typo must not silently mean "none".
    testInputsTypo = {
      expr = builds { inputs = "flakes"; };
      expected = false;
    };
  };
in
assert lib.assertMsg (failures == [ ]) "mkcli tests failed: ${builtins.toJSON failures}";
pkgs.emptyFile

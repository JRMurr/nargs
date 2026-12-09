# Eval-only tests for lib/mkcli.nix.
{ pkgs }:
let
  inherit (pkgs) lib;
  mkCli = import ../lib/mkcli.nix pkgs;
  builds = args: (builtins.tryEval (mkCli ({ name = "dev"; file = "commands.nix"; } // args)).drvPath).success;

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

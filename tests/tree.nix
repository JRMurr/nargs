# Sandbox-safe tests for lib/tree.nix: build command scripts and run them directly.
{ pkgs }:
let
  inherit (pkgs) lib;
  nargs = import ../lib/tree.nix { inherit pkgs; };
  inherit (nargs) command;

  tree = {
    _wrapper = { name, script, args }: ''
      echo "wrap ${name} sandbox=${lib.boolToString (args.sandbox or false)}"
      exec ${script} "$@"
    '';

    hello = command "hello" { } ''echo "hello $*"'';

    db = command "db" { sandbox = true; } ''echo db'' // {
      migrate = command "migrate" { } ''echo "migrate $#: $1"'';
    };

    broken = command "broken" { } (throw "must not be forced by meta");
  };

  plain = {
    hi = command "hi" { } ''echo "hi $1"'';
  };

  expectedMeta = {
    runnable = false;
    children = {
      hello = { runnable = true; children = { }; };
      db = {
        runnable = true;
        children.migrate = { runnable = true; children = { }; };
      };
      broken = { runnable = true; children = { }; };
    };
  };

  evalTests = lib.runTests {
    testMeta = {
      expr = nargs.meta tree;
      expected = expectedMeta;
    };
    testCommandList = {
      expr = nargs.commandList tree;
      expected = [ "broken" "db" "db migrate" "hello" ];
    };
  };

  drvs = nargs.drvs tree;
  plainDrvs = nargs.drvs plain;
in
assert lib.assertMsg (evalTests == [ ]) "eval tests failed: ${builtins.toJSON evalTests}";
pkgs.runCommand "nargs-tree-tests" { } ''
  check() {
    local want=$1; shift
    local got
    got=$("$@")
    if [[ "$got" != "$want" ]]; then
      echo "FAIL: $*"; echo "want: $want"; echo "got:  $got"; exit 1
    fi
  }

  check $'wrap hello sandbox=false\nhello a b' ${drvs.hello} a b
  check $'wrap db sandbox=true\ndb' ${drvs.db}
  check $'wrap migrate sandbox=false\nmigrate 2: x y' ${drvs.db.migrate} "x y" z
  check 'hi there' ${plainDrvs.hi} there

  touch $out
''

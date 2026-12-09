# Sandbox-safe tests for lib/tree.nix: build command scripts and run them directly.
{ pkgs }:
let
  inherit (pkgs) lib;
  nargs = import ../lib/tree.nix { inherit pkgs; };
  inherit (nargs) command namespace;

  tree = {
    _wrapper = { name, script, args, ... }: ''
      echo "wrap ${name} sandbox=${lib.boolToString (args.sandbox or false)}"
      exec ${script} "$@"
    '';

    hello = command "hello" { description = "say hello"; } ''echo "hello $*"'';

    db = command "db" { args.sandbox = true; } ''echo db'' // {
      migrate = command "migrate" { } ''echo "migrate $#: $1"'';
    };

    broken = command "broken" { } (throw "must not be forced by meta");

    tools = namespace {
      lint = command "lint" { } ''echo lint'';
    };

    # Plain attrsets are not walked.
    notCommands = { pkgs = throw "must not be forced"; };
  };

  plain = {
    hi = command "hi" { } ''echo "hi $1"'';
  };

  # Wrappers scoped to subtrees: `parent` extends, ignoring it overrides.
  layered = {
    _wrapper = { script, args, parent, ... }: parent ''
      echo "root tag=${args.tag or "-"}"
      exec ${script} "$@"
    '';

    top = command "top" { } ''echo "top $*"'';

    extend = namespace {
      _wrapper = { name, script, args, parent }: parent ''
        echo "ns ${name} tag=${args.tag or "-"}"
        exec ${script} "$@"
      '';
      cmd = command "cmd" { args.tag = "t"; } ''echo "cmd $*"'';
    };

    override = namespace {
      _wrapper = { script, ... }: ''
        echo "override"
        exec ${script} "$@"
      '';
      cmd = command "cmd" { } ''echo cmd'';
      deeper = namespace {
        _wrapper = { script, parent, ... }: parent ''
          echo "deeper"
          exec ${script} "$@"
        '';
        cmd = command "cmd" { } ''echo cmd'';
      };
    };

    # On a command: applies to it and its children.
    wrapped = command "wrapped" { } ''echo wrapped'' // {
      _wrapper = { script, parent, ... }: parent ''
        echo "cmd-level"
        exec ${script} "$@"
      '';
      child = command "child" { } ''echo child'';
    };
  };

  # Children named like derivation attrs must not clobber the parent's derivation.
  shadow = {
    db = command "db" { } ''echo db'' // {
      type = command "type" { } ''echo type'';
      outPath = command "outPath" { } ''echo outPath'';
    };
  };

  expectedMeta = {
    runnable = false;
    description = "";
    # A list, in attr order: as an attrset, keys like `outPath` would break toJSON.
    children = [
      { name = "broken"; runnable = true; description = ""; children = [ ]; }
      {
        name = "db";
        runnable = true;
        description = "";
        children = [{ name = "migrate"; runnable = true; description = ""; children = [ ]; }];
      }
      { name = "hello"; runnable = true; description = "say hello"; children = [ ]; }
      {
        name = "tools";
        runnable = false;
        description = "";
        children = [{ name = "lint"; runnable = true; description = ""; children = [ ]; }];
      }
    ];
  };

  evalTests = lib.runTests {
    testMeta = {
      expr = nargs.meta tree;
      expected = expectedMeta;
    };

    # Keys that toJSON treats specially survive the trip to the CLI.
    testMetaJson = {
      expr = map (c: c.name) (builtins.fromJSON (builtins.toJSON (nargs.meta {
        outPath = command "a" { } "true";
        __toString = command "b" { } "true";
      }))).children;
      expected = [ "__toString" "outPath" ];
    };

    # A misspelled option fails instead of being silently ignored.
    testUnknownOpt = {
      expr = (builtins.tryEval (builtins.deepSeq
        (nargs.meta { x = command "x" { descrption = "typo"; } "true"; }) null)).success;
      expected = false;
    };

    testShadowIsDrv = {
      expr = lib.isDerivation shadowDrvs.db._drv;
      expected = true;
    };

    # Wrapper values belong under `args`.
    testFlatArgsRejected = {
      expr = (builtins.tryEval (builtins.deepSeq
        (nargs.meta { x = command "x" { sandbox = true; } "true"; }) null)).success;
      expected = false;
    };
  };

  drvs = nargs.drvs tree;
  plainDrvs = nargs.drvs plain;
  layeredDrvs = nargs.drvs layered;
  shadowDrvs = nargs.drvs shadow;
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

  check $'wrap hello sandbox=false\nhello a b' ${drvs.hello._drv} a b
  check $'wrap db sandbox=true\ndb' ${drvs.db._drv}
  check $'wrap migrate sandbox=false\nmigrate 2: x y' ${drvs.db.migrate._drv} "x y" z
  check 'hi there' ${plainDrvs.hi._drv} there
  check $'wrap lint sandbox=false\nlint' ${drvs.tools.lint._drv}

  check $'root tag=-\ntop a' ${layeredDrvs.top._drv} a
  check $'root tag=t\nns cmd tag=t\ncmd a b' ${layeredDrvs.extend.cmd._drv} a b
  check $'override\ncmd' ${layeredDrvs.override.cmd._drv}
  check $'override\ndeeper\ncmd' ${layeredDrvs.override.deeper.cmd._drv}
  check $'root tag=-\ncmd-level\nwrapped' ${layeredDrvs.wrapped._drv}
  check $'root tag=-\ncmd-level\nchild' ${layeredDrvs.wrapped.child._drv}

  check 'db' ${shadowDrvs.db._drv}
  check 'type' ${shadowDrvs.db.type._drv}
  check 'outPath' ${shadowDrvs.db.outPath._drv}

  touch $out
''

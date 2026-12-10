# Sandbox-safe tests for lib/tree.nix: build command scripts and run them directly.
# `cli`: the nargs binary, which commands with flags call to parse them.
{ pkgs, cli }:
let
  inherit (pkgs) lib;
  nargs = import ../lib/tree.nix { inherit pkgs cli; };
  flags = import ../lib/flags.nix { inherit lib; };
  inherit (nargs) command namespace;

  tree = {
    _description = "test tree";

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
      _description = "lint tools";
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
      _wrapper = { name, script, args, parent, flags }: parent ''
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

  badOpts = {
    ok = command "ok" { } "true";
    typo = command "typo" { descrption = "x"; } "true";
    num = command "num" { description = 1; } "true";
  };

  deployFlags = {
    env = { short = "e"; description = "target"; default = "staging"; };
    dry-run = { short = "n"; type = "bool"; };
    tag = { type = "list"; };
  };

  # Values reach the wrapper and the text; positionals stay in "$@".
  # A wrapper covers commands with other flags, hence `or`.
  flagged = {
    _wrapper = { script, flags, ... }: ''
      echo -n "wrap "; printf '%s|' ${flags.env or "none"} ${flags.tag or ""}; echo
      exec ${script} "$@"
    '';

    deploy = command "deploy" { flags = deployFlags; } ({ flags, ... }: ''
      printf '%s|' ${flags.env} ${flags.dry-run} ${flags.tag} "$@"; echo
      # Values don't leak into the command's children.
      env | grep -c '^__nargs_' || true
    '');

    # A nested wrapper is its own script: lists must reach it too.
    nested = namespace {
      _wrapper = { script, flags, parent, ... }: parent ''
        echo -n "nested "; printf '%s|' ${flags.tag}; echo
        exec ${script} "$@"
      '';
      cmd = command "cmd" { flags.tag.type = "list"; } ({ flags, ... }: ''
        echo -n "cmd "; printf '%s|' ${flags.tag}; echo
      '');
    };
  };

  # Each is an error: data on the command, not a throw.
  flagErrors = map (flags: command "c" { inherit flags; } ({ flags, ... }: "true")) [
    1
    { a_b = { }; }
    { help = { }; }
    { x = 1; }
    { x.typo = 1; }
    { x.type = "int"; }
    { x.short = "ab"; }
    { x.short = "h"; }
    { a.short = "a"; b.short = "a"; }
    { x.description = 1; }
    { x = { type = "bool"; default = true; }; }
    { x.default = 1; }
    { x = { type = "list"; default = "a"; }; }
    { x = { type = "list"; default = [ 1 ]; }; }
  ];

  # Children named like derivation attrs must not clobber the parent's derivation.
  shadow = {
    db = command "db" { } ''echo db'' // {
      type = command "type" { } ''echo type'';
      outPath = command "outPath" { } ''echo outPath'';
    };
  };

  expectedMeta = {
    runnable = false;
    description = "test tree";
    error = null; flags = [ ];
    # A list, in attr order: as an attrset, keys like `outPath` would break toJSON.
    children = [
      { name = "broken"; runnable = true; description = ""; error = null; flags = [ ]; children = [ ]; }
      {
        name = "db";
        runnable = true;
        description = "";
        error = null; flags = [ ];
        children = [{ name = "migrate"; runnable = true; description = ""; error = null; flags = [ ]; children = [ ]; }];
      }
      { name = "hello"; runnable = true; description = "say hello"; error = null; flags = [ ]; children = [ ]; }
      {
        name = "tools";
        runnable = false;
        description = "lint tools";
        error = null; flags = [ ];
        children = [{ name = "lint"; runnable = true; description = ""; error = null; flags = [ ]; children = [ ]; }];
      }
    ];
  };

  evalTests = lib.runTests {
    testMeta = {
      expr = nargs.meta tree;
      expected = expectedMeta;
    };

    # Flag specs reach meta for --help; none when they're invalid.
    testMetaFlags = {
      expr = map (c: map (f: { inherit (f) long short description; }) c.flags) (nargs.meta {
        bad = builtins.head flagErrors;
        good = command "good" { flags.env = { short = "e"; description = "where"; }; } ({ flags, ... }: "");
      }).children;
      expected = [ [ ] [ { long = "env"; short = "e"; description = "where"; } ] ];
    };

    # Keys that toJSON treats specially survive the trip to the CLI.
    testMetaJson = {
      expr = map (c: c.name) (builtins.fromJSON (builtins.toJSON (nargs.meta {
        outPath = command "a" { } "true";
        __toString = command "b" { } "true";
      }))).children;
      expected = [ "__toString" "outPath" ];
    };

    # A misspelled option is reported on its command only; siblings still list and build.
    testUnknownOpt = {
      expr = map (c: { inherit (c) name; hasError = c.error != null; })
        (nargs.meta badOpts).children;
      expected = [
        { name = "num"; hasError = true; }
        { name = "ok"; hasError = false; }
        { name = "typo"; hasError = true; }
      ];
    };

    # A non-string description is an error and lists as "".
    testBadDescription = {
      expr = let num = builtins.head (nargs.meta badOpts).children; in
        { inherit (num) description; hasError = builtins.isString num.error; };
      expected = { description = ""; hasError = true; };
    };

    # A non-string namespace description is an error on that namespace and lists as "".
    testBadNamespaceDescription = {
      expr = map (n: { inherit (n) description; hasError = builtins.isString n.error; }) [
        (nargs.meta { _description = 1; })
        (builtins.head (nargs.meta { ns = namespace { _description = [ ]; }; }).children)
      ];
      expected = [
        { description = ""; hasError = true; }
        { description = ""; hasError = true; }
      ];
    };

    testFlagErrors = {
      expr = map (c: builtins.isString c._nargs.error) flagErrors;
      expected = map (_: true) flagErrors;
    };

    testFlagsValid = {
      expr = (command "c" { flags = deployFlags; } ({ flags, ... }: "true"))._nargs.error;
      expected = null;
    };

    # The documented defaults, written out.
    testFlagsExplicitNulls = {
      expr = (command "c" { flags.x = { short = null; default = null; }; } ({ flags, ... }: "true"))._nargs.error;
      expected = null;
    };

    # The CLI may live anywhere, spaces included.
    testParseQuotesPaths = {
      expr = lib.hasInfix "'/my dir/nargs' __parse" (flags.parse "/my dir/nargs" "/spec" { });
      expected = true;
    };

    # A bad _description names the namespace by its full path.
    testNamespaceErrorPath = {
      expr = let db = builtins.head (nargs.meta { db = namespace { tools = namespace { _description = 1; }; }; }).children;
        in lib.hasInfix "namespace 'db.tools'" (builtins.head db.children).error;
      expected = true;
    };

    # Values only reach function text: building says so; listing doesn't look.
    testFlagsNeedFunctionText = {
      expr = let tree = { c = command "c" { flags.x = { }; } "true"; }; in {
        error = (builtins.head (nargs.meta tree).children).error;
        builds = (builtins.tryEval (nargs.drvs tree).c._drv.drvPath).success;
      };
      expected = { error = null; builds = false; };
    };

    # Listing never forces text, even to check it is a function.
    testFlaggedTextNotForced = {
      expr = (builtins.head (nargs.meta {
        c = command "c" { flags.x = { }; } (throw "text forced");
      }).children).error;
      expected = null;
    };

    testUnknownOptBuildFails = {
      expr = (builtins.tryEval (nargs.drvs badOpts).typo._drv.drvPath).success;
      expected = false;
    };

    testSiblingOfUnknownOptBuilds = {
      expr = lib.isDerivation (nargs.drvs badOpts).ok._drv;
      expected = true;
    };

    # A throwing helper attr is skipped, not fatal.
    testThrowingAttr = {
      expr = map (c: c.name) (nargs.meta {
        helper = throw "not a node";
        ok = command "ok" { } "true" // { inner = throw "not a node"; };
      }).children;
      expected = [ "ok" ];
    };

    testShadowIsDrv = {
      expr = lib.isDerivation shadowDrvs.db._drv;
      expected = true;
    };

    # Wrapper values belong under `args`.
    testFlatArgsRejected = {
      expr = builtins.isString (builtins.head
        (nargs.meta { x = command "x" { sandbox = true; } "true"; }).children).error;
      expected = true;
    };
  };

  drvs = nargs.drvs tree;
  plainDrvs = nargs.drvs plain;
  layeredDrvs = nargs.drvs layered;
  shadowDrvs = nargs.drvs shadow;
  flaggedDrvs = nargs.drvs flagged;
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

  # No flags declared: args pass through untouched.
  check 'hi --nope' ${plainDrvs.hi._drv} --nope

  check $'wrap prod|a b|\nprod|true|a b|x|--tag|\n0' ${flaggedDrvs.deploy._drv} -n --tag 'a b' x --env prod -- --tag
  check $'wrap staging|\nstaging|false|\n0' ${flaggedDrvs.deploy._drv}
  check $'wrap none|a|b|\nnested a|b|\ncmd a|b|' ${flaggedDrvs.nested.cmd._drv} --tag a --tag b
  code=0; ${flaggedDrvs.deploy._drv} --nope 2>/dev/null || code=$?
  [[ $code == 2 ]] || { echo "FAIL: unknown flag exited $code, want 2"; exit 1; }

  check 'db' ${shadowDrvs.db._drv}
  check 'type' ${shadowDrvs.db.type._drv}
  check 'outPath' ${shadowDrvs.db.outPath._drv}

  touch $out
''

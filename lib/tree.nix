# Command tree: definition, metadata and build.
#
# A command node is `{ _nargs = { name; opts; text; }; <child> = <node>; ... }`.
# `opts` is nargs's own: `{ description ? ""; args ? {}; flags ? {}; }`; `args` goes
# to wrappers, `flags` are parsed at runtime (see flags.nix).
# `text` is bash, or a function `{ flags }: bash` (required with flags).
# A namespace node is `{ _nargsNamespace = true; <child> = <node>; ... }`: not runnable.
# The tree root is a plain attrset of nodes.
# A namespace or the root may set `_description`, shown when listing and completing.
# Any node (root included) may set `_wrapper`, scoped to itself and its subtree.
# Other attrs are ignored, never walked.
# `cli`: the nargs binary, which commands with flags call to parse them.
{ pkgs, cli ? null }:
let
  inherit (pkgs) lib;
  flags = import ./flags.nix { inherit lib; };

  reserved = [ "_nargs" "_nargsNamespace" "_wrapper" "_drv" "_description" ];

  knownOpts = [ "description" "args" "flags" ];

  # Error message for keys nargs doesn't know (e.g. a typo or a wrapper value
  # outside `args`), a non-string description or bad flags, or null. Data, not
  # a throw: one bad command must not break listing or running the others.
  optsError = name: opts:
    let
      unknown = builtins.filter (k: !(builtins.elem k knownOpts)) (builtins.attrNames opts);
      flagsError = flags.error (opts.flags or { });
    in
    if unknown != [ ] then
      "nargs: command '${name}': unknown option(s) ${builtins.toJSON unknown}; known: ${builtins.toJSON knownOpts}; wrapper values go under `args`"
    else if !(builtins.isString (opts.description or "")) then
      "nargs: command '${name}': description must be a string, got ${builtins.typeOf opts.description}"
    else if flagsError != null then
      "nargs: command '${name}': ${flagsError}"
    else null;

  # Like optsError, for a namespace's (or the root's, path []) `_description`.
  namespaceError = path: node:
    let d = node._description or "";
    in
    if builtins.isString d then null
    else "nargs: ${if path == [ ] then "root" else "namespace '${lib.concatStringsSep "." path}'"}: _description must be a string, got ${builtins.typeOf d}";

  defaultWrapper = { script, ... }: ''exec ${script} "$@"'';

  isCommand = v: builtins.isAttrs v && v ? _nargs;
  isNode = v: isCommand v || (builtins.isAttrs v && v ? _nargsNamespace);

  # Only forces each child to WHNF, never a node's text or derivation.
  # A child that throws is skipped: it may be a helper, not a node.
  # TODO: other eval errors (e.g. type errors) escape tryEval and still break the CLI.
  children = node: lib.filterAttrs
    (n: v: !(builtins.elem n reserved) && (builtins.tryEval (isNode v)).value)
    node;

  # The wrapping in effect for a subtree.
  #   wrap     : { name, script, args, flags } -> text   the composed wrapper
  #   parentOf : req -> text -> text             a nested `_wrapper`'s `parent`
  rootScope = {
    wrap = defaultWrapper;
    parentOf = _: text: text;
  };

  # A node's `_wrapper` replaces the scope's; it can call `parent` to run inside it.
  scopeFor = outer: node:
    if !(node ? _wrapper) then outer
    else
      let wrap = req: node._wrapper (req // { parent = outer.parentOf req; });
      in {
        inherit wrap;
        # Its own script, so list flags are rebuilt there too.
        parentOf = req: text: wrap (req // {
          script = pkgs.writeShellScript "${req.name}-wrap" (flags.rebuild req.flags + text);
        });
      };

  # Without flags, argv reaches the wrapper and text untouched. With them, the
  # outermost script parses argv first: wrappers and text see the values and
  # only the positionals in "$@".
  toDrv = scope: node:
    let
      inherit (node._nargs) name opts error;
      declared = opts.flags or { };
      vals = flags.values declared;
      text = if builtins.isFunction node._nargs.text then node._nargs.text { flags = vals; } else node._nargs.text;
      script = pkgs.writeShellScript "${name}-inner" (flags.inner vals + text);
      wrapped = scope.wrap { inherit name script; args = opts.args or { }; flags = vals; };
      specFile = pkgs.writeText "${name}-flags.json" (builtins.toJSON (flags.spec name declared));
      parse =
        if cli == null then throw "nargs: command '${name}': flags need the nargs CLI (tree.nix `cli`)"
        else flags.parse cli specFile vals;
      textError = flags.textError declared node._nargs.text;
    in
    if error != null then throw error
    else if textError != null then throw "nargs: command '${name}': ${textError}"
    else pkgs.writeShellScript name (lib.optionalString (declared != { }) parse + wrapped);

  drvsWith = outer: node:
    let
      scope = scopeFor outer node;
      kids = lib.mapAttrs (_: drvsWith scope) (children node);
    in
    if isCommand node then kids // { _drv = toDrv scope node; } else kids;
in
{
  inherit isCommand;

  command = name: opts: text: { _nargs = { inherit name text opts; error = optsError name opts; }; };

  namespace = attrs: attrs // { _nargsNamespace = true; };

  # Listing forces each command's `opts` (and its description), never its text.
  # `error` is a command's opts error, a namespace's `_description` error, or null;
  # building a command with an error throws it.
  # Children are a list in attr order: as an attrset, a child named `outPath`
  # or `__toString` would change how toJSON prints it.
  meta = let go = path: node: {
    runnable = isCommand node;
    # "" when invalid: `error` reports it.
    description =
      let d = if isCommand node then node._nargs.opts.description or "" else node._description or "";
      in if builtins.isString d then d else "";
    error = if isCommand node then node._nargs.error else namespaceError path node;
    # For --help; [] when invalid.
    flags =
      if isCommand node && node._nargs.error == null
      then (flags.spec node._nargs.name (node._nargs.opts.flags or { })).flags
      else [ ];
    children = lib.mapAttrsToList (name: child: { inherit name; } // go (path ++ [ name ]) child) (children node);
  }; in go [ ];

  # Lazy attrset mirroring the tree; a command's derivation is under `_drv`,
  # apart from its children so none can shadow a derivation attr.
  drvs = drvsWith rootScope;
}

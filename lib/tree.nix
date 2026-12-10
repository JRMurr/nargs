# Command tree: definition, metadata and build.
#
# A command node is `{ _nargs = { name; opts; text; }; <child> = <node>; ... }`.
# `opts` is nargs's own: `{ description ? ""; args ? {}; }`; `args` goes to wrappers.
# A namespace node is `{ _nargsNamespace = true; <child> = <node>; ... }`: not runnable.
# The tree root is a plain attrset of nodes.
# A namespace or the root may set `_description`, shown when listing and completing.
# Any node (root included) may set `_wrapper`, scoped to itself and its subtree.
# Other attrs are ignored, never walked.
{ pkgs }:
let
  inherit (pkgs) lib;

  reserved = [ "_nargs" "_nargsNamespace" "_wrapper" "_drv" "_description" ];

  knownOpts = [ "description" "args" ];

  # Error message for keys nargs doesn't know (e.g. a typo or a wrapper value
  # outside `args`) or a non-string description, or null. Data, not a throw:
  # one bad command must not break listing or running the others.
  optsError = name: opts:
    let unknown = builtins.filter (k: !(builtins.elem k knownOpts)) (builtins.attrNames opts);
    in
    if unknown != [ ] then
      "nargs: command '${name}': unknown option(s) ${builtins.toJSON unknown}; known: ${builtins.toJSON knownOpts}; wrapper values go under `args`"
    else if !(builtins.isString (opts.description or "")) then
      "nargs: command '${name}': description must be a string, got ${builtins.typeOf opts.description}"
    else null;

  # Like optsError, for a namespace's (or the root's) `_description`.
  namespaceError = name: node:
    let d = node._description or "";
    in
    if builtins.isString d then null
    else "nargs: ${if name == null then "root" else "namespace '${name}'"}: _description must be a string, got ${builtins.typeOf d}";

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
  #   wrap     : { name, script, args } -> text   the composed wrapper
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
        parentOf = req: text: wrap (req // { script = pkgs.writeShellScript "${req.name}-wrap" text; });
      };

  toDrv = scope: node:
    let
      inherit (node._nargs) name text error;
      args = node._nargs.opts.args or { };
      script = pkgs.writeShellScript "${name}-inner" text;
    in
    if error != null then throw error
    else pkgs.writeShellScript name (scope.wrap { inherit name script args; });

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
  meta = let go = name: node: {
    runnable = isCommand node;
    # "" when invalid: `error` reports it.
    description =
      let d = if isCommand node then node._nargs.opts.description or "" else node._description or "";
      in if builtins.isString d then d else "";
    error = if isCommand node then node._nargs.error else namespaceError name node;
    children = lib.mapAttrsToList (name: child: { inherit name; } // go name child) (children node);
  }; in go null;

  # Lazy attrset mirroring the tree; a command's derivation is under `_drv`,
  # apart from its children so none can shadow a derivation attr.
  drvs = drvsWith rootScope;
}

# Command tree: definition, metadata and build.
#
# A command node is `{ _nargs = { name; opts; text; }; <child> = <node>; ... }`.
# `opts` is nargs's own: `{ description ? ""; args ? {}; }`; `args` goes to wrappers.
# A namespace node is `{ _nargsNamespace = true; <child> = <node>; ... }`: not runnable.
# The tree root is a plain attrset of nodes.
# Any node (root included) may set `_wrapper`, scoped to itself and its subtree.
# Other attrs are ignored, never walked.
{ pkgs }:
let
  inherit (pkgs) lib;

  reserved = [ "_nargs" "_nargsNamespace" "_wrapper" ];

  knownOpts = [ "description" "args" ];

  # Throws on keys nargs doesn't know, e.g. a typo or a wrapper value outside `args`.
  checkOpts = name: opts:
    let unknown = builtins.filter (k: !(builtins.elem k knownOpts)) (builtins.attrNames opts);
    in
    if unknown == [ ] then opts
    else throw "nargs: command '${name}': unknown option(s) ${builtins.toJSON unknown}; known: ${builtins.toJSON knownOpts}; wrapper values go under `args`";

  defaultWrapper = { script, ... }: ''exec ${script} "$@"'';

  isCommand = v: builtins.isAttrs v && v ? _nargs;
  isNode = v: isCommand v || (builtins.isAttrs v && v ? _nargsNamespace);

  # Only forces each child to WHNF, never a node's text or derivation.
  children = node: lib.filterAttrs (n: v: !(builtins.elem n reserved) && isNode v) node;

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
      inherit (node._nargs) name text;
      args = node._nargs.opts.args or { };
      script = pkgs.writeShellScript "${name}-inner" text;
    in
    pkgs.writeShellScript name (scope.wrap { inherit name script args; });

  drvsWith = outer: node:
    let
      scope = scopeFor outer node;
      kids = lib.mapAttrs (_: drvsWith scope) (children node);
    in
    if isCommand node then toDrv scope node // kids else kids;
in
{
  inherit isCommand;

  # `opts` is checked lazily: only when listing or building this command.
  command = name: opts: text: { _nargs = { inherit name text; opts = checkOpts name opts; }; };

  namespace = attrs: attrs // { _nargsNamespace = true; };

  # Listing forces each command's `opts` (and its description), never its text.
  meta = let go = node: {
    runnable = isCommand node;
    description = if isCommand node then node._nargs.opts.description or "" else "";
    children = lib.mapAttrs (_: go) (children node);
  }; in go;

  # Lazy attrset mirroring the tree; a command's derivation also carries its children.
  drvs = drvsWith rootScope;
}

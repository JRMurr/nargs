# Command tree: definition, metadata and build.
#
# A command node is `{ _nargs = { name; args; text; }; <child> = <node>; ... }`.
# A namespace node is `{ _nargsNamespace = true; <child> = <node>; ... }`: not runnable.
# The tree root is a plain attrset of nodes.
# Any node (root included) may set `_wrapper`, scoped to itself and its subtree.
# Other attrs are ignored, never walked.
{ pkgs }:
let
  inherit (pkgs) lib;

  reserved = [ "_nargs" "_nargsNamespace" "_wrapper" ];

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
      inherit (node._nargs) name args text;
      script = pkgs.writeShellScript "${name}-inner" text;
    in
    pkgs.writeShellScript name (scope.wrap { inherit name script args; });

  drvsWith = outer: node:
    let
      scope = scopeFor outer node;
      kids = lib.mapAttrs (_: drvsWith scope) (children node);
    in
    if node ? _nargs then toDrv scope node // kids else kids;
in
{
  inherit isCommand;

  command = name: args: text: { _nargs = { inherit name args text; }; };

  namespace = attrs: attrs // { _nargsNamespace = true; };

  # Identity; typed in nargs.tix so tix checks a `_wrapper` passed through it.
  wrapper = f: f;

  meta = let go = node: {
    runnable = isCommand node;
    children = lib.mapAttrs (_: go) (children node);
  }; in go;

  # Lazy attrset mirroring the tree; a command's derivation also carries its children.
  drvs = drvsWith rootScope;
}

# Command tree: definition, metadata and build.
#
# A command node is `{ _nargs = { name; args; text; }; <child> = <node>; ... }`.
# The tree root is a plain attrset of nodes plus an optional `_wrapper`.
{ pkgs }:
let
  inherit (pkgs) lib;

  reserved = [ "_nargs" "_wrapper" ];

  defaultWrapper = { script, ... }: ''exec ${script} "$@"'';

  isCommand = v: builtins.isAttrs v && v ? _nargs;

  # Only forces each child to WHNF, never a node's text or derivation.
  children = node: lib.filterAttrs (n: v: !(builtins.elem n reserved) && isCommand v) node;

  toDrv = wrapper: node:
    let
      inherit (node._nargs) name args text;
      script = pkgs.writeShellScript "${name}-inner" text;
    in
    pkgs.writeShellScript name (wrapper { inherit name script args; });

  drvsWith = wrapper: node:
    let kids = lib.mapAttrs (_: drvsWith wrapper) (children node);
    in if isCommand node then toDrv wrapper node // kids else kids;
in
{
  command = name: args: text: { _nargs = { inherit name args text; }; };

  meta = let go = node: {
    runnable = isCommand node;
    children = lib.mapAttrs (_: go) (children node);
  }; in go;

  # Space-separated command paths, sorted.
  commandList = tree:
    let go = prefix: node: lib.concatLists (lib.mapAttrsToList
      (n: v: [ (prefix + n) ] ++ go "${prefix}${n} " v)
      (children node));
    in lib.sort (a: b: a < b) (go "" tree);

  # Lazy attrset mirroring the tree; a command's derivation also carries its children.
  drvs = tree: drvsWith (tree._wrapper or defaultWrapper) tree;
}

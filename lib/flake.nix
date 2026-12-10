# A project's flake inputs and `self`, read from flake.lock (flake-compat style).
# Unlike builtins.getFlake, the project itself is never copied to the store.
#
# TODO: `self` lacks sourceInfo attrs (rev, lastModified, narHash).
{ root }:
let
  inherit (builtins) mapAttrs head tail isList fromJSON readFile substring;

  # A path, so interpolating `self` or a relative input copies it like a flake source.
  rootDir = /. + root;

  lockFile = rootDir + "/flake.lock";
  lock =
    if builtins.pathExists lockFile then fromJSON (readFile lockFile)
    else throw "nargs: ${root}/flake.lock missing; run `nix flake lock`";
  rootKey = lock.root;

  # Node key for an input: a key, or a `follows` path of input names from the root.
  resolve = ref: if isList ref then follow rootKey ref else ref;
  follow = key: path:
    if path == [ ] then key
    else follow (resolve lock.nodes.${key}.inputs.${head path}) (tail path);

  isRelative = p: substring 0 1 p != "/";

  # Source dir of a node; relative path inputs are resolved against their parent's flake dir.
  srcDir = key:
    let
      node = lock.nodes.${key};
      locked = node.locked;
    in
    if key == rootKey then rootDir
    else if locked.type == "path" && isRelative locked.path
    then flakeDir (follow rootKey node.parent) + "/${locked.path}"
    else (builtins.fetchTree (removeAttrs locked [ "dir" ])).outPath;

  flakeDir = key:
    let locked = lock.nodes.${key}.locked or { };
    in srcDir key + (if locked ? dir then "/${locked.dir}" else "");

  inputsOf = key: mapAttrs (_: ref: nodes.${resolve ref}) (lock.nodes.${key}.inputs or { });

  # Mirrors the shape getFlake gives: outputs // { outPath, inputs, outputs, _type }.
  callFlake = key:
    let
      inputs = inputsOf key;
      outputs = (import (flakeDir key + "/flake.nix")).outputs (inputs // { self = result; });
      result = outputs // {
        outPath = srcDir key;
        inherit inputs outputs;
        _type = "flake";
      };
    in
    result;

  nodes = mapAttrs
    (key: node: if node.flake or true then callFlake key else { outPath = srcDir key; })
    lock.nodes;

  # Flakes have outputs beyond outPath; tix can't see through `import`.
  /** type: rootInputs :: { _: { outPath: path | string, ... } } */
  rootInputs = inputsOf rootKey;
  /** type: rootSelf :: { outPath: path | string, ... } */
  rootSelf = nodes.${rootKey};
in
{
  inputs = rootInputs;
  self = rootSelf;
}

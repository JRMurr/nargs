# A command's declared flags (`opts.flags`): validation, the values its text
# and wrappers interpolate, the spec `nargs __parse` reads, and the bash that
# receives the parsed values.
#
# `flags.<name> = { short ? null; description ? ""; type ? "string"; default ? ...; }`
#   string: last one wins; default null (empty)
#   bool:   true if given; no default
#   list:   repeatable; default []
#
# Values live in `__nargs_flag_<name>` (`-` as `_`), exported from the outer
# script to the rest. A bash array can't be exported, so list item `i` travels
# raw in `__nargs_list_<name>__<i>` with the count in `__nargs_list_<name>__n`
# (names have no `_`, so `__` can't collide); each script rebuilds the array.
# Wrappers that clear the environment (`env -i`, `sudo`) lose the values.
# TODO: required flags, choices, `--no-<bool>`, typed positionals.
{ lib }:
let
  inherit (builtins)
    attrNames attrValues elem filter isAttrs isList isString all length match toJSON;

  types = [ "string" "bool" "list" ];
  specKeys = [ "short" "description" "type" "default" ];
  # Taken by --help / -h.
  reservedName = "help";
  reservedShort = "h";

  ident = name: lib.replaceStrings [ "-" ] [ "_" ] name;
  varOf = name: "__nargs_flag_${ident name}";
  transportOf = name: "__nargs_list_${ident name}";

  typeOf = spec: spec.type or "string";

  defaultError = spec:
    let
      type = typeOf spec;
      d = spec.default;
    in
    if !(spec ? default) then null
    else if type == "bool" then "bool flags take no default; they are false unless given"
    else if type == "string" && d != null && !(isString d) then "default must be a string, got ${builtins.typeOf d}"
    else if type == "list" && !(isList d && all isString d) then "default must be a list of strings"
    else null;

  # The first problem with one flag, or null. `-` maps to `_` in the variable,
  # so names may not contain `_`: `a-b` and `a_b` would collide.
  flagError = name: spec:
    let unknown = filter (k: !(elem k specKeys)) (attrNames spec);
    in
    if match "[A-Za-z0-9][A-Za-z0-9-]*" name == null then "name must match [A-Za-z0-9][A-Za-z0-9-]*"
    else if name == reservedName then "--${reservedName} is reserved"
    else if !(isAttrs spec) then "must be an attrset, got ${builtins.typeOf spec}"
    else if unknown != [ ] then "unknown key(s) ${toJSON unknown}; known: ${toJSON specKeys}"
    else if !(elem (typeOf spec) types) then "type must be one of ${toJSON types}, got ${toJSON spec.type}"
    else if (spec.short or null) != null && !(isString spec.short && match "[A-Za-z0-9]" spec.short != null) then "short must be one letter or digit"
    else if (spec.short or null) == reservedShort then "-${reservedShort} is reserved"
    else if !(isString (spec.description or "")) then "description must be a string"
    else defaultError spec;
in
rec {
  # The first problem with a command's flags, or null. Never forces the text:
  # listing must survive any error in it. textError checks it at build time.
  error = flags:
    let
      problems = lib.mapAttrsToList (name: spec: let e = flagError name spec; in if e == null then null else "flag '${name}': ${e}") flags;
      first = lib.findFirst (e: e != null) null problems;
      shorts = filter (s: s != null) (map (s: s.short or null) (attrValues flags));
    in
    if !(isAttrs flags) then "flags must be an attrset, got ${builtins.typeOf flags}"
    else if flags == { } then null
    else if first != null then first
    else if length (lib.unique shorts) != length shorts then "duplicate short flags ${toJSON shorts}"
    else null;

  # Values only reach function text.
  textError = flags: text:
    if flags != { } && !(builtins.isFunction text)
    then "flags need function text: ({ flags, ... }: ''...'')"
    else null;

  # What `flags.<name>` interpolates to: a quoted word, or a list's words.
  # `var` names the variable, for use inside a double-quoted string, where the
  # word's own quotes would end the string.
  values = lib.mapAttrs (name: spec:
    let var = varOf name;
    in
    if typeOf spec == "list"
    then { inherit var; _transport = transportOf name; __toString = _: "\"\${${var}[@]}\""; }
    else { inherit var; __toString = _: "\"\$${var}\""; });

  # Read by `nargs __parse`.
  spec = name: flags: {
    inherit name;
    flags = lib.mapAttrsToList (long: s:
      let type = typeOf s;
      in
      { inherit long type; short = s.short or null; description = s.description or ""; var = varOf long; }
      // lib.optionalAttrs (type == "string") { default = s.default or null; }
      // lib.optionalAttrs (type == "list") { default = s.default or [ ]; transport = transportOf long; })
      flags;
  };

  # Lists as arrays, from their exported items.
  rebuild = vals: lib.concatMapStrings
    (v: ''
      ${v.var}=()
      for ((__nargs_i = 0; __nargs_i < ${v._transport}__n; __nargs_i++)); do
        __nargs_v=${v._transport}__$__nargs_i
        ${v.var}+=("''${!__nargs_v}")
      done
    '')
    (filter (v: v ? _transport) (attrValues vals));

  # Starts the command's outermost script: parse, export, set "$@" to the positionals.
  parse = cli: specFile: vals: ''
    __nargs_parsed=$(${lib.escapeShellArg cli} __parse ${lib.escapeShellArg specFile} "$@") || exit
    eval "$__nargs_parsed"
    unset __nargs_parsed
  '' + rebuild vals;

  # Starts the command's own script: arrays rebuilt, nothing left exported.
  inner = vals:
    let
      lists = filter (v: v ? _transport) (attrValues vals);
      scalars = filter (v: !(v ? _transport)) (attrValues vals);
    in
    rebuild vals
    + lib.optionalString (lists != [ ]) ''
      unset __nargs_i __nargs_v "''${!__nargs_list_@}"
    ''
    + lib.optionalString (scalars != [ ]) "export -n ${toString (map (v: v.var) scalars)}\n";
}

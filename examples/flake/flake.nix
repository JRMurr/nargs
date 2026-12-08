{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  inputs.greeting.url = "path:./greeting";
  inputs.greeting.inputs.nixpkgs.follows = "nixpkgs";

  outputs = _: {
    overlays.default = final: prev: { nargsGreeting = "overlaid"; };
  };
}

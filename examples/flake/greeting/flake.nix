{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { nixpkgs, ... }: {
    text = "hi from input";
    nixpkgsPath = nixpkgs.outPath;
  };
}

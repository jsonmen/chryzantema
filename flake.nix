{
  description = "A Nix flake for llama-cpp-2 with CUDA accelerated capabilities";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      rust-overlay,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
          config.allowUnfree = true;
        };

        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          targets = [ "wasm32-unknown-unknown" ];
        };

        cuda_nvcc = pkgs.cudaPackages.cuda_nvcc;
        cuda_cudart = pkgs.cudaPackages.cuda_cudart;
        libcublas = pkgs.cudaPackages.libcublas;

        # Extract static assets and linker stubs safely from the core runtime package
        cuda_cudart_static = pkgs.lib.getOutput "static" cuda_cudart;
        cuda_cudart_stub = pkgs.lib.getOutput "stubs" cuda_cudart;
        libcublas_static = pkgs.lib.getOutput "static" libcublas;
      in
      {
        devShells.default = pkgs.mkShell.override { stdenv = pkgs.clangStdenv; } {
          nativeBuildInputs = [
            pkgs.pkg-config
            pkgs.cmake
            rustToolchain
            cuda_nvcc
          ];

          buildInputs = with pkgs; [
            openssl
            llama-cpp
            cuda_cudart
            libcublas
          ];

          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          BINDGEN_EXTRA_CLANG_ARGS = [
            "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.llvmPackages.libclang.version}/include"
            "-isystem ${pkgs.stdenv.cc.libc.dev}/include"
          ];

          CUDA_TOOLKIT_ROOT = "${cuda_nvcc}";

          # Appended the stubs path so the linker maps -lcuda correctly at compile time
          RUSTFLAGS = "-L ${cuda_cudart}/lib -L ${cuda_cudart_static}/lib -L ${libcublas}/lib -L ${libcublas_static}/lib -L ${cuda_cudart_stub}/lib/stubs";

          # Add fallback for ambient system drivers (e.g. NixOS /run/opengl-driver/lib or generic Linux /usr/lib64)
          LD_LIBRARY_PATH = "${cuda_cudart}/lib:${libcublas}/lib:/run/opengl-driver/lib:/usr/lib64:/usr/lib";
        };
      }
    );
}

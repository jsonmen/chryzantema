{
  description = "Nix flake for chz and chryzantema workspace with CUDA acceleration";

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
          extensions = [
            "rust-src"
            "clippy"
            "rust-analyzer"
          ];
        };

        customRustPlatform = pkgs.makeRustPlatform {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };

        cuda_nvcc = pkgs.cudaPackages.cuda_nvcc;
        cuda_cudart = pkgs.cudaPackages.cuda_cudart;
        libcublas = pkgs.cudaPackages.libcublas;

        cuda_cudart_static = pkgs.lib.getOutput "static" cuda_cudart;
        cuda_cudart_stubs = pkgs.lib.getOutput "stubs" cuda_cudart;
        libcublas_static = pkgs.lib.getOutput "static" libcublas;

        # FIX 1: Use GCC 13 to avoid nvcc incompatibilities with GCC 14 headers
        rustStdenv = pkgs.gcc13Stdenv;

        commonEnv = {
          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          CUDA_TOOLKIT_ROOT = "${cuda_nvcc}";
          BINDGEN_EXTRA_CLANG_ARGS = [
            "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.llvmPackages.libclang.version}/include"
            "-isystem ${pkgs.stdenv.cc.libc.dev}/include"
          ];
          RUSTFLAGS = "-L ${cuda_cudart}/lib -L ${cuda_cudart_static}/lib -L ${libcublas}/lib -L ${libcublas_static}/lib -L ${cuda_cudart_stubs}/lib/stubs";

          # FIX 2: Limit parallelism to prevent OOM (ptxas signal 11) during CUDA compilation
          CMAKE_BUILD_PARALLEL_LEVEL = "1";
          MAX_JOBS = "1";
        };

        mkWorkspacePackage =
          pname:
          customRustPlatform.buildRustPackage (
            {
              inherit pname;
              version = "0.2.0";
              src = ./.;
              stdenv = rustStdenv; # Apply GCC 13

              cargoLock = {
                lockFile = ./Cargo.lock;
              };

              cargoBuildFlags = [
                "-p"
                pname
              ];
              cargoTestFlags = [
                "-p"
                pname
              ];

              nativeBuildInputs = [
                pkgs.pkg-config
                pkgs.cmake
                cuda_nvcc
              ];

              buildInputs = with pkgs; [
                openssl
                llama-cpp
                cuda_cudart
                libcublas
              ];
            }
            // commonEnv
          );

      in
      {
        packages = {
          default = self.packages.${system}.chz;
          chz = mkWorkspacePackage "chz";
          chryzantema = mkWorkspacePackage "chryzantema";
        };

        apps = {
          chz = (flake-utils.lib.mkApp { drv = self.packages.${system}.chz; }) // {
            meta = {
              description = "chz CLI application";
            };
          };
          chryzantema = (flake-utils.lib.mkApp { drv = self.packages.${system}.chryzantema; }) // {
            meta = {
              description = "chryzantema CLI application";
            };
          };
          default = self.apps.${system}.chz;
        };

        checks = {
          chz-build = self.packages.${system}.chz;
          chryzantema-build = self.packages.${system}.chryzantema;

          clippy = customRustPlatform.buildRustPackage (
            {
              pname = "workspace-clippy";
              version = "0.2.0";
              src = ./.;
              stdenv = rustStdenv; # Apply GCC 13
              cargoLock = {
                lockFile = ./Cargo.lock;
              };

              nativeBuildInputs = [
                pkgs.pkg-config
                pkgs.cmake
                cuda_nvcc
              ];
              buildInputs = with pkgs; [
                openssl
                llama-cpp
                cuda_cudart
                libcublas
              ];

              doCheck = false;

              buildPhase = ''
                runHook preBuild
                # Limit cargo jobs to 1 to prevent ptxas OOM
                cargo clippy -j 1 --workspace --all-targets -- -D warnings
                runHook postBuild
              '';
              installPhase = "touch $out";
            }
            // commonEnv
          );

          fmt = pkgs.stdenv.mkDerivation (
            {
              name = "rust-fmt-check";
              src = ./.;
              nativeBuildInputs = [ rustToolchain ];
              buildPhase = ''
                cargo fmt --all -- --check
              '';
              installPhase = "touch $out";
            }
            // commonEnv
          );
        };

        devShells.default = pkgs.mkShell.override { stdenv = pkgs.clangStdenv; } (
          {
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

            LD_LIBRARY_PATH = "${cuda_cudart}/lib:${libcublas}/lib:/run/opengl-driver/lib:/usr/lib64:/usr/lib";
          }
          // commonEnv
        );
      }
    );
}

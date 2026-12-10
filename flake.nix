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

        # Single source of truth for the C/C++/CUDA host stdenv.
        # Switch to `pkgs.stdenv` if you want to test the nixpkgs default GCC instead of GCC 13.
        targetStdenv = pkgs.gcc13Stdenv;

        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          targets = [ "wasm32-unknown-unknown" ];
          extensions = [
            "rust-src"
            "clippy"
            "rust-analyzer"
          ];
        };

        customRustPlatform = (pkgs.makeRustPlatform.override { stdenv = targetStdenv; }) {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };

        cuda_nvcc = pkgs.cudaPackages.cuda_nvcc;
        cuda_cudart = pkgs.cudaPackages.cuda_cudart;
        libcublas = pkgs.cudaPackages.libcublas;

        cuda_cudart_static = pkgs.lib.getOutput "static" cuda_cudart;
        cuda_cudart_stubs = pkgs.lib.getOutput "stubs" cuda_cudart;
        libcublas_static = pkgs.lib.getOutput "static" libcublas;

        commonEnv = {
          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          CUDA_TOOLKIT_ROOT = "${cuda_nvcc}";
          BINDGEN_EXTRA_CLANG_ARGS = [
            "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.llvmPackages.libclang.version}/include"
            "-isystem ${targetStdenv.cc.libc.dev}/include"
          ];
          RUSTFLAGS = "-L ${cuda_cudart}/lib -L ${cuda_cudart_static}/lib -L ${libcublas}/lib -L ${libcublas_static}/lib -L ${cuda_cudart_stubs}/lib/stubs";
          RUST_MIN_STACK = "2147483648";

          CC = "${targetStdenv.cc}/bin/gcc";
          CXX = "${targetStdenv.cc}/bin/g++";
          CUDAHOSTCXX = "${targetStdenv.cc}/bin/g++";

          CMAKE_BUILD_PARALLEL_LEVEL = "1";
          MAX_JOBS = "1";

          LLAMA_CPP_SYS_2_CMAKE_ARGS = "-DCMAKE_BUILD_PARALLEL_LEVEL=1 -DCMAKE_CUDA_ARCHITECTURES=86";
        };

        getVersion =
          tomlPath:
          let
            cargoToml = builtins.fromTOML (builtins.readFile (toString tomlPath));
          in
          cargoToml.package.version or cargoToml.workspace.package.version or "0.0.0-dev";

        mkWorkspacePackage =
          pname:
          let
            crateTomlPath = ./${pname}/Cargo.toml;

            version =
              if builtins.pathExists crateTomlPath then getVersion crateTomlPath else getVersion ./Cargo.toml;
          in
          customRustPlatform.buildRustPackage (
            {
              inherit pname version;
              src = ./.;
              stdenv = targetStdenv;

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
                targetStdenv.cc
                pkgs.pkg-config
                pkgs.cmake
                cuda_nvcc
              ];

              buildInputs = with pkgs; [
                openssl
                cuda_cudart
                libcublas
              ];
            }
            // commonEnv
          );

        rootVersion = getVersion ./Cargo.toml;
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
              version = rootVersion;
              src = ./.;
              stdenv = targetStdenv;
              cargoLock = {
                lockFile = ./Cargo.lock;
              };

              nativeBuildInputs = [
                targetStdenv.cc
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
                cargo clippy -j 1 --workspace --all-targets -- -D warnings
                runHook postBuild
              '';
              installPhase = "touch $out";
            }
            // commonEnv
          );

          fmt = targetStdenv.mkDerivation (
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

        devShells.default = pkgs.mkShell.override { stdenv = targetStdenv; } (
          {
            nativeBuildInputs = [
              targetStdenv.cc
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

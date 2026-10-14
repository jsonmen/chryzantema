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

        rustStdenv = pkgs.gcc13Stdenv;

        commonEnv = {
          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          CUDA_TOOLKIT_ROOT = "${cuda_nvcc}";
          BINDGEN_EXTRA_CLANG_ARGS = [
            "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.llvmPackages.libclang.version}/include"
            "-isystem ${pkgs.stdenv.cc.libc.dev}/include"
          ];
          RUSTFLAGS = "-L ${cuda_cudart}/lib -L ${cuda_cudart_static}/lib -L ${libcublas}/lib -L ${libcublas_static}/lib -L ${cuda_cudart_stubs}/lib/stubs";

          CMAKE_BUILD_PARALLEL_LEVEL = "1";
          MAX_JOBS = "1";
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
            # Adjust this path if your crates are in a subdirectory (e.g., ./crates/${pname}/Cargo.toml)
            crateTomlPath = ./${pname}/Cargo.toml;

            # Use the crate's version if it exists, otherwise fallback to the root workspace version
            version =
              if builtins.pathExists crateTomlPath then getVersion crateTomlPath else getVersion ./Cargo.toml;
          in
          customRustPlatform.buildRustPackage (
            {
              inherit pname version; # Dynamically inherited!
              src = ./.;
              stdenv = rustStdenv;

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

        # Get root version for workspace-wide checks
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
              stdenv = rustStdenv;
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

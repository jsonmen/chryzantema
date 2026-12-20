{
  description = "Portable Nix flake for chryzantema workspace (llama-cpp-inference / openai-inference)";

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
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ (import rust-overlay) ];
          config.allowUnfree = true;
        };

        stdenv = pkgs.gcc13Stdenv;

        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          targets = [ "wasm32-unknown-unknown" ];
          extensions = [
            "rust-src"
            "clippy"
            "rust-analyzer"
          ];
        };

        rustPlatform = (pkgs.makeRustPlatform.override { inherit stdenv; }) {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };

        cuda = pkgs.cudaPackages;
        cudaStatic = p: pkgs.lib.getOutput "static" p;
        cudaStubs = p: pkgs.lib.getOutput "stubs" p;

        cudaLinkDirs = [
          "${cuda.cuda_cudart}/lib"
          "${cudaStatic cuda.cuda_cudart}/lib"
          "${cudaStubs cuda.cuda_cudart}/lib/stubs"
          "${cuda.libcublas}/lib"
          "${cudaStatic cuda.libcublas}/lib"
        ];

        cudaRuntimeDirs = [
          "/run/opengl-driver/lib"
          "${cuda.cuda_cudart}/lib"
          "${cuda.libcublas}/lib"
        ];

        readVersion =
          path:
          let
            toml = builtins.fromTOML (builtins.readFile (toString path));
          in
          toml.package.version or toml.workspace.package.version or "0.0.0-dev";

        crateVersion =
          if builtins.pathExists ./chryzantema/Cargo.toml then
            readVersion ./chryzantema/Cargo.toml
          else
            readVersion ./Cargo.toml;

        rootVersion = readVersion ./Cargo.toml;

        baseEnv = {
          RUST_MIN_STACK = "2147483648";
          CC = "${stdenv.cc}/bin/gcc";
          CXX = "${stdenv.cc}/bin/g++";
        };

        cudaEnv = {
          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.llvmPackages.libclang.version}/include -isystem ${stdenv.cc.libc.dev}/include";
          CUDA_TOOLKIT_ROOT = "${cuda.cuda_nvcc}";
          CUDAHOSTCXX = "${stdenv.cc}/bin/g++";
        };

        cudaRustFlags = (map (d: "-L native=${d}") cudaLinkDirs) ++ [
          "-C"
          "link-arg=-Wl,-rpath,/run/opengl-driver/lib"
        ];

        cudaInjectHook = ''
          for dir in ${pkgs.lib.concatStringsSep " " cudaLinkDirs}; do
            if [ -d "$dir" ]; then
              export RUSTFLAGS="''${RUSTFLAGS:-} -L native=$dir"
            fi
          done
          export RUSTFLAGS="''${RUSTFLAGS:-} -C link-arg=-Wl,-rpath,/run/opengl-driver/lib"

          add_encoded_flag() {
            if [ -n "''${CARGO_ENCODED_RUSTFLAGS:-}" ]; then
              export CARGO_ENCODED_RUSTFLAGS="''${CARGO_ENCODED_RUSTFLAGS}"$'\x1f'"$1"
            else
              export CARGO_ENCODED_RUSTFLAGS="$1"
            fi
          }

          for dir in ${pkgs.lib.concatStringsSep " " cudaLinkDirs}; do
            if [ -d "$dir" ]; then
              add_encoded_flag "-L"
              add_encoded_flag "native=$dir"
            fi
          done
          add_encoded_flag "-C"
          add_encoded_flag "link-arg=-Wl,-rpath,/run/opengl-driver/lib"
        '';

        mkChryzantemaImpl =
          {
            backend ? "llama-cpp-inference", # "llama-cpp-inference" | "openai-inference"
            withCuda ? true,
          }:
          let
            isLlama = backend == "llama-cpp-inference";
            useCuda = isLlama && withCuda;

            featureArgs = [
              "--no-default-features"
              "--features"
              backend
            ];

            suffix = if isLlama then (if useCuda then "cuda" else "cpu") else "openai";
          in
          rustPlatform.buildRustPackage (
            baseEnv
            // pkgs.lib.optionalAttrs useCuda cudaEnv
            // {
              pname = "chryzantema-${suffix}";
              version = crateVersion;
              src = ./.;
              inherit stdenv;

              cargoLock.lockFile = ./Cargo.lock;
              cargoBuildFlags = [
                "-p"
                "chryzantema"
              ]
              ++ featureArgs;
              cargoTestFlags = [
                "-p"
                "chryzantema"
              ]
              ++ featureArgs;

              nativeBuildInputs = [
                stdenv.cc
                pkgs.pkg-config
              ]
              ++ pkgs.lib.optionals useCuda [
                pkgs.cmake
                cuda.cuda_nvcc
              ];

              buildInputs = [
                pkgs.openssl
              ]
              ++ pkgs.lib.optionals useCuda [
                cuda.cuda_cudart
                (cudaStatic cuda.cuda_cudart)
                (cudaStubs cuda.cuda_cudart)
                cuda.libcublas
                (cudaStatic cuda.libcublas)
              ];

              preBuild = pkgs.lib.optionalString useCuda cudaInjectHook;
              preCheck = pkgs.lib.optionalString useCuda cudaInjectHook;
            }
            // pkgs.lib.optionalAttrs useCuda {
              RUSTFLAGS = pkgs.lib.concatStringsSep " " cudaRustFlags;
            }
          );

        mkChryzantema = pkgs.lib.makeOverridable mkChryzantemaImpl;

        chryzantemaCuda = mkChryzantema {
          backend = "llama-cpp-inference";
          withCuda = true;
        };
        chryzantemaCpu = mkChryzantema {
          backend = "llama-cpp-inference";
          withCuda = false;
        };
        chryzantemaOpenAI = mkChryzantema {
          backend = "openai-inference";
          withCuda = false;
        };
      in
      {
        packages = {
          default = chryzantemaCuda;
          chryzantema = chryzantemaCuda;
          chryzantema-cuda = chryzantemaCuda;
          chryzantema-cpu = chryzantemaCpu;
          chryzantema-openai = chryzantemaOpenAI;
        };

        apps = {
          default = flake-utils.lib.mkApp { drv = chryzantemaCuda; };
          chryzantema = flake-utils.lib.mkApp { drv = chryzantemaCuda; };
          chryzantema-cpu = flake-utils.lib.mkApp { drv = chryzantemaCpu; };
          chryzantema-openai = flake-utils.lib.mkApp { drv = chryzantemaOpenAI; };
        };

        checks = {
          chryzantema-cuda = chryzantemaCuda;
          chryzantema-cpu = chryzantemaCpu;
          chryzantema-openai = chryzantemaOpenAI;

          clippy = rustPlatform.buildRustPackage (
            baseEnv
            // cudaEnv
            // {
              pname = "workspace-clippy";
              version = rootVersion;
              src = ./.;
              inherit stdenv;

              cargoLock.lockFile = ./Cargo.lock;
              nativeBuildInputs = [
                stdenv.cc
                pkgs.pkg-config
                pkgs.cmake
                cuda.cuda_nvcc
              ];
              buildInputs = [
                pkgs.openssl
                cuda.cuda_cudart
                (cudaStatic cuda.cuda_cudart)
                (cudaStubs cuda.cuda_cudart)
                cuda.libcublas
                (cudaStatic cuda.libcublas)
              ];

              doCheck = false;

              buildPhase = ''
                runHook preBuild
                ${cudaInjectHook}
                cargo clippy --workspace --all-targets -- -D warnings
                runHook postBuild
              '';

              installPhase = "touch $out";
            }
          );

          fmt = stdenv.mkDerivation {
            name = "rust-fmt-check";
            src = ./.;
            nativeBuildInputs = [ rustToolchain ];
            buildPhase = "cargo fmt --all -- --check";
            installPhase = "touch $out";
          };
        };

        devShells.default = pkgs.mkShell.override { inherit stdenv; } (
          baseEnv
          // cudaEnv
          // {
            nativeBuildInputs = [
              stdenv.cc
              pkgs.pkg-config
              pkgs.cmake
              pkgs.nodejs
              rustToolchain
              cuda.cuda_nvcc
            ];

            buildInputs = [
              pkgs.openssl
              cuda.cuda_cudart
              (cudaStatic cuda.cuda_cudart)
              (cudaStubs cuda.cuda_cudart)
              cuda.libcublas
              (cudaStatic cuda.libcublas)
            ];

            shellHook = ''
              ${cudaInjectHook}

              for rt_dir in ${pkgs.lib.concatStringsSep " " cudaRuntimeDirs}; do
                if [ -d "$rt_dir" ]; then
                  case ":''${LD_LIBRARY_PATH:-}:" in
                    *":$rt_dir:"*) ;;
                    *) export LD_LIBRARY_PATH="$rt_dir''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ;;
                  esac
                fi
              done
            '';
          }
        );
      }
    )
    // {
      overlays.default = final: _prev: {
        chryzantema = self.packages.${final.stdenv.hostPlatform.system}.chryzantema;
        chryzantema-cpu = self.packages.${final.stdenv.hostPlatform.system}.chryzantema-cpu;
        chryzantema-openai = self.packages.${final.stdenv.hostPlatform.system}.chryzantema-openai;
      };

      nixosModules.default =
        {
          config,
          lib,
          pkgs,
          ...
        }:
        let
          cfg = config.programs.chryzantema;
          sys = pkgs.stdenv.hostPlatform.system;
          pkgSet = self.packages.${sys};
        in
        {
          options.programs.chryzantema = {
            enable = lib.mkEnableOption "chryzantema CLI";
            backend = lib.mkOption {
              type = lib.types.enum [
                "llama-cpp-inference"
                "openai-inference"
              ];
              default = "llama-cpp-inference";
              description = "Inference backend feature to compile.";
            };
            withCuda = lib.mkOption {
              type = lib.types.bool;
              default = true;
              description = "Enable CUDA when using llama-cpp-inference (ignored for openai-inference).";
            };
          };

          config = lib.mkIf cfg.enable {
            environment.systemPackages = [
              (
                if cfg.backend == "openai-inference" then
                  pkgSet.chryzantema-openai
                else if cfg.withCuda then
                  pkgSet.chryzantema-cuda
                else
                  pkgSet.chryzantema-cpu
              )
            ];
          };
        };
    };
}

{
  description = "Portable Nix flake for chryzantema workspace (CUDA and CPU)";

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

        # Link-time directories only (never put stubs into runtime LD_LIBRARY_PATH/rpath).
        cudaLinkDirs = [
          "${cuda_cudart}/lib"
          "${cuda_cudart_static}/lib"
          "${cuda_cudart_stubs}/lib/stubs"
          "${libcublas}/lib"
          "${libcublas_static}/lib"
        ];

        # Runtime library directories for non-stub CUDA runtime/math libs.
        # /run/opengl-driver/lib provides the host NVIDIA driver (libcuda.so.1) on NixOS
        # and is safely ignored by the dynamic linker on systems where it does not exist.
        cudaRuntimeDirs = [
          "/run/opengl-driver/lib"
          "${cuda_cudart}/lib"
          "${libcublas}/lib"
        ];

        getVersion =
          tomlPath:
          let
            cargoToml = builtins.fromTOML (builtins.readFile (toString tomlPath));
          in
          cargoToml.package.version or cargoToml.workspace.package.version or "0.0.0-dev";

        crateVersion =
          let
            crateTomlPath = ./chryzantema/Cargo.toml;
          in
          if builtins.pathExists crateTomlPath then getVersion crateTomlPath else getVersion ./Cargo.toml;

        rootVersion = getVersion ./Cargo.toml;

        mkChryzantema =
          {
            pname,
            withCuda,
          }:
          let
            cudaNativeInputs = pkgs.lib.optionals withCuda [
              pkgs.cmake
              cuda_nvcc
            ];

            cudaBuildInputs = pkgs.lib.optionals withCuda [
              cuda_cudart
              cuda_cudart_static
              cuda_cudart_stubs
              libcublas
              libcublas_static
            ];

            cudaLinkFlags = pkgs.lib.optionals withCuda (
              (map (dir: "-L native=${dir}") cudaLinkDirs)
              ++ [
                "--cfg"
                "llama_cpp"
                "-C"
                "link-arg=-Wl,-rpath,/run/opengl-driver/lib"
              ]
            );

            injectFlagsHook =
              if withCuda then
                ''
                  for dir in ${pkgs.lib.concatStringsSep " " cudaLinkDirs}; do
                    if [ -d "$dir" ]; then
                      export RUSTFLAGS="''${RUSTFLAGS:-} -L native=$dir"
                    fi
                  done
                  export RUSTFLAGS="''${RUSTFLAGS:-} --cfg llama_cpp -C link-arg=-Wl,-rpath,/run/opengl-driver/lib"

                  # Keep CARGO_ENCODED_RUSTFLAGS in sync so buildRustPackage hooks don't drop flags.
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
                  add_encoded_flag "--cfg"
                  add_encoded_flag "llama_cpp"
                  add_encoded_flag "-C"
                  add_encoded_flag "link-arg=-Wl,-rpath,/run/opengl-driver/lib"
                ''
              else
                "";

            cargoFeatures = pkgs.lib.optionals withCuda [ "llama-cpp-inference" ];
          in
          customRustPlatform.buildRustPackage (
            {
              inherit pname;
              version = crateVersion;
              src = ./.;
              stdenv = targetStdenv;

              cargoLock = {
                lockFile = ./Cargo.lock;
              };

              cargoBuildFlags = [
                "-p"
                "chryzantema"
              ]
              ++ pkgs.lib.optionals (cargoFeatures != [ ]) [
                "--features"
                (pkgs.lib.concatStringsSep "," cargoFeatures)
              ];

              cargoTestFlags = [
                "-p"
                "chryzantema"
              ]
              ++ pkgs.lib.optionals (cargoFeatures != [ ]) [
                "--features"
                (pkgs.lib.concatStringsSep "," cargoFeatures)
              ];

              nativeBuildInputs = [
                targetStdenv.cc
                pkgs.pkg-config
              ]
              ++ cudaNativeInputs;

              buildInputs = [
                pkgs.openssl
              ]
              ++ cudaBuildInputs;

              LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
              BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.llvmPackages.libclang.version}/include -isystem ${targetStdenv.cc.libc.dev}/include";
              RUST_MIN_STACK = "2147483648";
              CC = "${targetStdenv.cc}/bin/gcc";
              CXX = "${targetStdenv.cc}/bin/g++";
              CMAKE_BUILD_PARALLEL_LEVEL = "12";
              MAX_JOBS = "12";

              preBuild = injectFlagsHook;
              preCheck = injectFlagsHook;
            }
            // pkgs.lib.optionalAttrs withCuda {
              CUDA_TOOLKIT_ROOT = "${cuda_nvcc}";
              CUDAHOSTCXX = "${targetStdenv.cc}/bin/g++";
              LLAMA_CPP_SYS_2_CMAKE_ARGS = "-DCMAKE_BUILD_PARALLEL_LEVEL=12";
              RUSTFLAGS = pkgs.lib.concatStringsSep " " cudaLinkFlags;
            }
          );

        chryzantemaCuda = mkChryzantema {
          pname = "chryzantema";
          withCuda = true;
        };

        chryzantemaCpu = mkChryzantema {
          pname = "chryzantema-cpu";
          withCuda = false;
        };
      in
      {
        packages = {
          default = chryzantemaCuda;
          chryzantema = chryzantemaCuda;
          chryzantema-cpu = chryzantemaCpu;
        };

        apps = {
          chryzantema = (flake-utils.lib.mkApp { drv = chryzantemaCuda; }) // {
            meta = {
              description = "chryzantema CLI application (CUDA)";
            };
          };
          chryzantema-cpu = (flake-utils.lib.mkApp { drv = chryzantemaCpu; }) // {
            meta = {
              description = "chryzantema CLI application (CPU)";
            };
          };
          default = self.apps.${system}.chryzantema;
        };

        checks = {
          chryzantema-cuda-build = chryzantemaCuda;
          chryzantema-cpu-build = chryzantemaCpu;

          clippy = customRustPlatform.buildRustPackage {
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

            buildInputs = [
              pkgs.openssl
              cuda_cudart
              cuda_cudart_static
              cuda_cudart_stubs
              libcublas
              libcublas_static
            ];

            LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
            BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.llvmPackages.libclang.version}/include -isystem ${targetStdenv.cc.libc.dev}/include";
            RUST_MIN_STACK = "2147483648";
            CC = "${targetStdenv.cc}/bin/gcc";
            CXX = "${targetStdenv.cc}/bin/g++";
            CUDA_TOOLKIT_ROOT = "${cuda_nvcc}";
            CUDAHOSTCXX = "${targetStdenv.cc}/bin/g++";
            CMAKE_BUILD_PARALLEL_LEVEL = "6";
            MAX_JOBS = "6";
            LLAMA_CPP_SYS_2_CMAKE_ARGS = "-DCMAKE_BUILD_PARALLEL_LEVEL=6";

            doCheck = false;

            buildPhase = ''
              runHook preBuild
              for dir in ${pkgs.lib.concatStringsSep " " cudaLinkDirs}; do
                if [ -d "$dir" ]; then
                  export RUSTFLAGS="''${RUSTFLAGS:-} -L native=$dir"
                fi
              done
              export RUSTFLAGS="''${RUSTFLAGS:-} --cfg llama_cpp -C link-arg=-Wl,-rpath,/run/opengl-driver/lib"
              cargo clippy -j 1 --workspace --all-targets -- -D warnings
              runHook postBuild
            '';

            installPhase = "touch $out";
          };

          fmt = targetStdenv.mkDerivation {
            name = "rust-fmt-check";
            src = ./.;
            nativeBuildInputs = [ rustToolchain ];
            buildPhase = ''
              cargo fmt --all -- --check
            '';
            installPhase = "touch $out";
          };
        };

        devShells.default = pkgs.mkShell.override { stdenv = targetStdenv; } {
          nativeBuildInputs = [
            targetStdenv.cc
            pkgs.pkg-config
            pkgs.cmake
            rustToolchain
            cuda_nvcc
          ];

          buildInputs = [
            pkgs.openssl
            cuda_cudart
            cuda_cudart_static
            cuda_cudart_stubs
            libcublas
            libcublas_static
          ];

          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.llvmPackages.libclang.version}/include -isystem ${targetStdenv.cc.libc.dev}/include";
          RUST_MIN_STACK = "2147483648";
          CC = "${targetStdenv.cc}/bin/gcc";
          CXX = "${targetStdenv.cc}/bin/g++";
          CUDA_TOOLKIT_ROOT = "${cuda_nvcc}";
          CUDAHOSTCXX = "${targetStdenv.cc}/bin/g++";
          CMAKE_BUILD_PARALLEL_LEVEL = "6";
          MAX_JOBS = "6";
          LLAMA_CPP_SYS_2_CMAKE_ARGS = "-DCMAKE_BUILD_PARALLEL_LEVEL=6";

          shellHook = ''
            for dir in ${pkgs.lib.concatStringsSep " " cudaLinkDirs}; do
              if [ -d "$dir" ]; then
                export RUSTFLAGS="''${RUSTFLAGS:-} -L native=$dir"
              fi
            done
            export RUSTFLAGS="''${RUSTFLAGS:-} --cfg llama_cpp -C link-arg=-Wl,-rpath,/run/opengl-driver/lib"

            # Only prepend runtime dirs that exist on this host (avoids empty or non-existent entries).
            for rt_dir in ${pkgs.lib.concatStringsSep " " cudaRuntimeDirs}; do
              if [ -d "$rt_dir" ]; then
                case ":''${LD_LIBRARY_PATH:-}:" in
                  *":$rt_dir:"*) ;;
                  *) export LD_LIBRARY_PATH="$rt_dir''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ;;
                esac
              fi
            done
          '';
        };
      }
    );
}

# 🌸 Chryzantema

> An event-driven, modular terminal runtime and plugin framework built in Rust.

**Chryzantema** is an ecosystem built around a central Unix-socket server, a Petal Manager, and an IPC event protocol. By design, the core runtime is completely model-agnostic—capabilities are attached via background workers (**Petals**), ranging from high-performance native Rust execution (like local GGUF inferencing) to sandboxed Wasm micro-utilities.

![Showcase image](assets/showcase.png)

---

## ⚙️ Core Components

* **`chryzantema` (Primary CLI & Control Plane):** The core command-line utility for the entire framework. It launches the background server, provides an interactive REPL, and lets you experiment or debug by dispatching raw JSON/string payloads directly to any registered Petal.
* **`chz` (TUI Client):** A dedicated, interactive terminal interface that acts as another client for Chryzantema, offering a familiar chat format for model interaction.
* **Petal Ecosystem:**
  * **Native Rust Petals:** High-performance, unconstrained modules (e.g., direct GGUF model inferencing via `llama-cpp-2`).
  * **Wasm Petals (Extism):** Lightweight, portable utilities auto-loaded at startup with memory safety and strict capability limits.

---

## 🛠 Framework Architecture

Chryzantema decouples client interfaces, core event routing, and worker capabilities over Unix Domain Sockets:

* **Core Runtime:** Manages worker lifecycles, event loops, and length-prefixed binary socket communication.
* **Rust PDK:** An ergonomic API built on event callbacks (avoiding deeply nested `match` blocks) for authoring native Rust petals.
* **Wasm PDK (Extism):** Simple SDK for developing auto-discoverable Wasm tools without needing to recompile the core server.

---

## 🚀 Quick Start

1. **Launch the Chryzantema server:**
```bash
chryzantema
```

2. **Open the interactive chat TUI:**
```bash
chz chat
```


3. **Send raw events directly to a Petal via the CLI (or enter the REPL):**
*\*Note: repl uses same syntax as regular cli but it holds connection*
```bash
chryzantema send wasm_random_quote get_random_quote ""
chryzantema repl
```
In repl:
```bash
> send wasm_random_quote get_random_quote ""
```

---
## 📦 Installation & Setup

> **Note:** Linux is currently the only supported platform.

1. **Clone the repository:**
```bash
git clone https://github.com/jsonmen/chryzantema.git
cd chryzantema
```
### Option 1: Nix (Recommended)
```bash
# Install binaries directly
nix profile install .#chz .#chryzantema

# Or build locally
nix build .#chryzantema .#chz
```

### Option 2: Cargo
**Prerequisites:** Ensure you have the Rust toolchain (`cargo`, `rustc`), CUDA,  and standard C/C++ build tools installed. (or you can just install nix and everything will work out of the box 😏)

```bash
# Install binaries
cargo install --path . --bin chz --bin chryzantema

# Or build release binaries locally
cargo build --release --bin chz --bin chryzantema
```

## 🪻 Petals
Comprehensive documentation and plugin templates are currently in progress. In the meantime, you can explore functional examples (for both rust and wasm petals) in the [`/petals`](./petals) directory.

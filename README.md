# 🌸 Chryzantema

**Chryzantema** is an ecosystem built around a central Unix-socket server, a Petal Manager, and an IPC event protocol. By design, the core runtime is completely model-agnostic meaning capabilities are attached via background workers (**Petals**), ranging from high-performance native Rust execution (like local GGUF inferencing) to sandboxed Wasm micro-utilities.

![Showcase image](assets/showcase.gif)

---

## ⚙️ Core Components

- **`chryzantema` (Server, CLI & Control Plane):** Launches the background server, provides an interactive REPL, and lets you debug by dispatching raw payloads directly to any registered Petal.
- **Petal Manager (`chryzantema_pm`):** Holds all Petal instances, handles registration/bootstrap, and manages execution threads per event.
---

## 🛠 Architecture

![Architechture image](assets/architecture.svg)

### Blocks
1. **Core**
   - Reads events concurrently from the socket and immediately dispatches each one to a separate execution thread (non-blocking dispatch + await) with a return channel.
   - Pulls completed results from the return channel and writes them back to the socket concurrently.
2. **Socket**
   - Standard Unix domain socket used for transport.
3. **Plugin Manager (Petal Manager)**
   - Owns all Petal senders and manages per-event execution threads.
4. **Plugin (Petal)**
   - Conceptually a pack of tools (events) callable by an LLM, split into **Wasm** and **Rust** runtimes.
5. **Plugin Runtime & Registration**
   - Petals implement the `DynamicPetal` trait.
   - Registration lives in `initialize_system` (`chryzantema_pm::bootstrap`).
6. **Petals:**
   - **Wasm Petals:** Best for small, portable utilities without recompiling Chryzantema.
   - **Rust Petals:** Best for heavy lifting (such as local GGUF inference); require recompiling Chryzantema.


### Event Flows

<details>
<summary><strong>Standard Event Flow</strong></summary>

1. The Harness triggers an event over the socket.
2. The Core reads the event, maps it to the target plugin, and dispatches it for execution.
3. The plugin executes the event and returns the result to the Core.
4. The Core writes the result back to the socket.
5. The Harness reads from the socket, matches the event by ID, and checks for a waiting listener or request.
6. If a match exists, the Harness routes the result back to the original requester.

</details>

<details>
<summary><strong>Special Event: Approval Flow</strong></summary>

1. The Harness triggers a regular event over the socket to the Core.
2. The Core maps it to the plugin, which starts executing and requests user approval.
3. A special approval request enters the Core via the special event channel.
4. The Core registers it and sends it to the socket using the original event ID.
5. The Harness matches the ID to an active request and prompts the user.
6. The user's decision is sent back over the socket.
7. The Core reads the decision, matches the approval ID, and verifies a pending decision exists.
8. If valid, the Core forwards the decision to the plugin over its mapped channel.
9. The plugin finishes execution and returns the final result to the Core.
10. The Core sends the result back to the socket, where the Harness matches it by ID and delivers it.

</details>

<details>
<summary><strong>Special Event: Stream Flow</strong></summary>

1. The Harness triggers a regular event over the socket to the Core.
2. The Core maps it to the plugin, which begins continuous streaming (e.g., token/word batches).
3. A special request enters the Core via the special event channel.
4. The Core takes a receiver channel; the sender stays in the Wasm runtime (for Wasm Petals) or inside the plugin (for Rust Petals).
5. The Core notifies the Harness that the stream has started.
6. The plugin pushes batches through the channel; the Core forwards each batch to the socket.
7. The Harness matches each batch to a listener by stream ID and renders it.
8. On completion, the Core sends a stream-end signal over the socket.
9. The Harness matches the stream ID and closes the stream.

</details>

---

## 🚀 Quick Start

1. **Launch the Chryzantema server:**
```bash
   chryzantema

```
2. **Connect a harness:**
Run **chz** or any client that speaks the IPC event protocol over the Unix socket.

3. **Send raw events via CLI or REPL** *(REPL keeps the connection open using the same syntax)*:
```bash
chryzantema send wasm_random_quote get_random_quote ""
chryzantema repl

```
In repl:

```text
> send wasm_random_quote get_random_quote ""

```

---

## Installation

The quickest install is the prebuilt **`openai-inference`** binary (~35 MiB), which works with OpenAI-compatible endpoints (including Ollama and standalone `llama.cpp` servers) without bundling CUDA:

```bash
curl -fsSL https://raw.githubusercontent.com/jsonmen/chryzantema/main/install.sh | sh

```

Custom install directory:

```bash
curl -fsSL https://raw.githubusercontent.com/jsonmen/chryzantema/main/install.sh | sh -s -- --dir /usr/local/bin

```

### NixOS / Flakes

Add the flake input and enable the module (defaults to `openai-inference` for fast builds; `llama-cpp-inference` CPU/CUDA remain opt-in):

```nix
{
  inputs.chryzantema.url = "github:jsonmen/chryzantema";

  outputs = { self, nixpkgs, chryzantema, ... }: {
    nixosConfigurations.your-host = nixpkgs.lib.nixosSystem {
      modules = [
        chryzantema.nixosModules.default
        {
          programs.chryzantema = {
            enable = true;
            backend = "openai-inference"; # or "llama-cpp-inference"
            withCuda = false;             # only used with llama-cpp-inference
          };
        }
      ];
    };
  };
}

```

Or run directly without installing:

```bash
nix run github:jsonmen/chryzantema

```

---

## 📦 Build

> **Note:** Linux is currently the only supported platform. Prebuilt CI releases only ship `openai-inference`; embedded `llama-cpp-inference` builds (~1 GiB with CUDA) are meant to be built locally.

1. **Clone the repository:**

```bash
git clone https://github.com/jsonmen/chryzantema.git
cd chryzantema

```

2. **Build or install with Nix:**

```bash
# Default (openai-inference)
nix build .#chryzantema-openai
nix profile install .#chryzantema-openai

# Opt-in embedded llama.cpp (heavy)
nix build .#chryzantema-cpu
nix build .#chryzantema-cuda

```

---

## 🪻 Petals

Comprehensive documentation and plugin templates are in progress. In the meantime, check the examples for both Rust and Wasm Petals in [`/petals`](./petals).


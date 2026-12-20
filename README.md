# 🌸 Chryzantema

**Chryzantema** is an ecosystem built around a central Unix-socket server, a Petal Manager, and an IPC event protocol. By design, the core runtime is completely modular meaning capabilities are attached via background workers (**Petals**), ranging from high-performance native Rust execution (like local GGUF inferencing) to sandboxed Wasm micro-utilities.

![Showcase image](assets/showcase.gif)

## ⚙️ Features
- **Custom harness support:** Use [chz](https://github.com/jsonmen/chz) (the native harness) out of the box, or build your own tailored harness with `chryzantema-hdk`.
- **Fault-isolated plugin architecture:** Modular design ensures that if one plugin crashes, the rest of the system keeps running smoothly.
- **Multi-language extensibility:** Build native Wasm Petals in 10+ programming languages using the [Extism PDK](https://extism.org/).
- **Local AI inference:** Run models directly on your machine using `.gguf` files. (look at `Instalation` section)
- **OpenAI-compatible API:** Drop-in compatibility with existing OpenAI SDKs, tools, and workflows.
- **MCP support:** Connect seamlessly with Model Context Protocol servers and tools.
- **Built in Rust:** Low memory footprint and native performance without heavy runtime dependencies.

## ⚠️ Caveats
- **Thinking levels not yet supported:** This is on the roadmap and coming soon.
- **Incomplete documentation:** Some functions and modules may still lack full docs while the API settles.
- **Early development:** The project is still raw, so you may run into bugs. If you spot one, please [open an issue](https://github.com/jsonmen/chryzantema/issues/new) your reports help a lot!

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
nix run github:jsonmen/chryzantema#chryzantema-openai

```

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

## 🪻 Petals

There are very few rules for developing a Chryzantema petal—the main requirement is that every petal implements a `metadata` function (otherwise it is omitted). Optional hooks like `config()` can also be exposed when a petal needs host-managed settings.

See [common-petals](https://github.com/jsonmen/common-petals) for Wasm and Rust petal examples and how they are registered.

## MCP

Add MCP servers in `$HOME/.config/chryzantema/mcp.json` using the `mcpServers` format. Environment variables (such as `${GITHUB_TOKEN}`) are resolved automatically from the host environment.

```json
{
  "mcpServers": {
    "filesystem": {
      "type": "stdio",
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/workspace"],
      "cwd": "/workspace",
      "env": {
        "LOG_LEVEL": "info"
      }
    },
    "github": {
      "type": "http",
      "url": "https://api.githubcopilot.com/mcp/",
      "headers": {
        "Authorization": "Bearer ${GITHUB_TOKEN}"
      }
    }
  }
}
```

## Roadmap


- **OpenAI-compatible API endpoints:** Expose Chryzantema's tool execution loop and generation handling so external harnesses can use it as a backend.
- **MCP server mode:** Expose Chryzantema petals/tools over MCP so other harnesses can reuse them.
- **Safer host functions (without prompt fatigue):** Add guardrails around host functions (which currently execute actions or read files with minimal checks), keeping approval prompts rare and high-signal so users actually read them rather than reflexively pressing `y`.

## Models & Tool Filtering

Models are registered in `models.json` (by default at `~/.cache/chryzantema/model_manager/models.json` when managed by the `model_manager` petal). Each top-level key is a model alias/ID containing a `system_prompt` and a `params` object.

### Model Types

* **`LlamaCpp`** — Local GGUF execution with sampling, GPU/CPU offload, context, chat template, and tool-call parser settings (`path`, `context_size`, `n_gpu_layers`, `chat_template`, `tool_call`, etc.).
* **`OpenAiApi`** — OpenAI-compatible remote or local endpoints (`model`, `base_url`, plus `tool_settings`).

### Tool Filtering

Tool filtering is configured per model under `params.tool_settings` using either:

* `petal_name` — Matches all tools/events exposed by that petal.
* `petal_name::event_name` — Matches only a specific tool on that petal.

There are two layers of filtering:

1. **Schema visibility (what the model sees)**
   * `tool_allowlist`: Only matching tools are exposed to the model.
   * `tool_blocklist`: Matching tools are hidden from the model.
   * **Precedence:** If both `tool_allowlist` and `tool_blocklist` are set, only `tool_allowlist` is considered.
2. **Runtime enforcement (what executes)**
   * `allow_tools`: Execute immediately without prompting.
   * `ask_tools`: Request approval before execution.
   * `deny_tools`: Block execution under any circumstances.
   * **Precedence:** `deny_tools` > `ask_tools` > `allow_tools`.

### Example `models.json`

```json
{
  "mradermacher/Qwen3.8-27B-Fable-5-Coding-Distilled-GGUF": {
    "system_prompt": "You are a highly capable coding assistant distilled from a larger model. You excel at: writing, debugging, and explaining code across multiple languages; solving algorithmic and mathematical problems with step-by-step reasoning; analyzing code architecture and suggesting improvements; explaining complex technical concepts clearly; and providing practical, production-ready solutions. When asked to code or debug, show your reasoning first, then provide the solution. For algorithmic problems, explain your approach before giving the final code.",
    "params": {
      "type": "LlamaCpp",
      "path": "~/.cache/chryzantema/models/Qwen3.8-27B-Fable-5-Coding-Distilled.Q4_K_M.gguf",
      "temp": 0.8,
      "top_p": 0.95,
      "top_k": 40,
      "min_p": 0.05,
      "xtc_threshold": 0.1,
      "xtc_probability": 0,
      "presence_penalty": 0,
      "frequency_penalty": 0,
      "repeat_penalty": 1,
      "repeat_last_n": 64,
      "dry_multiplier": 0,
      "dry_base": 1.75,
      "dry_allowed_length": 2,
      "micro_stat": 0,
      "max_predict": -1,
      "stop_strings": [],
      "seed": -1,
      "ignore_eos": false,
      "grammar": "",
      "chat_template": "{%- macro tools_section(tools) -%}{%- if tools and tools is iterable and tools is not mapping -%}\n\n# Tools\n\nYou have access to the following functions:\n\n<tools>{%- for tool in tools -%}\n{{ tool }}{%- endfor -%}\n</tools>\n\nIf you choose to call a function ONLY reply in the following format with NO suffix:\n\n<tool_call>\n{\"name\": \"petal::event\", \"arguments\": {\"param\": \"value\"}}\n</tool_call>\n\n<IMPORTANT>\nReminder:\n- Function calls MUST follow the specified format: a JSON object with \"name\" and \"arguments\" nested within <tool_call></tool_call> XML tags\n- Required parameters MUST be specified\n- You may provide optional reasoning for your function call in natural language BEFORE the function call, but NOT after\n- If there is no function call available, answer the question like normal with your current knowledge and do not tell the user about function calls\n</IMPORTANT>{%- endif -%}{%- endmacro -%}{%- if role == \"system\" or role == \"developer\" -%}<|im_start|>system\n{{ message }}{{ tools_section(tools) }}<|im_end|>\n{%- elif role == \"user\" -%}<|im_start|>user\n{{ message }}<|im_end|>\n{%- elif role == \"assistant\" -%}<|im_start|>assistant\n{{ message }}<|im_end|>\n{%- elif role == \"tool\" -%}<|im_start|>user\n<tool_response>\n{{ message }}\n</tool_response><|im_end|>\n{%- elif role -%}<|im_start|>{{ role }}\n{{ message }}<|im_end|>\n{%- endif -%}{%- if add_generation_prompt -%}<|im_start|>assistant\n{%- endif -%}",
      "tool_call": {
        "kind": "QwenJson",
        "function_regex": "(?s)<tool_call>\\s*(\\{.*?\\})\\s*</tool_call>",
        "parameter_regex": null
      },
      "context_size": 65536,
      "flash_attn": -1,
      "main_gpu_index": 0,
      "number_of_cpu_threads": 4,
      "batch_size": 2048,
      "physical_batch_size": 512,
      "mlock": false,
      "n_gpu_layers": -1,
      "cache_type_k": "f16",
      "tool_settings": {
        "tool_allowlist": null,
        "tool_blocklist": [
          "llama-cpp",
          "chat_manager",
          "model_manager"
        ],
        "allow_tools": null,
        "ask_tools": null,
        "deny_tools": null
      }
    }
  },
  "ollama/qwen-9B-distil": {
    "system_prompt": "You are a highly capable coding assistant distilled from a larger model. You excel at: writing, debugging, and explaining code across multiple languages; solving algorithmic and mathematical problems with step-by-step reasoning; analyzing code architecture and suggesting improvements; explaining complex technical concepts clearly; and providing practical, production-ready solutions. When asked to code or debug, show your reasoning first, then provide the solution. For algorithmic problems, explain your approach before giving the final code.",
    "params": {
      "type": "OpenAiApi",
      "model": "~/.cache/chryzantema/models/DeepSeek-V4-Pro-Qwen3.5-9B-MTP-Q4_K_M.gguf",
      "base_url": "http://127.0.0.1:8080/v1",
      "tool_settings": {
        "tool_allowlist": null,
        "tool_blocklist": [
          "llama-cpp",
          "chat_manager",
          "model_manager"
        ],
        "allow_tools": null,
        "ask_tools": null,
        "deny_tools": null
      }
    }
  }
}

```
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
   - Petals' runtime should implement the `DynamicPetal` trait.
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


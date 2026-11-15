**05.02.26 23:25**: Project Initialization
**[0.1.0] 2026-02-16**

#### Added

* **Initial Release:** Core server with Unix Domain Socket support.
* **Ollama Petal:** Integration with local LLMs (Gemma, Llama, etc.).
* **Dynamic CLI:** Subcommand auto-generation for all registered petals.
* **Framed UI:** Beautiful TUI-style response boxes using Ratatui.
* **Protocol:** Robust length-prefix binary framing for socket communication.

**[0.2.0] 2026-08-30**
#### Added

* **Local GGUF Inferencing:** Built-in llama-cpp integration (via `llama-cpp-2`) for running local models directly.
* **TUI (chz):** A sleek new terminal interface for chat and stateless model interaction *(Note: `chz` also includes CLI capabilities)*.
* **Low-Level CLI (chryzantema):** Debug or experiment by sending raw JSON/String events directly to any Petal *(Note: Main use case is starting the server)*.
* **Modular SDK:** Split the monolithic SDK into focused, single-purpose packages and decoupled event traits.
* **Wasm Petal Support (Extism):** Mainly used for small tools since the core auto-discovers them at startup.
* **Reworked PDK for Rust Petals:** The new API is much easier to maintain and read *(no more deeply nested `match` blocks)*.
* **Custom Type:** Added Custom type for better extensibility.

#### Removed

* **Dynamic CLI:** Might bring it back eventually, but right now it gets little usage.

**[0.2.1] 2026-10-14**

#### Added

* **Petal Manager Events:** Added `add`, `terminate`, `list`, `reload` events for plugin manager
* **Success Type:** Added Success type for less typing (before should write Message("Success")).

**[0.3.0] 2026-11-11**

#### Added

* **Configuration Management & Two-Phase Initialization:** Introduced the `chryzantema-config` schema and robust environment directory resolvers (`get_config_dir`, `get_data_dir`, `get_runtime_dir`, `get_cache_dir`). Implemented a two-phase plugin loading mechanism (`config` and `apply_config` methods) that fetches default petal schemas and resolves user settings from `chryzantema.toml`.
* **Template-Driven Tool Calling & `ContextManager` (`llama-cpp`):** Replaced legacy tool handling with `minijinja`-powered chat templating and flexible regex parsing. Added built-in regex presets for Qwen, Mistral, Llama, DeepSeek, and Gemma, support for multiple tool calls per turn, and incremental multi-turn template optimization.
* **Tool Allowlist & Blocklist Filtering:** Added granular tool filtering supporting both explicit identifiers (`petal_name::event_name`) and whole-petal wildcards (`petal_name`).
* **New Petals & Host Functions:**
    * **`search` Petal:** Enables web search capabilities by querying a local SearXNG instance.
    * **`scrape` Petal:** Fetches web pages via the new `http_request` host function and parses HTML into clean Markdown using `html2text`.
    * **`test-config` Petal:** Sample configuration plugin demonstrating schema declaration via the `configuration!` macro.
    * **`kernel-info` Petal:** Test plugin designed to intentionally panic for verifying core panic recovery handling.
* **Centralized Protocol Metadata:** Relocated and consolidated chat and model metadata structures into `chryzantema-proto` under dedicated feature flags (`chat-metadata`, `chat-message`, `model-metadata`, `petal-metadata`, `petal-config`).
* **Expanded Property Descriptions:** Added `one_of`, `title`, and `const_value` fields to `PropertyDescription` for robust LLM tool schema definitions.
* **Petal Manager Events & Inspection:** Added `metadata`, `list_tools_full`, and `get_tool` events to `PetalManager` for comprehensive runtime inspection.
* **Stability & Performance Fixes:** Resolved `Insufficient Space` batch allocation crashes in `llama-cpp` by initializing `LlamaBatch` with `params.batch_size`

**[0.3.1] 2026-11-11**

#### Fixes
* **Model Metadata:** Updated model metadata with tool call format, tool allowlist, tool block list
* **Public Server Config initialization:** Fixed Public Server Config initialization (previously wasn't initialized at all)

**[0.4.0] 2026-11-15**

#### Added

* **Multi-Context Sessions (`llama-cpp`):** Introduced support for running multiple isolated context sessions under a single model session using an `ouroboros` self-referencing `HashMap`. Each context session independently manages its own `ContextManager`, `LlamaContext` instance, `chat_mode` flag, and token counter (`n_past`).
* **Context Management Events:** Added new plugin events to handle multi-context workflows:
* `create_context_session`: Spawns a new isolated context session with a custom configuration.
* `create_context_session_and_switch`: Spawns a new context session and immediately sets it as active.
* `switch_context_session`: Switches the active context within the current model session.
* `list_context_sessions`: Lists all active context sessions paired with their latest user prompt.
* `get_history`: Retrieves the full chat history of the active context session.


* **Metadata-Driven Chat Loading:** Added `tool_allowlist` and `tool_blocklist` fields to `ChatMetadata` in `chryzantema-proto`. The `load_chat` event now automatically parses metadata, extracts system prompts and tool constraints, and initializes or assigns a context session.
* **Protocol Definitions:** Added the `LlamaContext` protocol struct in `chryzantema-proto` containing `system_prompt`, `tool_allowlist`, and `tool_blocklist` properties.

#### Changed & Refactored

* **Targeted Operations:** Updated `ask`, `load_chat_history`, and chat mode toggles (`enable_chat_mode` / `disable_chat_mode`) to target the currently active context session.
* **Mutex Scoping & Concurrency:** Refactored petal event handlers to shorten lock lifespans, eliminating mutex poisoning risks and preventing holding locks across `.await` suspension points.
* **Safety Hardening:** Removed potentially unsafe `Sync` trait implementations for `LlamaSampler` and `LlamaContext`.

**05.02.26 23:25**: Project Initialization
## **[0.1.0] 2026-02-16**

#### Added

* **Initial Release:** Core server with Unix Domain Socket support.
* **Ollama Petal:** Integration with local LLMs (Gemma, Llama, etc.).
* **Dynamic CLI:** Subcommand auto-generation for all registered petals.
* **Framed UI:** Beautiful TUI-style response boxes using Ratatui.
* **Protocol:** Robust length-prefix binary framing for socket communication.

## **[0.2.0] 2026-08-30**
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

## **[0.2.1] 2026-10-14**

#### Added

* **Petal Manager Events:** Added `add`, `terminate`, `list`, `reload` events for plugin manager
* **Success Type:** Added Success type for less typing (before should write Message("Success")).

## **[0.3.0] 2026-11-11**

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

## **[0.3.1] 2026-11-11**

#### Fixes
* **Model Metadata:** Updated model metadata with tool call format, tool allowlist, tool block list
* **Public Server Config initialization:** Fixed Public Server Config initialization (previously wasn't initialized at all)

## **[0.4.0] 2026-11-15**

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

## **[0.5.0] 2026-12-20**

#### Added

- **OpenAI-Compatible Inference Petal (`openai-api`):** New native Rust petal targeting any OpenAI-compatible endpoint (OpenAI, Ollama, standalone `llama.cpp` servers, etc.). Full event parity with `llama-cpp` (model sessions, context sessions, chat history, tool-calling loop), multi-step tool execution, and API key resolution from `OPENAI_API_KEY` or the OS keyring (via `keyring`).
- **MCP Support (`chryzantema-mcp-petal`):** Connect to Model Context Protocol servers over stdio or streamable HTTP (via `rmcp`). Remote tools are auto-discovered at startup and exposed as regular petal events. Configured in `~/.config/chryzantema/mcp.json` using the standard `mcpServers` format, with `${VAR}` / `${VAR:-default}` environment expansion and per-server `disabled` flags.
- **Harness Development Kit (`chryzantema-hdk`):** New client SDK for building custom harnesses. Async `Client` with connect/reconnect/disconnect, monotonic event IDs, a `ResponseRouter` (TTL'd `moka` cache + oneshot waiters), `RunningStreamManager`, approval responses, stream collection, request timeouts, and core-version/petal availability checks. Ergonomic extension traits: `InferenceExt`, `ChatManagerExt`, `ModelManagerExt`.
- **Streaming & Approval Special Events (`chryzantema-sem`):** New special-event layer multiplexed over the original event ID: buffered token/batch streaming (`stream_init`, `StreamManager`, auto-flush) and interactive tool approval (`request_approval`). Available to Rust petals via a task-local `SpecialEventManager` and to Wasm petals via host functions.
- **Runtime Tool Enforcement (`ToolSettings`):** Two-layer tool control -- schema visibility (`tool_allowlist` / `tool_blocklist`) plus runtime policy (`allow_tools`, `ask_tools`, `deny_tools`) with `deny > ask > allow` precedence. Supports `petal` and `petal::event` patterns; unmatched patterns now emit warnings instead of silently no-oping.
- **Unified Error Crate (`chryzantema-error`):** Feature-gated, `thiserror`-based error taxonomy (`ChryzantemaError`, `PetalError`, `InferenceError`, `ClientError`, `CommunicationError`, `EventError`) replacing `anyhow` across internal crates.
- **Shared Host Functions Crate (`chryzantema-functions`):** Reusable async host capabilities -- root-scoped filesystem ops with path-traversal and symlink-escape protection (`resolve_path_within_root`), per-petal cache storage, HTTP GET/send, atomic streaming downloads (incl. HuggingFace), and `execute_bash`.
- **New Wasm Host Functions:** `read_file` / `write_file` / `delete_file` (scoped to an explicit allowed root), `delete_cache_file`, `download_file`, `http_get`, `http_send`, `execute_bash`, `request_approval`, `stream_init` / `stream_send` / `stream_flush`.
- **Feature-Gated Backends:** `openai-inference` and `llama-cpp-inference` cargo features. The OpenAI-only build (~35 MiB) requires no CUDA and is now the default prebuilt release.
- **Distribution & Packaging:** Reworked Nix flake (`chryzantema-openai` / `-cpu` / `-cuda` packages, NixOS module `programs.chryzantema`, overlay), `install.sh` one-liner installer with SHA-256 verification, and a GitHub Actions release workflow publishing prebuilt Linux x86_64 binaries on `v*` tags.
- **CLI Upgrades:** `send` gains `--type auto|trigger|success|error`, `--stream` (live chunk-by-chunk output), and `--auto-approve`; interactive `[y/N]` approval prompts; global `--config` and `--client-name` flags.
- **Client Configuration:** New `ClientConfig` (channel sizes, event cache size/TTL, concurrent stream limit `default_inference`, configurable `chat_manager_petal` / `model_manager_petal` names) alongside an expanded `ServerConfig` (channel capacities, Wasm concurrency limit, stream buffer sizes, MCP config path, version).
- **Protocol Additions:** `Prompt` struct (`role`, `message`, `stream`) and `ModelContext` in `chryzantema-proto`; new `prompt` and `tool-filtering` feature flags.
- **Docs & Legal:** MIT `LICENSE`; README overhaul with architecture diagram, standard/approval/stream event-flow walkthroughs, `models.json` reference, MCP guide, and roadmap.

#### Changed

- **Protocol *(breaking)*:** `Event` now carries `id: u64` and `is_special: bool`. `Types` simplified to `Trigger | Success | Error(String) | Value(serde_json::Value)` -- `Message`, `ErrorMessage`, `ChatMessage`, and `Custom` are gone; everything structured now flows through `Value`.
- **Inference Event Renames *(breaking)*:** `load` -> `model_load`, `unload` -> `model_unload`, `get_sessions` -> `model_list`, `load_session` -> `model_switch`, `load_chat` -> `chat_load`, `get_history` -> `chat_history_get`, `enable/disable_chat_mode` -> `chat_mode_set`, `create_context_session[_and_switch]` -> `context_create[_and_switch]`, `switch_context_session` -> `context_switch`. New: `model_active_get`, `context_active_get`, `context_delete`, `chat_history_clear`. Events now return structured payloads / `Success` in place of prose messages.
- **Model Metadata *(breaking)*:** `LlamaContext` -> `ModelContext` (embeds `ToolSettings`); `ChatMetadata` embeds `model_context` instead of raw allow/block lists; `OpenRouter` params replaced by `OpenAiApi` (`model`, `base_url`, `temperature`, `max_tokens`, `timeout_secs`). `PropertyDescription.type_` accepts single or array JSON-schema types.
- **Core Concurrency Rework:** Per-connection reader/writer tasks with a `JoinSet` of per-event handlers over bounded mpsc channels, non-blocking dispatch, concurrent in-flight events, a pending-approval registry, and graceful shutdown/abort handling.
- **Petal Manager:** Each event now executes in its own spawned task scoped with the task-local `SpecialEventManager`; petal channels carry `(Event, oneshot, SpecialEventManager)`. Bootstrap takes a config path, propagates errors instead of unwrapping, and registers MCP servers.
- **`llama-cpp` Session Architecture:** `Mutex<HashMap>` replaced with `DashMap` + `ArcSwap` for lock-free active-session/context snapshots. Self-referencing state isolated in `LlamaSessionInner` behind a mutex; generation targets a *snapshotted* context name so concurrent switches cannot retarget an in-flight request. Migrated to the `llama-cpp-2` 0.1.161 vocab tokenization API.
- **Wasm Runtime:** `CompiledPlugin` compiled once and instantiated per invocation gated by a concurrency `Semaphore`; WASI enabled; per-call `HostContext` binding of runtime handle + event manager with automatic stream flush on exit.
- **Rust PDK:** `Petal::new_with_factory` accepts metadata *and* config factories; event callbacks return typed `EventError`. `PetalContext` requires `Send + Sync + 'static`; all `DynamicPetal` methods are fallible.
- **Workspace Hygiene:** All dependency versions centralized in `[workspace.dependencies]`, major upgrades (extism 1.41 / wasmtime 49, reqwest 0.13, tokio 1.54, rmcp 3.12, rustyline 19); release profile split `release` (thin LTO) vs `release-release` (fat LTO).
- **`llama-cpp` ContextManager:** Tool dispatch now goes through the HDK `Client` (approvals, streams, deny/ask enforcement) instead of a raw socket; tool schemas are injected into the chat template as JSON.

#### Removed

- **`chz` TUI:** Extracted into its own repository ([jsonmen/chz](https://github.com/jsonmen/chz)), now built on the HDK.
- **Bundled Wasm Petals:** `chat-manager`, `model-manager`, `search`, `scrape`, `wasm-random-quote`, `test-config`, and `kernel-info` moved to [jsonmen/common-petals](https://github.com/jsonmen/common-petals).
- **`PetalCli` Trait & CLI Manager:** Final remnants of the dynamic CLI plumbing.
- **`anyhow`:** Dropped from internal crates in favor of the typed error hierarchy.

#### Fixed

- **Sampling:** Penalties sampler now receives the model's vocab size (`n_vocab`), as required by newer `llama.cpp`.
- **UTF-8 Output:** Incremental decoder is now flushed at EOG, so trailing multi-byte characters are no longer dropped from responses.
- **Config Robustness:** Directory/config resolution propagates typed errors instead of `unwrap()` panics.

## **[0.5.1] 2026-12-23**

#### Added

* **Configurable Tool Delimiter:** Added `petal_event_delimiter` to `ServerConfig` and `PublicServerConfig` (wired through `ChryzantemaConfig` and context managers) so tool naming, lookup, filtering, and evaluation can use a custom separator instead of hardcoded `::`.

#### Changed

* **Default Tool Name Delimiter *(breaking)*:** Changed the default `petal_event_delimiter` from `::` to `--` (e.g., `petal--tool`) to avoid provider rejections on `::`, affecting tool definitions, `get_tool` parsing, and allow/block/ask/deny pattern matching.
* **Protocol & Filtering Signatures *(breaking)*:** Updated `PetalMetadata::get_all_tool_definitions` and `tool_filtering` functions/methods (`matches_tool_pattern`, `is_tool_in_list`, `ToolSettings` methods) to take `petal_event_delimiter`.

* **Workspace Metadata:** Enabled `description.workspace = true` in `petals/openai-api/Cargo.toml`.

#### Fixed
* **Empty Schema Types:** Added `SchemaType::is_empty()` and skipped serializing empty `PropertyDescription.type` values.

## **[0.5.2] 2026-12-24**

#### Added

- **Reasoning Effort Support:** Added `reasoning_effort` to `Prompt` and `supported_reasoning_efforts` to `OpenAiModelParameters` (with serde default)
- **OpenAI Reasoning Payload:** Updated `openai-api` to forward `reasoning_effort` and use `max_completion_tokens` (omitting `temperature`) when reasoning effort is active

#### Changed

- **Protocol & HDK Signatures *(breaking)*:** Updated `Prompt`, `OpenAiModelParameters`, and `InferenceExt` (`ask_text`, `ask_user`) to carry `reasoning_effort`

## **[0.5.3] 2026-12-25**

#### Added

- **OpenAI Responses API Support:** Added `ApiType` (`ChatCompletion`, `Response`) to `OpenAiModelParameters` (defaulting to `ChatCompletion` via serde) and implemented `/responses` execution, tool conversion, reasoning/output token mapping, and multi-turn `function_call` / `function_call_output` handling in `openai-api`

#### Changed

- **Session Construction (`openai-api`):** Updated `OpenAiContextSession::new` to accept `ApiType` from the active model configuration

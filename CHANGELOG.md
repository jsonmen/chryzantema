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

### Added

* **Petal Manager Events:** Added `add`, `terminate`, `list`, `reload` events for plugin manager
* **Success Type:** Added Success type for less typing (before should write Message("Success")).

 

## 🌸 Chryzantema (chz)

**Chryzantema** is a modular, event-driven CLI ecosystem built in Rust. It uses a core-petal architecture where a central server coordinates background workers (Petals) to handle everything from LLMs to system tasks.

![Showcase image](assets/showcase.png)

### 🚀 Quick Start

1. **Start the core:**
```bash
chz serve
```


2. **Interact with petals:**
```bash
chz ollama "Write 3 words about rust programming language"
```



### 🛠 Architecture

* **Core:** A Unix Domain Socket server managing concurrent requests.
* **Petals:** Independent modules (like Ollama) that handle specific logic.
* **SDK:** A trait-based toolkit to build your own petals in minutes.

<p align="center">
  <img src="assets/smills_logo.png" alt="Smills" width="220" />
</p>

<p align="center">
  A mind of your own, living on your own silicon.
</p>

<p align="center">
  <a href="https://x.com/MeromorphicAI"><img src="https://img.shields.io/badge/X-@MeromorphicAI-18181b?style=flat-square&logo=x&labelColor=27272a" alt="Meromorphic X" /></a>
  <a href="https://x.com/smillsai"><img src="https://img.shields.io/badge/X-@smillsai-18181b?style=flat-square&logo=x&labelColor=27272a" alt="Smills X" /></a>
  <a href="https://x.com/Limen_4ik"><img src="https://img.shields.io/badge/CEO-@Limen__4ik-18181b?style=flat-square&logo=x&labelColor=27272a" alt="Limen4ik CEO" /></a>
  <a href="https://huggingface.co/meromorphic"><img src="https://img.shields.io/badge/Hugging%20Face-meromorphic-f59e0b?style=flat-square&labelColor=27272a" alt="Hugging Face" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-22c55e?style=flat-square&labelColor=27272a" alt="License" /></a>
</p>

<p align="center">
  <img src="assets/smills_hero.png" alt="Smills" width="100%" />
</p>

---

## Let's Go!

You can download Smills for your device (clicking a link starts the direct download immediately):

| Platform | Format | Direct Download |
| :--- | :--- | :--- |
| Windows (x64) | Custom Setup (`.exe`) | [Download Smills-Windows.exe](https://github.com/meromorphico/smills/releases/latest/download/Smills-Windows.exe) |
| macOS (Apple Silicon) | M1–M5 (`.dmg`) | [Download Smills-macOS-arm64.dmg](https://github.com/meromorphico/smills/releases/latest/download/Smills-macOS-arm64.dmg) |
| macOS (Intel) | x64 (`.dmg`) | [Download Smills-macOS-x64.dmg](https://github.com/meromorphico/smills/releases/latest/download/Smills-macOS-x64.dmg) |
| Linux (Universal) | x86_64 (`.AppImage`) | [Download Smills-Linux.AppImage](https://github.com/meromorphico/smills/releases/latest/download/Smills-Linux.AppImage) |
| Linux (Ubuntu / Debian) | x86_64 (`.deb`) | [Download Smills-Linux.deb](https://github.com/meromorphico/smills/releases/latest/download/Smills-Linux.deb) |

> [!WARNING]
> **Windows SmartScreen & macOS Gatekeeper Notice:**  
> Because we're two independent 12–13 year old developers and don't have expensive $400/year corporate code-signing certificates yet, Windows SmartScreen (or macOS Gatekeeper) may show an "Unknown publisher" warning when you run the installer.  
> **Don't worry — there are no viruses!** Smills is 100% open-source, all release binaries are built transparently via GitHub Actions, and you can inspect the entire codebase or build it from source yourself.  
> - **On Windows:** Click **More info** → **Run anyway**.  
> - **On macOS:** Right-click the app → **Open** (or run `xattr -cr /Applications/Smills.app` in Terminal).

<details>
<summary>Build from source</summary>

Requires [Node.js](https://nodejs.org/) (20+) and [Rust](https://rustup.rs/).

```bash
git clone https://github.com/meromorphico/smills.git
cd smills
npm install
npm run tauri build
```

</details>

---

## What's Inside

### Chat
Chat with local models (GGUF via llama.cpp and MLX on Mac) or connect cloud providers (OpenRouter, Groq, Gemini) using your own API key.

- Built-in web capabilities: models can search the web, run multi-search across several queries at once, or open and read specific web pages directly.
- Right-side model settings panel: system prompt, generation sliders (Temperature, Top P, Top K, Min P, Penalties), and tool toggles (calculator, web search, multi-search, web fetch).
- Context window breakdown: see exactly how many tokens are used by the system prompt, tools, thinking, and the model's answer.
- Thinking level controls right inside the input bar.
- Local offline voice dictation via Whisper.

### Smills Code
<p align="center">
  <img src="assets/smills_code.png" alt="Smills Code" width="100%" />
</p>

Built-in development environment for working with code and projects. The right panel gives you a project file tree, diff viewer, background tasks, and an embedded browser for live previewing websites and localhost.

#### Subagent (`/subagent`)
<p align="center">
  <img src="assets/smills_subagent.png" alt="Subagents" width="100%" />
</p>

The main agent can spawn dedicated helpers in neighboring tabs to keep your main chat clean. Explorers (`Read-only`) quickly inspect the project structure, while coders (`Full`) write code, run build checks, and return a clean report.

#### Flock (`/flock`)
<p align="center">
  <img src="assets/smills_flock.png" alt="Flock" width="100%" />
</p>

Swarm mode for complex tasks. A coordinator spins up multiple specialized agents (such as `@backend`, `@frontend`, `@verifier`), assigns them ownership over different parts of the project, and tracks their work on a shared live board.

### API Server
Local server (`localhost:1234` and LAN) supporting both OpenAI and Anthropic Messages (`/v1/messages`) formats. Connect Claude Code, Codex CLI, OpenCode, Cursor, or your own scripts to your local models in one click.

### Model Hub
Search and download GGUF models directly from Hugging Face. Smills automatically checks whether a selected quantization fits in your video memory (VRAM), or lets you import existing `.gguf` files from your disk.

### Settings
- One-click installation and updates for `llama.cpp` (CUDA 13.5, CUDA 12, Vulkan, CPU, MLX) and Whisper models, with Multi-GPU support.
- Visual customization: dark and light themes, transparent frame, and 10 background shaders and modes.
- Built-in web search across 6 providers (DuckDuckGo, SearXNG, Tavily, Exa, Serper, Jina) and a live logs console.

---

### System Requirements

| Component | Minimum         |
| --------- | --------------- |
| Computer  | Must turn on    |
| Internet  | Must exist      |
| Cat       | Must be purring |

Cat is optional, but highly recommended.

---

## About Meromorphic & Smills

We're just two 12–13 year old guys releasing our very first serious product — Smills v0.1.0 beta!

Feel free to download it, use it in your daily workflow, share it with others, catch bugs, and suggest new ideas and improvements. We're actively developing Smills and building it together with you — so definitely send us your ideas and bug reports :)

And of course, just like everyone else, we want to eat, buy domains, and pay for AI dev tools to build faster — so we're leaving our donation links below :)))

<p align="left">
  <a href="https://app.lava.top/meromorphic?tabId=donate">
    <img src="https://img.shields.io/badge/%F0%9F%92%B3_Card_/_Apple_Pay_/_PayPal_%E2%9C%A6-FFFFFF?style=for-the-badge&labelColor=FFFFFF&color=FFFFFF" alt="Card / Apple Pay / PayPal" />
  </a>
</p>

**TON** *(click copy on the right)*:
```text
UQArgd4zYOA0I5QSK7ylSlvgyaE5Md8pm-0-RyvSnTTk8Me0
```

**USDT (TRC-20)** *(click copy on the right)*:
```text
TVCgvfbrUQC1nKD6cHcSP7JGirEEx5f4Te
```

---

## License
Copyright (c) 2026 Meromorphic AI.
This project is released under the GNU AGPL-3.0 license — see [LICENSE](LICENSE) for details.

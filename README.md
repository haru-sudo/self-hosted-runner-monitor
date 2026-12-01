<div align="center">

# self-hosted-runner-monitor

**A desktop app that keeps an eye on your GitHub Actions self-hosted runners**
Current job, step progress, recent results and notifications

[![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8D8?logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Windows](https://img.shields.io/badge/Windows-0078D4?logo=windows&logoColor=white)](#install)
[![macOS](https://img.shields.io/badge/macOS-000000?logo=apple&logoColor=white)](#install)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

English | [日本語](README.ja.md)

</div>

---

## Overview

When your own machine is a GitHub Actions self-hosted runner, there is no easy way to see **which job it is running or how far it has got**.
This app reads the logs the runner writes and checks its processes, then shows the runner's state in a window and in the system tray / menu bar.

It works on **Windows and macOS** (and Linux). It needs no token and no changes to your runner setup.

![Screenshot](docs/images/screenshot-en.png)

## Features

| Feature | Details |
|---|---|
| **Runner state** | Busy / Idle / Offline for each runner. Several runners on one machine are all shown |
| **Current job** | Job name, repository, workflow, branch, elapsed time and the step that is running |
| **Recent jobs** | Result (succeeded / failed / canceled) and duration. Click to open the run on GitHub |
| **Tray icon** | Its color shows the overall state (blue = running, green = idle, red = last job failed, grey ring = offline) |
| **Notifications** | When a job finishes or a runner goes offline (optionally when a job starts) |
| **Auto-discovery** | Finds runners from running processes and common install folders |
| **GitHub API (optional)** | With a token, shows every step of the job with live status |

It also supports start at login, English and Japanese, and light and dark themes.

## Requirements

- Windows 10 / 11 (WebView2, preinstalled on Windows 10 / 11)
- macOS (Apple Silicon or Intel)
- Linux (WebKitGTK 4.1; `.AppImage` / `.deb`)
- A self-hosted runner registered with [actions/runner](https://github.com/actions/runner)

## Install

Download the file for your OS from [Releases](https://github.com/haru-sudo/self-hosted-runner-monitor/releases).

| OS | File |
|---|---|
| Windows | `Runner.Monitor_1.0.0_x64-setup.exe` (or `.msi`) |
| macOS (Apple Silicon) | `Runner.Monitor_1.0.0_aarch64.dmg` |
| macOS (Intel) | `Runner.Monitor_1.0.0_x64.dmg` |
| Linux | `.AppImage` / `.deb` |

> [!NOTE]
> The builds are not code-signed yet, so you may see a warning the first time you open the app.
> - **Windows**: if SmartScreen appears, choose *More info → Run anyway*.
> - **macOS**: if macOS says the app is damaged or cannot be opened, run this once:
>   `xattr -dr com.apple.quarantine "/Applications/Runner Monitor.app"`

## Getting started

1. Start the app. It looks for runners
   - from running `Runner.Listener` processes, and
   - in common folders: `C:\actions-runner*`, `C:\runners\*`, `~/actions-runner*`, `~/runners/*`, `/opt/actions-runner*`, …
2. If your runner is not found, open **Settings** and add its folder (the one that contains `.runner` and `_diag`).
3. Optionally set up notifications, start at login and a GitHub token in **Settings**.

Closing the window keeps the app in the tray. To exit, choose *Quit* from the tray menu.

### GitHub token (optional)

Without a token, the job name, repository and step progress are read from the logs. With a token, you also get the full list of steps, including the ones that have not started yet, and a link to the job page.

| Token type | Permission needed |
|---|---|
| Fine-grained token (recommended) | **Actions: Read-only** on the repositories your runner serves |
| Classic token | `repo` for private repositories; nothing extra for public ones |

Create one on the [token page](https://github.com/settings/personal-access-tokens/new) and paste it into **Settings → GitHub API**. You can also pass it in the `GITHUB_TOKEN` or `GH_TOKEN` environment variable instead.

### Runner installed as a Windows service

When the runner runs as a service under another account, a normal user may not be allowed to read where its process lives. The app still shows the state from the logs, but marks it with **?**.

- Run the app as administrator to get an exact state.
- Make sure your user can read the runner's `_diag` folder.

## How it works

[actions/runner](https://github.com/actions/runner) writes diagnostic logs to `_diag` in the runner folder. The app only reads what has been appended since the last check, so refreshing every 2 seconds costs very little.

| Source | What it tells |
|---|---|
| `.runner` | Runner name, the repository or organization it is registered to |
| `_diag/Runner_*.log` | `Running job: …` and `Job … completed with result: …` lines → current job and history |
| `_diag/Worker_*.log` | One file per job: repository, run id and workflow, plus `Processing step: …` lines → step progress |
| `Runner.Listener` / `Runner.Worker` processes | Online or offline, and whether a job is running |

```mermaid
graph LR
    R["Self-hosted runner<br/>actions/runner"]
    LOG["_diag logs<br/>.runner"]
    APP["self-hosted-runner-monitor<br/>Tauri"]
    U["Window, tray, notifications"]
    GH["GitHub API (optional)"]

    R -->|writes| LOG
    APP -->|reads| LOG
    APP -->|checks processes| R
    APP --> U
    APP -->|"only with a token"| GH
```

Nothing is sent anywhere unless you set a token. Even then, the app only calls `GET /repos/{repo}/actions/runs/{id}/jobs` for the running job (against your GitHub Enterprise Server if the runner is registered there).

## Settings file

Settings are stored as JSON here (also shown at the bottom of the Settings dialog):

| OS | Location |
|---|---|
| Windows | `%APPDATA%\io.github.haru-sudo.runner-monitor\settings.json` |
| macOS | `~/Library/Application Support/io.github.haru-sudo.runner-monitor/settings.json` |
| Linux | `~/.config/io.github.haru-sudo.runner-monitor/settings.json` |

The token is stored in this file in plain text (readable only by your user on macOS and Linux). If you prefer, leave it empty and use the `GITHUB_TOKEN` environment variable.

## Privacy

Runner Monitor does not send any information to other networked systems unless you ask it to.

- Without a token, it only reads files and the process list on your own computer. It makes no network requests.
- If you set a GitHub token, it calls only the GitHub REST API (`api.github.com`, or your GitHub Enterprise Server if the runner is registered there) to read the jobs of the workflow run your runner is executing.
- There is no telemetry, analytics or crash reporting.

## Uninstall

Turn off **Start at login** in Settings first, so that no login item is left behind. Then quit the app from the tray menu and remove it:

| OS | How to remove |
|---|---|
| Windows | Settings → Apps → Installed apps → **Runner Monitor** → Uninstall |
| macOS | Drag **Runner Monitor** from Applications to the Trash |
| Linux | Delete the `.AppImage` file, or remove the `.deb` / `.rpm` package with your package manager |

To also remove your settings (including a saved token), delete the folder that holds the [settings file](#settings-file).

## Build from source

You need [Rust](https://rustup.rs/) (stable), [Node.js](https://nodejs.org/) 18 or later, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```bash
git clone https://github.com/haru-sudo/self-hosted-runner-monitor.git
```

```bash
cd self-hosted-runner-monitor
```

```bash
npm install
```

```bash
npm run dev
```

`npm run build` creates the installers in `target/release/bundle/`.

## Project layout

```
.
├── crates/runner-monitor-core/   Reads the runner's state (no UI dependencies)
│   ├── src/discovery.rs          Finds runner folders and reads .runner
│   ├── src/runner_log.rs         Parses Runner_*.log (current job, history)
│   ├── src/worker_log.rs         Parses Worker_*.log (job details, steps)
│   ├── src/logline.rs            Parses log lines; reads only appended data
│   ├── src/process.rs            Finds Runner.Listener / Runner.Worker processes
│   ├── src/github.rs             GitHub API (optional)
│   ├── src/collector.rs          Combines the above into the data the UI shows
│   └── examples/snapshot.rs      Prints what the app sees as JSON (for debugging)
├── src-tauri/                    Desktop app
│   ├── src/main.rs               Window, tray, polling, commands for the UI
│   ├── src/tray.rs               Tray icon color and notification texts
│   ├── src/settings.rs           Reading and writing settings
│   └── tauri.conf.json           App config (name, version, window)
├── ui/                           UI (HTML, CSS, JS; no build step)
│   ├── app.js                    Rendering and the Settings dialog
│   └── i18n.js                   UI texts (English, Japanese)
├── docs/images/                  Images for the README
└── assets/icon.png               Source image for the app icon
```

## Contributing

Issues and pull requests are welcome, especially support for runner versions or setups that are not detected correctly (`crates/runner-monitor-core/src/runner_log.rs`, `worker_log.rs`).

- Read [Contributing](.github/CONTRIBUTING.md) before you start. Issues can be opened from templates (bug, feature, runner detection, question).
- Pull requests are merged only after the maintainer approves them (nothing is merged automatically).
- Do not report vulnerabilities in public issues; follow [Security](.github/SECURITY.md) to report them privately.

## License

Copyright (c) 2026 HAL-JP

This software is released under the [MIT License](LICENSE).

- You may use, modify and distribute it freely, personally or commercially.
- When you distribute it, keep the copyright notice and the license text.
- There is no warranty. See [LICENSE](LICENSE) for details.

"GitHub", "GitHub Actions", "Windows" and "macOS" are trademarks or registered trademarks of their respective owners. This software is not affiliated with, endorsed by or sponsored by those companies.

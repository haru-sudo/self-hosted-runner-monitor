# Contributing

Issues and pull requests are welcome. English or Japanese is fine.

## Before you start

- **Do not post secrets.** Keep tokens, private repository names and internal host names out of issues, pull requests, screenshots and logs. Replace them if needed.
- Do not report vulnerabilities in public issues; follow [SECURITY.md](SECURITY.md) to report them privately.
- For large changes, please discuss in an issue before you start.

## Issues

Pick a template (bug, feature, runner detection, question). Search for existing issues first.

## Pull request flow

1. Fork the repository and create a branch from `main` (e.g. `fix/worker-log-parse`, `feat/sound-notification`)
2. Make your change and try it locally
3. Open a pull request and fill in the template
4. The maintainer reviews it and merges **only what they approve**

Nobody can push to `main` directly. Every change goes through a pull request and needs approval from the maintainer ([CODEOWNERS](CODEOWNERS)) and passing CI (tests on Windows, macOS and Linux). Nothing is merged automatically.

## Running locally

You need [Rust](https://rustup.rs/) (stable), [Node.js](https://nodejs.org/) 18 or later, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```bash
npm install
```

```bash
npm run dev
```

To see what the app reads, print it as JSON:

```bash
cargo run -p runner-monitor-core --example snapshot -- <runner folder>
```

## Code guidelines

- **Keep it working without a token.** The GitHub API is an optional extra.
- **Keep it general.** Do not hard-code values that only fit one environment (paths, repository names, etc.). Anything that differs between setups should be configurable in Settings.
- Keep log parsing in `crates/runner-monitor-core/`, independent of the UI. When you support a new log format, add a test with a real log line (with secrets removed) and keep older formats working.
- Add UI texts to both `en` and `ja` in `ui/i18n.js` (tray and notification texts are in `src-tauri/src/tray.rs`).
- Never send secrets (the token) to the UI (see `SettingsView` in `src-tauri/src/settings.rs`).

## Checks

You can run the same checks as CI locally:

```bash
cargo fmt --all --check
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo test --workspace
```

If you change the UI, check it at wide and narrow widths, in both light and dark themes.

## Commit messages

Write in English. Put what you did on the first line in the imperative (e.g. `Play a sound when a job fails`), and the reason or details from the second line on.

## License

Your contributions are released under the same [MIT License](../LICENSE) as this repository.

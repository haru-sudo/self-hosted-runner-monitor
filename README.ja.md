<div align="center">

# self-hosted-runner-monitor

**GitHub Actions のセルフホストランナーを見守るデスクトップアプリ**
実行中のジョブ・ステップの進み具合・最近の結果・通知

[![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8D8?logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Windows](https://img.shields.io/badge/Windows-0078D4?logo=windows&logoColor=white)](#インストール)
[![macOS](https://img.shields.io/badge/macOS-000000?logo=apple&logoColor=white)](#インストール)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

[English](README.md) | 日本語

</div>

---

## 概要

自分のパソコンを GitHub Actions のセルフホストランナーにしていると、**いまどのジョブが動いているのか、どこまで進んだのか** が見えません。
このアプリは、ランナーが書き出すログと動いているプロセスを読み取って、ランナーの状態を画面とタスクトレイ（メニューバー）に表示します。

**Windows と macOS** で使えます（Linux でも動きます）。トークンなしで動き、ランナーの設定を変える必要もありません。

![画面](docs/images/screenshot-ja.png)

## 主な機能

| 機能 | 内容 |
|---|---|
| **ランナーの状態** | 実行中・待機中・オフラインをランナーごとに表示。1台に複数のランナーがあっても全部出ます |
| **実行中のジョブ** | ジョブ名・リポジトリ・ワークフロー・ブランチ・経過時間・いま動いているステップ |
| **最近のジョブ** | 結果（成功・失敗・キャンセル）と所要時間。クリックで GitHub の実行ページを開きます |
| **タスクトレイ** | アイコンの色で全体の状態がわかります（青 = 実行中、緑 = 待機中、赤 = 直近のジョブが失敗、灰色の輪 = オフライン） |
| **通知** | ジョブが終わったとき・ランナーがオフラインになったとき（ジョブが始まったときも選べます） |
| **自動で探す** | 動いているランナーのプロセスと、よく使われるフォルダーからランナーを見つけます |
| **GitHub API（任意）** | トークンを設定すると、全ステップの一覧と進み具合を API から取得します |

ほかに、ログイン時の自動起動、日本語と英語の切り替え、ライトとダークのテーマに対応しています。

## 動作環境

- Windows 10 / 11（WebView2。Windows 10 / 11 には最初から入っています）
- macOS（Apple シリコン・Intel）
- Linux（WebKitGTK 4.1。`.AppImage` / `.deb`）
- [actions/runner](https://github.com/actions/runner) で登録したセルフホストランナー

## インストール

[Releases](https://github.com/haru-sudo/self-hosted-runner-monitor/releases) から OS に合ったファイルをダウンロードしてください。

| OS | ファイル |
|---|---|
| Windows | `Runner.Monitor_1.0.0_x64-setup.exe`（または `.msi`） |
| macOS（Apple シリコン） | `Runner.Monitor_1.0.0_aarch64.dmg` |
| macOS（Intel） | `Runner.Monitor_1.0.0_x64.dmg` |
| Linux | `.AppImage` / `.deb` |

> [!NOTE]
> まだコード署名をしていないため、初回の起動で警告が出ることがあります。
> - **Windows**: SmartScreen の画面が出たら「詳細情報 → 実行」を選んでください。
> - **macOS**: 「壊れているため開けません」などと出たら、一度だけ次を実行してください。
>   `xattr -dr com.apple.quarantine "/Applications/Runner Monitor.app"`

## はじめかた

1. アプリを起動すると、次の場所からランナーを探します。
   - 動いている `Runner.Listener` のプロセス
   - よく使われるフォルダー: `C:\actions-runner*`、`C:\runners\*`、`~/actions-runner*`、`~/runners/*`、`/opt/actions-runner*` など
2. 見つからない場合は **設定** を開き、ランナーのフォルダー（`.runner` と `_diag` があるフォルダー）を追加します。
3. 必要に応じて、**設定** で通知・ログイン時の起動・GitHub のトークンを設定します。

ウィンドウを閉じてもタスクトレイに残ります。終了するときは、トレイのメニューから「終了」を選びます。

### GitHub のトークン（任意）

トークンがなくても、ジョブ名・リポジトリ・ステップの進み具合はログから読み取れます。トークンを設定すると、まだ始まっていないステップも含めた全ステップの一覧と、ジョブのページへのリンクが出ます。

| 種類 | 必要な権限 |
|---|---|
| fine-grained トークン（おすすめ） | ランナーが担当するリポジトリの **Actions: Read-only** |
| classic トークン | 非公開のリポジトリは `repo`。公開のリポジトリだけなら不要 |

[トークンを作る画面](https://github.com/settings/personal-access-tokens/new) で作り、**設定 → GitHub API** に貼ります。設定の代わりに、環境変数 `GITHUB_TOKEN` か `GH_TOKEN` でも渡せます。

### Windows のサービスとしてランナーを動かしている場合

ランナーを別のアカウントのサービスとして動かしていると、普通のユーザーではそのプロセスの場所を読めないことがあります。その場合もログから状態を表示しますが、状態に **?** の印が付きます。

- アプリを管理者として実行すると、正確に判定できます。
- ランナーの `_diag` フォルダーを、自分のユーザーが読めるようにしておいてください。

## 仕組み

[actions/runner](https://github.com/actions/runner) は、ランナーのフォルダーの `_diag` に診断ログを書き出しています。アプリはこれを追記された分だけ読むので、2秒ごとに更新しても負荷はわずかです。

| 読むもの | わかること |
|---|---|
| `.runner` | ランナーの名前、登録先のリポジトリ・組織 |
| `_diag/Runner_*.log` | `Running job: …` と `Job … completed with result: …` の行から、実行中のジョブと履歴 |
| `_diag/Worker_*.log` | ジョブごとに1ファイル。リポジトリ・実行 ID・ワークフロー名と、`Processing step: …` の行からステップの進み具合 |
| `Runner.Listener` / `Runner.Worker` のプロセス | オンラインかオフラインか、ジョブを実行中か |

```mermaid
graph LR
    R["セルフホストランナー<br/>actions/runner"]
    LOG["_diag のログ<br/>.runner"]
    APP["self-hosted-runner-monitor<br/>Tauri"]
    U["画面・タスクトレイ・通知"]
    GH["GitHub API（任意）"]

    R -->|書き出す| LOG
    APP -->|読む| LOG
    APP -->|プロセスを確認| R
    APP --> U
    APP -->|"トークンがあるときだけ"| GH
```

トークンを設定しない限り、どこにも通信しません。設定した場合も、実行中のジョブについて `GET /repos/{repo}/actions/runs/{id}/jobs` を呼ぶだけです（GitHub Enterprise Server に登録したランナーなら、そのサーバーに対して呼びます）。

## 設定ファイル

設定は次の場所に JSON で保存されます（設定画面のいちばん下にも表示されます）。

| OS | 場所 |
|---|---|
| Windows | `%APPDATA%\io.github.haru-sudo.runner-monitor\settings.json` |
| macOS | `~/Library/Application Support/io.github.haru-sudo.runner-monitor/settings.json` |
| Linux | `~/.config/io.github.haru-sudo.runner-monitor/settings.json` |

トークンはこのファイルに平文で保存されます（macOS・Linux では自分のユーザーだけが読めるようにしています）。気になる場合は空欄にして、環境変数 `GITHUB_TOKEN` を使ってください。

## プライバシー

Runner Monitor は、あなたが求めない限り、ほかのシステムに情報を送りません。

- トークンを設定しなければ、自分のパソコンのファイルとプロセスの一覧を読むだけで、ネットワークには一切つなぎません。
- GitHub のトークンを設定した場合は、ランナーが実行中のワークフローのジョブを読むために、GitHub の REST API（`api.github.com`。GitHub Enterprise Server に登録したランナーならそのサーバー）だけを呼びます。
- 利用状況の収集（テレメトリー・アクセス解析・クラッシュレポート）はしていません。

## アンインストール

先に **設定** で「ログイン時に起動する」をオフにしてください（ログイン時の起動の登録が残らないようにするためです）。そのあと、トレイのメニューから終了して削除します。

| OS | 削除のしかた |
|---|---|
| Windows | 設定 → アプリ → インストールされているアプリ → **Runner Monitor** → アンインストール |
| macOS | アプリケーションフォルダーの **Runner Monitor** をゴミ箱に入れる |
| Linux | `.AppImage` のファイルを削除する。`.deb` / `.rpm` で入れた場合は、パッケージマネージャーで削除する |

設定（保存したトークンを含む）も消す場合は、[設定ファイル](#設定ファイル)のあるフォルダーを削除してください。

## ソースからビルドする

[Rust](https://rustup.rs/)（stable）、[Node.js](https://nodejs.org/) 18 以上、OS ごとの [Tauri の前提条件](https://v2.tauri.app/start/prerequisites/) が必要です。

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

インストーラーは `npm run build` で `target/release/bundle/` に作られます。

## ディレクトリ構成

```
.
├── crates/runner-monitor-core/   ランナーの状態を読み取る部分（UI に依存しない）
│   ├── src/discovery.rs          ランナーのフォルダーを探す・.runner を読む
│   ├── src/runner_log.rs         Runner_*.log の解析（実行中のジョブ・履歴）
│   ├── src/worker_log.rs         Worker_*.log の解析（ジョブの情報・ステップ）
│   ├── src/logline.rs            ログの1行の解析と、追記分だけを読む仕組み
│   ├── src/process.rs            Runner.Listener / Runner.Worker のプロセスを探す
│   ├── src/github.rs             GitHub API（任意）
│   ├── src/collector.rs          上をまとめて、画面に渡すデータを作る
│   └── examples/snapshot.rs      読み取った内容を JSON で表示する（動作確認用）
├── src-tauri/                    デスクトップアプリ
│   ├── src/main.rs               ウィンドウ・タスクトレイ・定期更新・画面とのやりとり
│   ├── src/tray.rs               トレイのアイコンの色・通知の文言
│   ├── src/settings.rs           設定の読み書き
│   └── tauri.conf.json           アプリの設定（名前・バージョン・ウィンドウ）
├── ui/                           画面（HTML・CSS・JS。ビルド不要）
│   ├── app.js                    表示と設定画面
│   └── i18n.js                   画面の文言（日本語・英語）
├── docs/images/                  README の画像
└── assets/icon.png               アプリのアイコンの元画像
```

## 貢献

Issue・Pull Request を歓迎します。うまく検出できないランナーのバージョンや構成への対応は特に歓迎です（`crates/runner-monitor-core/src/runner_log.rs`、`worker_log.rs`）。

- 始める前に [貢献のしかた](.github/CONTRIBUTING.md)（英語）を読んでください。Issue・PR は日本語でも大丈夫です。Issue はテンプレート（不具合・要望・ランナーの検出の問題・質問）から作れます。
- Pull Request は、メンテナーが承認したものだけをマージします（自動ではマージされません）。
- 脆弱性は公開の Issue にせず、[セキュリティ](.github/SECURITY.md)（英語）の方法で非公開で知らせてください。

## ライセンス

Copyright (c) 2026 HAL-JP

このソフトは [MIT ライセンス](LICENSE) で公開しています。

- 個人でも会社でも、自由に使う・改造する・配布することができます。
- 配布するときは、著作権表示とライセンスの文章を残してください。
- 保証はありません。詳しくは [LICENSE](LICENSE) を読んでください。

「GitHub」「GitHub Actions」「Windows」「macOS」は、それぞれの権利者の商標または登録商標です。このソフトはそれらの会社とは関係がなく、公認・提携を受けたものではありません。

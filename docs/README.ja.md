# RabbitDown

[English](../README.md) | 日本語

<img src="../assets/icons/rabbitdown-128.png" alt="RabbitDown" width="96" align="right">

書いたその場で整形表示されつつ、ネイティブの速さで動くことを目指す Markdown エディタ。Rust + [GPUI](https://www.gpui.rs/) 製。対象は Linux / macOS / Windows。

![スクリーンショット](screenshot.ja.png)

## ダウンロード

[GitHub Releases](../../../releases) から、自分の環境に合うファイルを選ぶ。どれも追加のランタイムなしで動く。

| OS | ファイル | 備考 |
|---|---|---|
| Linux（x86_64 / aarch64） | `rabbitdown-<version>-<arch>.AppImage` | 実行権限を付けてそのまま起動できる。glibc 2.31 以上（Debian 11、Ubuntu 20.04、RHEL 9 以降など） |
| Linux（x86_64 / aarch64） | `rabbitdown-<version>-<arch>-linux.tar.gz` | `install.sh` でメニューに登録できる |
| macOS（Intel / Apple Silicon） | `rabbitdown-<version>-macos-universal.dmg` | macOS 11 以降。未署名のため、初回は右クリックから「開く」を選ぶ |
| Windows（x86_64） | `rabbitdown-<version>-windows-x86_64.zip` | 展開して `RabbitDown.exe` を起動する。VC++ ランタイムは不要 |

必要な環境: Vulkan（Linux）/ Metal（macOS）/ DirectX 11（Windows）に対応した GPU ドライバ。Linux 版は日本語フォント（Noto Sans JP）を内蔵しているため、フォントのインストールは不要。

## 機能

- **書いたその場で整形表示**: カーソルのある行だけ Markdown 記号を薄く表示し、他の行は記号を隠して整形する。コードブロックと表は、ブロック全体をまとめて切り替える
- 見出し・太字・斜体・取り消し線・インラインコード・リンク・リスト（•）・タスク（□/■）・引用・コードブロック・区切り線・表・画像（ローカルファイルで、行全体が画像の場合）
- 入力補助: Enter でリスト・引用・番号・タスクを継続し、空の項目で Enter するとリストを終える。Tab / Shift+Tab でリストの字下げ、リストマーカーの直後で Backspace するとマーカーを消す
- 日本語入力（IME）: 変換中の文字に下線を表示し、カーソル位置を IME に伝える。変換から確定までを1回の Undo で戻せる
- Undo/Redo: 連続した入力はまとめて戻す
- メニューバー（ファイル・編集・ヘルプ）。macOS では OS 標準のメニューバーに表示する
- 多言語対応（英語・日本語）。OS の言語に合わせて起動し、「ヘルプ」メニューかコマンドパレットからその場で切り替えられる（選んだ言語は保存される）
- ヘルプ: 「使い方とキー操作」（F1）と「RabbitDown について」
- 新規作成・開く・保存・名前を付けて保存。OS の保存ダイアログが使えない環境（コンテナ内など）では、保存先のパスを入力するダイアログになる
- コマンドパレット: 組み込みのコマンドとプラグインのコマンドを、あいまい検索して実行する
- Ctrl（macOS は Cmd）+クリックでリンクを開く。相対パスの `.md` はエディタで開く
- ファイルの改行コード（LF / CRLF）と BOM を保持する。UTF-8 以外のファイルは開かない（誤って上書きしないため）
- 未保存の変更がある状態で、開く・終了・ウィンドウを閉じる操作をすると確認を出す

## 速さの工夫

- 画面に見えている行だけを整形・描画する
- 編集のたびに全文を解析し直さない。空行で区切ったチャンクのうち、変更されたものだけを再解析する（前回との共通部分を先頭と末尾から比較）
- 行の高さはキャッシュし、変化した行だけを更新する

目安（35,000行・1.2MB の文書、表示行数は約46行）:

| 計測 | 環境 | 時間 |
|---|---|---|
| 1文字入力あたりの解析 | release、`examples/bench_edit.rs` | 約 0.9ms |
| 1文字入力ごとの解析＋レイアウト（GPU 描画と画面反映は含まない） | release、`RABBITDOWN_BENCH_TYPING=1` | 中央値 6.8ms（p90 8.0ms） |

内訳は、解析とソースのコピーが約 2.3ms、見えている行の整形が約 3.6ms。

## キー操作

`Ctrl` は macOS では `Cmd`。

| 操作 | キー |
|---|---|
| 新規作成 / 開く / 保存 / 名前を付けて保存 | Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S |
| 太字 / 斜体 / インラインコード | Ctrl+B / Ctrl+I / Ctrl+E |
| 元に戻す / やり直す | Ctrl+Z / Ctrl+Shift+Z（Ctrl+Y） |
| コマンドパレット | Ctrl+Shift+P |
| 使い方とキー操作 | F1 |
| 単語移動 | Ctrl+←/→（macOS は Option+←/→） |
| 文書の先頭 / 末尾 | Ctrl+Home/End（macOS は Cmd+↑/↓） |

## インストール

### Nix / NixOS

```sh
nix run github:<owner>/rabbitdown   # 試しに起動（リポジトリ公開後）
nix run .                            # このリポジトリ内で起動
nix profile install .                # ユーザー環境にインストール
```

NixOS の設定に組み込む場合は、flake の `overlays.default` か `packages.<system>.default` を使う。Vulkan・Wayland などの実行時ライブラリは、ラッパーで自動的に設定される。

### Linux（tar.gz）

展開したディレクトリで `install.sh` を実行すると、実行ファイル・`.desktop`・アイコンが入る。

```sh
tar xf rabbitdown-*-linux.tar.gz && cd rabbitdown-*-linux
./install.sh                    # ~/.local にインストール（root なら /usr/local）
./install.sh --prefix /opt/rd   # インストール先を指定
./install.sh --uninstall        # 削除
```

tar.gz 版はライブラリを同梱しないため、libxkbcommon が必要（デスクトップ環境には通常入っている）。何も入れずに使いたい場合は AppImage を使う。

## 言語

起動時の言語は、次の順で決まる。

1. 環境変数 `RABBITDOWN_LANG`（`en`、`ja`）
2. 前回メニューで選んだ言語（設定ファイルに保存）
3. OS の言語設定
4. 英語

設定ファイルの場所: Linux は `~/.config/rabbitdown/settings.conf`、macOS は `~/Library/Application Support/RabbitDown/settings.conf`、Windows は `%APPDATA%\RabbitDown\settings.conf`。

翻訳は `crates/rabbitdown-app/locales/` に、1言語1ファイル（`en.toml`、`ja.toml`）で置いてある。言語を追加するには、`en.toml` を `<言語コード>.toml` としてコピーして訳し、`_name` にその言語自身での言語名を書く。それだけで言語メニューに並ぶ。ビルド時に英語と照らし合わせ、キーの不足や `{path}` などの差し込み部分の食い違いがあればビルドを止める。

## 構成

| クレート | 役割 |
|---|---|
| `crates/rabbitdown-core` | 編集状態（ropey）、Undo 履歴、Markdown の行解析と表示変換、差分解析、ファイルの読み書き。UI に依存しない |
| `crates/rabbitdown-plugin-api` | プラグイン API。UI に依存しない。将来は WASM で外部プラグインに対応する想定 |
| `crates/rabbitdown-app` | GPUI アプリ本体（実行ファイル `rabbitdown`） |

### プラグイン

`rabbitdown_plugin_api::Plugin` を実装する。できることは次のとおり。

- コマンドを提供する（コマンドパレットに並ぶ。表示名は UI の言語コードを受け取って言語ごとに返せる）
- 保存前フック
- コードブロックの描画（API のみ。アプリ側は未対応）

プラグインは文書を直接書き換えず、`Effect`（置換・通知）を返し、それをホストが適用する。同梱の例は `crates/rabbitdown-app/src/plugins.rs`（文字数カウント）。

## 開発（Docker、Linux / Wayland）

```sh
docker compose build
docker compose run --rm dev cargo run -- examples/sample.md   # ホストの Wayland にウィンドウを表示
docker compose run --rm dev cargo test --workspace
docker compose run --rm dev bash
```

- GPU は `/dev/dri` 経由で Vulkan（mesa）を使う。
- 日本語入力は、ホストの IME（fcitx5 など）が Wayland の text-input プロトコル経由で効く。
- cargo のキャッシュとビルド成果物（`/target`）は名前付きボリュームに置く。初回のビルドは時間がかかる（gpui のコンパイルで約 25 分）。

### リリース用のビルド

Linux の配布物は、CI と同じ Debian 11（glibc 2.31）の環境でビルドする。

```sh
docker build -f docker/Dockerfile.release -t rabbitdown-release .
docker run --rm -v "$PWD":/src -v rd-release-target:/target rabbitdown-release
# → dist/ に AppImage と tar.gz ができる
```

macOS は `packaging/macos/bundle.sh`、Windows は `packaging/windows/package.ps1` で同じものを作れる（手順は各スクリプトの先頭にある）。

### CI / CD（GitHub Actions）

- `.github/workflows/ci.yml`: push と PR のたびに、Linux・macOS・Windows でビルドとテストを行う（Linux では fmt と clippy も実行）。あわせて `nix build` も確認する。
- `.github/workflows/release.yml`: `v*` タグを push すると、各 OS 向けの配布物を作って GitHub Release に公開する。チェックサム（`SHA256SUMS.txt`）も添付する。

リリースの手順:

```sh
# Cargo.toml の version を上げてコミットしてから
git tag v0.2.0
git push origin v0.2.0
```

タグと `Cargo.toml` のバージョンが違う場合は失敗する。`-` を含むタグ（`v0.2.0-beta.1` など）はプレリリースになる。macOS の署名を行う場合は、リポジトリの Secrets に `MACOS_SIGN_IDENTITY` を設定する（証明書をキーチェーンに読み込む手順は別途必要）。

### 依存の固定について

`Cargo.lock` は gpui 0.2.2 同梱の lockfile を元にしている。最新の依存で解決し直すと、gpui が使う `xattr` 0.2.3 が新しい `libc` でビルドできなくなる。そのため、`cargo update` を全体にかけないこと。gpui を上げるときは、新しいバージョンの lockfile を元に作り直す。

## ライセンス

[GNU General Public License v3.0](../LICENSE)（GPL-3.0-only）。

同梱フォント（Noto Sans JP、Noto Sans）のライセンスは [SIL Open Font License 1.1](../assets/fonts/OFL.txt)。

## 既知の制限

- チャンクをまたぐ構文（離れた位置にある参照リンクの定義など）は解決しない
- リモート画像（http/https）は表示しない
- コマンドパレットでは、日本語入力の変換中の文字が表示されない（確定すると反映される）
- コンテナ内で動かす場合、開けるのはリポジトリ配下のファイルだけ。「開く」のファイルダイアログと「URL を開く」は、ポータルや xdg-open がないため動かない可能性が高い（「名前を付けて保存」はパス入力ダイアログで代替できる）

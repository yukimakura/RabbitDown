# RabbitDown

English | [日本語](docs/README.ja.md)

<img src="assets/icons/rabbitdown-128.png" alt="RabbitDown" width="96" align="right">

A fast Markdown editor with live preview: text is formatted as you type, at native speed. Built with Rust and [GPUI](https://www.gpui.rs/) for Linux, macOS, and Windows.

![Screenshot](docs/screenshot.png)

## Download

Pick the file for your platform from [GitHub Releases](../../releases). Every package runs without installing any extra runtime.

| OS | File | Notes |
|---|---|---|
| Linux (x86_64 / aarch64) | `rabbitdown-<version>-<arch>.AppImage` | Make it executable and run it. Requires glibc 2.31 or newer (Debian 11, Ubuntu 20.04, RHEL 9, and later) |
| Linux (x86_64 / aarch64) | `rabbitdown-<version>-<arch>-linux.tar.gz` | Use `install.sh` to add it to your application menu |
| macOS (Intel / Apple Silicon) | `rabbitdown-<version>-macos-universal.dmg` | macOS 11 or newer. The app is not notarized yet, so right-click and choose "Open" the first time |
| Windows (x86_64) | `rabbitdown-<version>-windows-x86_64.zip` | Extract it and run `RabbitDown.exe`. No VC++ runtime needed |

Requirements: a GPU driver with Vulkan (Linux), Metal (macOS), or DirectX 11 (Windows). The Linux build embeds its Japanese font (Noto Sans JP), so no fonts need to be installed.

## Features

- **Live preview while typing**: only the line with the cursor shows its Markdown markup (dimmed); every other line is rendered. Code blocks and tables switch as a whole
- Headings, bold, italic, strikethrough, inline code, links, lists (•), tasks (□/■), block quotes, code blocks, horizontal rules, tables, and images (local files, when an image fills the whole line)
- Editing helpers: Enter continues lists, quotes, numbering, and tasks, and Enter on an empty item ends the list. Tab / Shift+Tab indent and outdent list items. Backspace right after a list marker removes the marker
- IME (Japanese input): composing text is underlined and the cursor position is reported to the IME. Composition and commit undo as a single step
- Undo/Redo, with consecutive typing grouped together
- Menu bar (File, Edit, Help). On macOS it uses the native menu bar
- Multiple languages (English, Japanese). Starts in your OS language; switch at any time from the Help menu or the command palette (the choice is remembered)
- Help: "Usage and shortcuts" (F1) and "About RabbitDown"
- New, Open, Save, and Save As. Where the OS save dialog is unavailable (for example, inside a container), Save As asks for a path instead
- Command palette with fuzzy search over built-in and plugin commands
- Ctrl+click (Cmd+click on macOS) opens links. Relative `.md` links open in the editor
- Preserves line endings (LF / CRLF) and the BOM. Refuses to open non-UTF-8 files so they cannot be overwritten by accident
- Asks before discarding unsaved changes when opening a file, quitting, or closing the window

## Performance

- Only the lines visible on screen are laid out and drawn
- Edits do not re-parse the whole document. The document is split into blank-line-separated chunks, and only changed chunks are re-parsed (found by comparing the common prefix and suffix with the previous version)
- Line heights are cached and only changed lines are updated

Measured on a 35,000-line, 1.2 MB document with about 46 visible lines:

| Measurement | Setup | Time |
|---|---|---|
| Parsing per keystroke | release, `examples/bench_edit.rs` | about 0.9 ms |
| Parsing + layout per keystroke (excludes GPU drawing and presentation) | release, `RABBITDOWN_BENCH_TYPING=1` | median 6.8 ms (p90 8.0 ms) |

Of that, parsing and copying the source take about 2.3 ms, and laying out the visible lines about 3.6 ms.

## Keyboard shortcuts

On macOS, `Ctrl` is `Cmd`.

| Action | Keys |
|---|---|
| New / Open / Save / Save As | Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S |
| Bold / Italic / Inline code | Ctrl+B / Ctrl+I / Ctrl+E |
| Undo / Redo | Ctrl+Z / Ctrl+Shift+Z (Ctrl+Y) |
| Command palette | Ctrl+Shift+P |
| Usage and shortcuts | F1 |
| Move by word | Ctrl+←/→ (Option+←/→ on macOS) |
| Start / end of document | Ctrl+Home/End (Cmd+↑/↓ on macOS) |

## Installation

### Nix / NixOS

```sh
nix run github:<owner>/rabbitdown   # try it (once the repository is public)
nix run .                            # run from this repository
nix profile install .                # install into your user profile
```

To add it to a NixOS configuration, use the flake's `overlays.default` or `packages.<system>.default`. Runtime libraries such as Vulkan and Wayland are set up automatically by a wrapper.

### Linux (tar.gz)

Run `install.sh` in the extracted directory to install the executable, the `.desktop` file, and the icons.

```sh
tar xf rabbitdown-*-linux.tar.gz && cd rabbitdown-*-linux
./install.sh                    # installs into ~/.local (/usr/local when run as root)
./install.sh --prefix /opt/rd   # choose the install location
./install.sh --uninstall        # remove it
```

The tar.gz package does not bundle libraries, so it needs libxkbcommon (normally present on desktop systems). Use the AppImage if you want nothing extra installed.

## Languages

The language at startup is chosen in this order:

1. The `RABBITDOWN_LANG` environment variable (`en`, `ja`)
2. The language last chosen from the menu (saved in the settings file)
3. The OS language setting
4. English

Settings file location: `~/.config/rabbitdown/settings.conf` on Linux, `~/Library/Application Support/RabbitDown/settings.conf` on macOS, and `%APPDATA%\RabbitDown\settings.conf` on Windows.

Translations live in `crates/rabbitdown-app/locales/`, one file per language (`en.toml`, `ja.toml`). To add a language, copy `en.toml` to `<code>.toml`, translate it, and set `_name` to the language's own name; it then appears in the language menu automatically. The build checks every file against English and fails on missing keys or mismatched placeholders such as `{path}`.

## Project layout

| Crate | Purpose |
|---|---|
| `crates/rabbitdown-core` | Editing state (ropey), undo history, line-level Markdown analysis and display conversion, incremental parsing, file encoding. No UI dependency |
| `crates/rabbitdown-plugin-api` | Plugin API with no UI dependency. External plugins via WASM are planned |
| `crates/rabbitdown-app` | The GPUI application (executable `rabbitdown`) |

### Plugins

Implement `rabbitdown_plugin_api::Plugin`. A plugin can:

- Provide commands (listed in the command palette; titles receive the UI language code so they can be localized)
- Hook into saving (before save)
- Render code blocks (API only; the app does not use it yet)

Plugins never modify the document directly. They return `Effect`s (replace text, show a notification) that the host applies. A bundled example is in `crates/rabbitdown-app/src/plugins.rs` (character count).

## Development (Docker, Linux / Wayland)

```sh
docker compose build
docker compose run --rm dev cargo run -- examples/sample.md   # opens a window on the host's Wayland
docker compose run --rm dev cargo test --workspace
docker compose run --rm dev bash
```

- The GPU is used through Vulkan (Mesa) via `/dev/dri`.
- The host IME (fcitx5 and others) works through the Wayland text-input protocol.
- The cargo cache and build output (`/target`) live in named volumes. The first build takes a while (about 25 minutes to compile gpui).

### Release builds

Linux packages are built on Debian 11 (glibc 2.31), the same as CI.

```sh
docker build -f docker/Dockerfile.release -t rabbitdown-release .
docker run --rm -v "$PWD":/src -v rd-release-target:/target rabbitdown-release
# → the AppImage and tar.gz are written to dist/
```

On macOS use `packaging/macos/bundle.sh`; on Windows use `packaging/windows/package.ps1` (instructions are at the top of each script).

### CI / CD (GitHub Actions)

- `.github/workflows/ci.yml`: builds and tests on Linux, macOS, and Windows for every push and pull request (Linux also runs fmt and clippy), and checks `nix build`.
- `.github/workflows/release.yml`: pushing a `v*` tag builds packages for every platform and publishes them to a GitHub Release, together with `SHA256SUMS.txt`.

To release:

```sh
# bump version in Cargo.toml and commit first
git tag v0.2.0
git push origin v0.2.0
```

The workflow fails if the tag does not match the version in `Cargo.toml`. Tags containing `-` (such as `v0.2.0-beta.1`) become pre-releases. To sign the macOS app, set the `MACOS_SIGN_IDENTITY` repository secret (importing the certificate into the keychain is a separate step).

### Pinned dependencies

`Cargo.lock` is based on the lockfile shipped with gpui 0.2.2. Re-resolving with the latest dependencies breaks the build, because the `xattr` 0.2.3 crate that gpui uses does not compile against newer `libc`. Do not run `cargo update` on the whole workspace. When upgrading gpui, start again from the new version's lockfile.

## License

[GNU General Public License v3.0](LICENSE) (GPL-3.0-only).

The bundled fonts (Noto Sans JP, Noto Sans) are licensed under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).

## Known limitations

- Syntax that spans chunks (such as a reference-link definition far from where it is used) is not resolved
- Remote images (http/https) are not shown
- The command palette does not show IME composing text (the text appears once committed)
- Inside a container, only files under the repository are accessible. The Open file dialog and "open URL" probably do not work there, because there is no portal or xdg-open (Save As falls back to the path dialog)

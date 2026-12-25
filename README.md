# gPin (`gpin`)

Fast, GPU-accelerated desktop client for browsing Pinterest boards, exploring recommendations, inspecting high-resolution originals, and saving or repinning pins — built in Rust with [GPUI / `gpui-kit`](https://github.com/zed-industries/zed).

## Features

- **Three-column desktop workspace**:
  - **Sidebar**: Cookie-based Pinterest session authentication, searchable boards list (`gpui-kit` `List`), and board pin counts.
  - **Resizable Feed Column**: Virtualized feed switching between **Board Pins** (`Пины доски`), **Board Recommendations** (`Рекомендации`), and **Global Keyword Search** (`BaseSearchResource` without requiring a board) with incremental pagination and cached previews.
  - **Pin Details & Multi-Tab Viewer**: Open multiple pins in tabs, toggle original (`orig`) image loading, zoom (`50%`–`400%` via buttons, double-click, or mouse wheel / trackpad scroll) and pan zoomed images by dragging.
- **Smart Pin Recommendations**:
  - Multi-stage recommendation cascade (`RelatedPinFeedResource` -> `RelatedModulesResource` -> metadata `BaseSearchResource` fallback) displayed in a dynamic 2-column masonry-style `GridLayout` with source badges and pagination.
- **Pin Actions & Publishing**:
  - **Save to board (Repin)** via `RepinResource/create/` with searchable board selector and inline status/error feedback.
  - **Download original** to disk with native file save dialog and remembered last save directory.
  - **Add Pin from URL** modal (`PinResource/create/`).
  - **Open in browser** directly on `pinterest.com`.
- **Keyboard Navigation**:
  - `Up` / `Down` — step through pins in the feed
  - `Ctrl+Tab` / `Ctrl+Shift+Tab` — switch open pin tabs
  - `Cmd+W` / `Ctrl+W` — close active tab (`Cmd+Shift+W` / `Ctrl+Shift+W` — close all tabs)
  - `Cmd+R` / `F5` — refresh current board feed
  - `Esc` — refocus main workspace or close active tab
  - `Cmd+Q` / `Ctrl+Q` — quit
- **Local Caching & Session Persistence**:
  - Singleflight in-flight image deduplication + bounded concurrent preview fetching (`cache/images/`).
  - Bounded LRU-evicting disk cache stored in OS-specific gPin directories (macOS: `~/.gpin/`, Linux: `~/.local/share/gpin/` & `~/.cache/gpin/`, Windows: `%LOCALAPPDATA%\gpin\`) with dedicated storage for board pins (`board_pins/feeds/`, `board_pins/images/`) isolated from recommendation feeds/images (`feeds/`, `images/`), plus app state persistence (`app_state.json`, `dock_layout.json`) and OS keychain / `0600` session storage.
- **Cross-Platform Desktop Support**:
  - Native macOS Dock icon + `.app` bundle metadata and Windows `.exe` embedded `.ico` resource built via GitHub Actions for macOS (`arm64`, `x86_64`) and Windows (`x86_64`).

## Authentication Setup

gPin uses your existing Pinterest web session via built-in WebView login (**Войти через Pinterest**) or manual Cookie / cURL fallback:

1. Sign in to [pinterest.com](https://www.pinterest.com/) in your browser.
2. Open DevTools -> Application/Storage -> Cookies (or Network tab headers) and copy:
   - your Pinterest **username**
   - the full `Cookie` header string (must include `csrftoken` and session cookies)
3. Paste them into the sidebar login form and click **Войти**.

Credentials are stored in the OS Keychain / Credential Manager on macOS & Windows (with `0600` file fallback in `~/.gpin/session.json` on macOS, `~/.config/gpin/session.json` on Linux, and `%APPDATA%\gpin\session.json` on Windows) and should never be committed.

## Build & Run

### Prerequisites

- Rust toolchain (`stable`) with `cargo`
- macOS or Windows desktop environment (GPU rendering via GPUI)

### Commands

```bash
# Run in development mode
cargo run

# Build release binary
cargo build --release

# Check, lint, and run tests
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test

# Or run Linux check + clippy + tests in the pre-cached Docker container
docker compose run --rm ci
```

## Project Structure

```text
├── .github/workflows/
│   ├── ci.yml                 # PR & commit CI in pre-cached Docker container
│   ├── docker-cache.yml       # Pre-builds & pushes ghcr.io/<owner>/gpin-ci cache image
│   ├── pr-merge.yml           # Post-merge PR verification in Docker container
│   └── release.yml            # Release builds (Docker Linux, macOS, Windows) + GitHub Release
├── Dockerfile                 # Multi-stage cargo-chef cached Rust + Linux deps image
├── docker-compose.yml         # Local containerized check / clippy / test runners
├── assets/                    # App icons (.png, .icns, .ico), Info.plist, Windows .rc
├── build.rs                   # Embeds Windows application icon resource
├── src/
│   ├── api/                   # Pinterest HTTP client, parser, boards/recs & mutations
│   ├── state/                 # GPUI app state (auth, feed, tabs, mutations, persistence)
│   ├── ui/                    # Sidebar, virtualized feed, details/zoom viewer, recs grid, tabs
│   ├── app_icon.rs            # Window & macOS Dock icon helpers
│   ├── cache.rs               # Session, app state, feed JSON, and image cache
│   ├── models.rs              # Core data structures (Board, PinData, OpenPinTab, etc.)
│   └── main.rs                # Application bootstrap & keybindings
└── tests/                     # Integration & unit tests across API, cache, state, and UI helpers
```

## CI / Releases

Every push and pull request runs `cargo check`, `cargo clippy -- -D warnings`, and `cargo test` inside a pre-cached Linux Docker container (`Dockerfile` + `cargo-chef`) backed by GitHub Actions cache and `ghcr.io/<owner>/gpin-ci`.

- **Docker CI Cache (`docker-cache.yml`)**: Automatically pre-builds and pushes `ghcr.io/<owner>/gpin-ci:latest` and the `cache` buildx layers whenever `Dockerfile`, `Cargo.toml`, `Cargo.lock`, or `.dockerignore` change on `main`/`master` (or manually via `workflow_dispatch`).
- **CI (`ci.yml`) & PR Merge (`pr-merge.yml`)**: Reuse the pre-compiled dependency layers from `ghcr.io` / GitHub Actions cache, so changes in `src/` and `tests/` only recompile `gpin` itself offline (`--offline --locked`).
- **Release (`release.yml`)**: Runs Dockerized `test` (`check`/`clippy`/`test`) and `build-linux` (`release-builder` stage + `.deb`/`.tar.gz`), alongside native `macos-15` and `windows-latest` builds, and publishes artifacts + `SHA256SUMS.txt` when a GitHub Release is published (`release: types: [published]`).

### macOS First Launch Note

GitHub Actions builds ad-hoc sign `gPin.app` (`codesign --force --deep --sign -`), so Apple notarization is not attached. If macOS Gatekeeper warns about an unverified developer after downloading from the browser, open **System Settings -> Privacy & Security -> Open Anyway** (or run `xattr -d com.apple.quarantine /Applications/gPin.app`).

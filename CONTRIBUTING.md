# Contributing to Oxigram

Thank you for your interest in contributing to Oxigram!

## Design Philosophy

Oxigram aims to stay **small, fast, and lightweight**:
- Avoid heavy runtime frameworks (no Electron / Chromium / WebView).
- Keep binary size and RAM usage low (`opt-level = "s"`, `lto = true`, minimal allocations).
- Prefer pure-Rust crates and avoid adding native C/C++ build dependencies that break cross-compilation across all supported targets (Windows x64/x86/ARM64, Linux x64/ARM64, macOS Intel/Apple Silicon).

## Repository Structure

- `core/` (`oxigram-core`): Telegram client via `grammers`, SQLite session/cache, media downloading, notifications, search, and i18n runtime.
- `native/` (`oxigram-native`): Native Slint desktop UI, message rendering, audio/video playback, tray integration, and updater.
- `native/ui/app.slint`: Declarative Slint UI definition.
- `native/translations/`: `.po` translation catalogs (`ru`, `uk`).
- `packaging/`: Installer scripts and Linux/AUR packaging files.

## Development Workflow

1. Fork the repository and create a branch from `main`.
2. Make focused, clean changes. Follow existing code conventions and avoid duplicating logic.
3. **Update translations**: If you add any user-facing `@tr("...")` or `tr!("...")` string, add translations for it in both:
   - `native/translations/ru/LC_MESSAGES/oxigram-native.po`
   - `native/translations/uk/LC_MESSAGES/oxigram-native.po`
   CI enforces complete translation coverage via `i18n::tests::every_text_is_translated`.
4. Run tests and checks before submitting your PR:
   ```sh
   cargo test --workspace
   ```
   > On Linux, install the native build dependencies documented in `README.md` (`libsqlite3-dev`, `libxkbcommon-dev`, `libfontconfig1-dev`, `libgtk-3-dev`, `libasound2-dev`, etc.).
5. Open a Pull Request describing the motivation and testing performed.

# Obsidian Chat

A darker native desktop multi-account messaging client built in Rust (`eframe`/`egui`) combining a pitch-dark obsidian interface with isolated multi-account support.

Licensed under the **GNU General Public License v2.0 or later (GPL-2.0-or-later)**.

## Features

- **Native Live WhatsApp**: Multi-device QR and 8-character phone pairing, isolated per-account SQLite sessions, real contact names, group metadata, profile photos, typing & read receipts, and full session wipe on logout.
- **Multi-Service Hub**: Run isolated dark web-app profiles for **Microsoft Teams**, **Telegram**, **Discord**, **Slack**, **Messenger**, **Instagram DMs**, **Google Messages**, **Apple Messages (via Mac/Beeper bridge)**, or any **Custom Web App** — each with its own cookies, storage, and one-click Logout & Clear Session.
- **Obsidian Dark UI**: Deep dark and OLED pitch-black themes, drag-and-drop account reordering in the sidebar, smooth hover/click/contact-switching animations, Accounts Overview grid, Contact Info drawer, and full keyboard shortcuts.

See [CHANGELOG.md](CHANGELOG.md) for version notes across releases.

## Downloads

Pre-built binaries are published on the [GitHub Releases](https://github.com/bariscetinbc/obsidian-chat/releases) page:

- **Linux (x86_64 tar.gz)**
- **Linux AppImage (x86_64)**
- **Windows (x86_64 zip)**
- **macOS (Apple Silicon arm64 & Intel x86_64 `.app` archives)**
- **Android (arm64 `.apk`)** — uses 1-device Phone Number Pairing (8-character code with one-tap Copy Code, no QR scanner needed)

## Build from Source

```bash
cargo build --release
```

## License

Copyright (C) 2026 Obsidian Chat Contributors

This program is free software; you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation; either version 2 of the License, or (at your option) any later version. See [LICENSE](LICENSE) for details.

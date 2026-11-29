# Changelog

All notable changes to **Obsidian Chat** are documented in this file.

## v0.4.0

### What's New
- **Drag-and-Drop Account Reordering**: Drag accounts up or down directly in the left account sidebar with a floating preview badge and emerald insertion indicator.
- **Quick Reorder Menus**: Added **Move Up** and **Move Down** actions to each account's right-click menu in the sidebar, plus **Up** / **Down** buttons in **Settings → Accounts**.
- **Persistent Account Order**: Custom sidebar ordering is saved automatically and restored on restart.
- **Automated Release Notes**: Added structured version notes (`CHANGELOG.md`) integrated directly into GitHub Releases.

---

## v0.3.0

### What's New
- **ZapFast Native WhatsApp Login**: Rebuilt the native WhatsApp pairing screen with a centered obsidian card, live deep-link QR code (`https://wa.me/settings/linked_devices#`), and step-by-step instructions.
- **Automatic QR Refresh & Relink**: Automatically rotates exhausted QR sessions without leaving the login screen stuck.
- **Phone Pairing Improvements**: Added live pairing-code refresh and clear error recovery during 8-character phone number pairing.
- **Silent-Socket Watchdog**: Added a background connection health monitor that detects dead sockets and reconnects automatically.

---

## v0.2.0

### What's New
- **Android APK Support (`arm64`)**: Added native Android builds (`org.obsidianchat.app`) with sandboxed local storage and signed release APKs.
- **1-Device Phone Number Pairing**: Pair WhatsApp directly on a single phone without scanning a QR code using an 8-character linking code with one-tap **Copy Code** and **Copy & Open WhatsApp**.
- **Responsive Mobile Layout**: Automatically switches to single-pane navigation on Android and narrow screens.

---

## v0.1.0

### What's New
- **Obsidian Dark UI**: Pitch-dark and OLED black multi-account desktop interface with smooth hover, click, and contact-switching animations, Accounts Overview grid, and Contact Info drawer.
- **Native Multi-Account WhatsApp**: Isolated per-account SQLite sessions, real contact names, group metadata, profile photos, live chat updates, and complete local data wipe on logout.
- **Multi-Service Isolated Web Apps**: Dedicated dark profiles with isolated cookies and storage for Microsoft Teams, Telegram, Discord, Slack, Messenger, Instagram DMs, Google Messages, Apple Messages (via BlueBubbles / Beeper / iCloud bridge), and custom web apps.
- **Multi-Platform Releases (GPL-2.0-or-later)**: Pre-built binaries for Linux (`tar.gz` and `AppImage`), Windows (`zip`), and macOS (Apple Silicon `arm64` and Intel `x86_64`).

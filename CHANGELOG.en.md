# Changelog

All notable changes to Djie Shell. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/).

Indonesian version: [CHANGELOG.md](CHANGELOG.md) · Latest download: [Releases](https://github.com/masadjie/djie-shell/releases/latest) · Website: [masadjie.github.io/djie-shell](https://masadjie.github.io/djie-shell/)

---

## [Unreleased]

## [0.5.6] — 2026-12-06

### Fixed
- **Confirmation before deleting**: deleting a host, snippet, port forwarding rule, database connection, or backup file now always asks first. Cancel is the default, and the delete button is red. Some of these used to delete on a single click (macOS, Windows & Linux)
- **Linux is no longer labeled beta** in the README, website, and app info, since it has the same features as Mac & Windows

## [0.5.5] — 2026-12-06

### New
- **🎯 Target database in the SQL tab** — a searchable "Database" dropdown always sits above the editor (SQL Server, MySQL, MariaDB). The target is picked automatically: the database clicked in the sidebar, then the last one used on that connection, then the connection's default. The query is read too: if its table exists in only one other database, the target switches there (read queries only); if it exists in several, you choose; `USE db` and `db.schema.table` are followed. Queries that change data (INSERT, UPDATE, DELETE, DROP, …) are never moved automatically and always ask for confirmation showing the connection and database. Query history remembers the database. Idea and first implementation by [@dimasardnsyh](https://github.com/dimasardnsyh) ([#4](https://github.com/masadjie/djie-shell/issues/4), [#5](https://github.com/masadjie/djie-shell/pull/5)) (core, macOS, Windows & Linux)
- **🔎 Table suggestions from every database** — typing a table name in the SQL tab suggests matches from all accessible databases, with row counts. A table with the same name in several databases (e.g. `d_account` in NayagaOMS_BB and NayagaOMS_Dev) appears once per database, labeled with the database name; picking one from another database switches the target there. Tab / ⏎ picks, ↑↓ moves, Esc closes (macOS, Windows & Linux)
- **✨ New About page + the Djie family** — a big card with a glowing logo, version, and update/GitHub/website buttons, plus cards for every Djie app: Djie Shell, Djie Clean, Djie Cast and Djie CMS Pro (macOS, Windows & Linux)
- **🔑 Create an SSH key right from New Host** — choose **Create / import SSH key…** in the host editor to generate an Ed25519 key or import an existing one without leaving the editor; **Back to host** returns to the form with everything you typed still there. The new key is selected and its public key copied to the clipboard (macOS, Windows & Linux)
- **🐧 Linux on par with macOS & Windows** — the Linux app now has every page the others have: Dashboard of all servers (notifications for servers down / CPU-RAM-disk full), Server Info, Manage Server (processes, systemd services, cron, logs), two-pane SFTP + remote file editor, Database (23 kinds, over an SSH tunnel, backup & restore), Docker (local or over SSH, aligned columns, Compose), split & broadcast, run a command on many servers, Port Forwarding, Known Hosts, Logs, Team, vault sync through Google Drive, autocomplete + sudo password fill, host import from PuTTY/WinSCP/MobaXterm/ssh config/CSV, categorized sidebar, open automatically with the key in the keyring (Secret Service) + auto-lock, Calm/Aurora themes, Donate, and version history (Linux)
- **⚙️ Settings page on Linux** — the gear button in the sidebar or Ctrl+, replaces the Appearance menu: theme style with previews, light/dark/system mode, language, default terminal theme (Automatic + every theme), terminal font size (Ctrl+0 returns to it, Ctrl+= / Ctrl+− to zoom), autocomplete & command history, auto-lock, and updates. Changes apply right away to open terminal tabs (Linux)
- **✨ Elegant theme on Linux** — warm charcoal, champagne-gold accent, serif titles; stored alongside the Calm/Aurora choice (Linux)
- **🖥️ Local Server on Linux** — Nginx + PHP, MySQL, PostgreSQL, and MongoDB are downloaded once (portable x86_64 & aarch64 binaries) and started/stopped from the app; Apache uses the distro package (`apache2` / `httpd`) when installed; open in browser, open in Database, logs, change ports & project folder (core & Linux)
- **👤 Account page on Linux** — Google account, Drive sync status, vault contents, link to Settings, sign out, or sign out & remove data from this computer (Linux)
- **🔔 Automatic updates on Linux** — a notification when a new version is on GitHub Releases; when the app runs as an AppImage, **Download & install** fetches the AppImage for your architecture (x86_64/aarch64), replaces the running file, and offers a restart; otherwise it opens the download page (Linux)
- **Oh My Posh / Starship prompt icons on Linux** — Symbols Nerd Font ships as a terminal fallback, same as Mac & Windows (Linux)

### Fixed
- **Docker menu no longer goes blank when Docker isn't running** — the whole window used to go empty if Docker Desktop/OrbStack wasn't started, and only recovered after restarting the app. The Docker page now shows "Docker isn't running" with a Try Again button, and connects by itself once Docker is ready. Reported by [@PurwadiPw](https://github.com/PurwadiPw) ([#3](https://github.com/masadjie/djie-shell/issues/3)) (macOS)
- **Local Server: PostgreSQL stops right away** — Stop now uses a "fast shutdown", so it no longer waits 30 seconds while a Database tab is still connected (core: macOS & Linux)

## [0.5.4] — 2026-12-03

### New
- **⚙️ Settings page** — the gear button in the sidebar (or ⌘, / Ctrl+,) opens one page with every setting: theme style, light/dark mode, language, a **default terminal theme** for all hosts, **terminal font size**, autocomplete & command history, Touch ID / Windows Hello, auto-lock, and updates (macOS & Windows)
- **✨ Third theme: Elegant** — warm charcoal with a champagne-gold accent and serif titles, alongside Calm and Aurora; pick it in Settings → Theme style (macOS & Windows)
- **🎨 New "Calm" theme + theme switch** — a plain, tidy, native-feeling look (neutral background without moving gradients, single-color line icons in the menu, flat buttons, cards without glow) is the new default; the original theme stays as **Aurora** under View → Theme style (macOS & Windows)
- **🔓 Open automatically** — the app opens straight away without the master password; the vault key is kept in the macOS Keychain / Windows Credential Manager. An **Auto-lock** setting in Account: never, after 15 minutes of inactivity, when the computer sleeps or the screen locks, or every time the app opens (macOS & Windows)
- **Windows: automatic updates** — the **Update now** button on the new-version notice and the About page downloads the matching installer (with progress), installs it, and opens Djie Shell again ([#1](https://github.com/masadjie/djie-shell/issues/1))
- **Windows: PuTTY-style copy & paste in the terminal** — selecting text copies it; right-click copies when there is a selection and pastes when there isn't; **Shift + right-click** opens the menu, where this mode can be turned off ([#2](https://github.com/masadjie/djie-shell/issues/2))
- **📜 Version history in About** — the About page lists every release from 0.1.0 onward (new, changed, fixed), in the app's language; the newest release is expanded and the version you are running is marked (macOS & Windows)
- **Termius-style CSV import** — CSV import now understands the `Hostname/IP`, `Groups` (subgroups as `Parent > Child`), `Tags`, `Password`, and `Protocol` columns (Telnet/serial sessions are skipped); tags and passwords are saved too. Termius itself has no host export yet, so this applies to CSV files prepared for Termius or written by hand (core)

### Changed
- **Grouped menu** — the sidebar is grouped into Overview, Servers, Files & Data, Access & Network, Tools, Community; click a group title to collapse it (macOS & Windows)
- **Tidier Docker** — the container list has aligned columns (Name · Status · Port · CPU · Memory) with headers, short colored statuses ("Up 4 days", "Stopped (0)"), memory per container, and total CPU per Compose project (macOS & Windows)
- **❤️ Donations through Saweria** — the Donate page (macOS & Windows), the website, and the GitHub Sponsor button now point to [saweria.co/adjiedotapk](https://saweria.co/adjiedotapk): pay with QRIS, GoPay, OVO, DANA, or LinkAja with no receipt to send; a QR code replaces the old QRIS

### Fixed
- **Windows: the update button downloads the right installer** — the new-version notice always downloaded the ARM64 installer, even on x64 PCs ([#1](https://github.com/masadjie/djie-shell/issues/1)); it now matches the Windows architecture
- **Tailscale SSH** — the Dashboard, Server Info, Server Admin, SFTP, Docker, databases over SSH, and tunnels can now log in to servers that use Tailscale SSH (tailnet identity, no password or key). Before, they showed "the server rejected the login" even though the terminal connected; the app's built-in SSH now tries the `none` method first, just like OpenSSH (core, macOS, Windows, Linux & iOS)
- **Docker: container Start/Stop/Restart buttons work again** — on macOS clicks on a row's buttons were swallowed by the row itself; the buttons are now always faintly visible (full on hover) and clickable on macOS & Windows. With the detail panel open, the Port/CPU/Memory columns are hidden so container names aren't truncated

## [0.5.3] — 2026-12-01

### New
- **📥 Import hosts from other apps** — the Import button on the Hosts page brings over sessions from **PuTTY**, **WinSCP**, **MobaXterm**, **`~/.ssh/config`**, or **CSV** in one go, instead of adding them one by one. On Windows, PuTTY & WinSCP sessions (registry) and `WinSCP.ini` / `MobaXterm.ini` are found automatically; on macOS pick the exported file (`.reg`, `.ini`, `.mxtsessions`). A preview comes before saving: folders become groups, hosts you already have are skipped, non-SSH sessions (RDP, FTP, Telnet, …) are ignored. OpenSSH private keys and `.ppk` keys without a passphrase go into the Keychain, WinSCP saved passwords are imported (unless WinSCP uses a master password), and ProxyJump in ssh config becomes a jump host (core, macOS & Windows)

## [0.5.2] — 2026-11-26

### New
- **🔑 Fill the sudo password from the saved host** — when the SSH terminal shows a `[sudo] password for <user>:` prompt (or `Password:` after a `sudo` command), it offers to fill in that host's saved password: **Tab** or click to fill, **Esc** to dismiss. It only appears when the user in the prompt matches the host's user and a password is saved; it never fills automatically, is never broadcast or kept in history, and is not offered for `su` (the root password) or SSH logins to other servers (macOS & Windows)

## [0.5.1] — 2026-11-23

Bug-fix release for v0.5.

### Fixed
- Terminal: Oh My Posh / Starship / Powerlevel prompt icons (folders, OS, git, powerline arrows) no longer show as boxes □. Djie Shell now bundles the [Symbols Nerd Font](https://www.nerdfonts.com/) icon font as a fallback, with nothing to install; regular text keeps the terminal font (macOS & Windows)
- Team: an admin no longer turns into a member "waiting for the admin" after the same vault is used with another Google account and synced. Teams already in that state are restored on sync if the admin key is still in the vault; otherwise the app explains the problem (core, macOS & Windows UI)
- Team (macOS): the sync time label follows the app language
- Terminal broadcast no longer forwards the terminal's automatic replies (e.g. the cursor position report `ESC[10;10R`) to other panes — before, stray text such as `;10R` could appear on other servers (macOS & Windows)

## [0.5.0] — 2026-11-21

The biggest release so far: a Dashboard for all servers, Server Admin, database backups, Docker, split & broadcast, and a Linux version (beta).

### New
- **🌐 Bilingual: Indonesian & English** on Mac, Windows, and Linux — follows the system language, or pick it in the View menu / About page / Account ("Bahasa / Language"). Error messages from servers & the core are translated too. Shared dictionary in `i18n/`
- **🐧 Linux (beta)** — the first Linux app (GTK4 + libadwaita + VTE terminal) on the same Rust core: encrypted vault, host list & editor (password / SSH key / agent, jump host, proxy), SSH & local terminal tabs, Keychain, and Snippets. Basic AppImage & Flatpak build scripts in `scripts/`. SFTP, Database, Docker, Dashboard, Team, and Google sync will follow
- **📊 Dashboard for all servers** — a new item at the top of the sidebar
  - One card per server: CPU with a small chart, RAM, disk, load, uptime, network speed — refreshed every 5 seconds, no agent needed (just SSH)
  - Summary: servers online, ones needing attention, average CPU, total RAM in use
  - Orange warning above 75% and red above 90%; offline servers are marked and retried automatically every 20 seconds
  - Filters *All · Needs attention · Offline* and search (name, OS, group)
  - Pick 2–4 servers → **Split & broadcast** in one click; or open a terminal / SFTP straight from a card
- **🔔 Server notifications** — the *Notifications* button on the Dashboard keeps monitoring in the background and shows a desktop notification (macOS & Windows) when a server goes down, comes back, or CPU/RAM/disk goes over 90%; clicking the notification opens the Dashboard
- **▶️ Run a command on many servers** — one command on many servers at once (8 in parallel)
  - Results per server: success/failure, exit code, output (stdout + stderr), duration; failures open automatically
  - Choose servers (all / online only), take a command from Snippets, set a time limit (30 seconds – 30 minutes)
  - *Retry failed* and *Copy all* output
- **🛠️ Server Admin** — a new section: pick a server, then
  - **Processes**, htop style: sort by CPU/memory/PID, search, stop (SIGTERM) or kill -9
  - **systemd services**: start, stop, restart, reload, enable/disable at boot, full status, jump to their logs (confirmation before stopping SSH)
  - **Cron**: schedules explained in plain language ("Every Monday–Friday at 08:00"), add/edit with presets, enable/disable, delete
  - **Logs**: journalctl per service & level, common log files (nginx, syslog, auth, …), filter, follow mode
  - Actions that need root use `sudo -n` automatically; users without sudo get a clear explanation
- **💾 Database backup & restore** — a backup button on every MySQL, MariaDB, PostgreSQL, MongoDB, and SQLite connection
  - Through an SSH host: `mysqldump` / `pg_dump` / `mongodump` run on the server, and the result is streamed & compressed on this computer (nothing to install)
  - Direct connections: use the tools on this computer (PATH, Homebrew, MAMP, Local Server components)
  - Daily / weekly schedule at a chosen time, keep the last N backups, optional upload to Google Drive; a notification when a scheduled backup fails
  - Restore from the backup list with confirmation; progress & a cancel button
- **🐳 Docker** — manage Docker on this computer or on any server over SSH, without exposing the Docker port
  - Containers grouped by Compose project: start, stop, restart, pause, remove
  - Live CPU & RAM per container, following logs (300 – 5,000 lines)
  - One click opens a shell inside a container (SSH tab, or local terminal)
  - Compose projects: up, restart, stop, down; list & remove images
  - Works with Docker Desktop, OrbStack, Rancher, Colima; on servers it tries `sudo -n` automatically when the user isn't in the `docker` group
  - OrbStack-style layout: Containers · Volumes · Images · Networks sidebar, collapsible Compose projects, buttons that appear on hover
  - Container detail panel: CPU & RAM, ports you can open in the browser, command, restart policy, health, IP & network, mounts, environment (masked)
  - List & remove volumes, list networks
- **🪟 Split & broadcast terminals**
  - Split the screen into 2–4 terminals side by side (2 columns, 3 columns, 2×2): duplicate a tab (⌘D / Ctrl+Shift+D), merge open tabs, or open a new host
  - **Broadcast** (⇧⌘B / Ctrl+Shift+B): type once, sent to every split pane — panes are marked orange
  - Click a pane to focus it; take a pane out of the split without closing the tab

## [0.4.0] — 2026-11-20

Three big features: a MAMP-style local server, sharing hosts with a team, and editing files right on the server. 🎬 [Intro video](https://masadjie.github.io/djie-shell/#video)

### New
- **🧱 Local Server** — run a web server & databases on your own computer, like MAMP / XAMPP
  - **Apache or Nginx + PHP 8.4** with configurable port & project folder, an *Open in browser* button
  - **MySQL 8.4, PostgreSQL 17, MongoDB 8** — Start/Stop per database, an *Open in Database* button
  - Components download automatically on first use, with progress & a cancel button; the Apache that ships with macOS is used directly
  - Listens on `127.0.0.1` only; every service stops when the app closes, and leftover processes are cleaned up when it opens again
  - Windows: a button to install the Microsoft Visual C++ Runtime when it's missing
- **👥 Team** — an admin shares hosts with colleagues by email
  - Create a team, choose the hosts to share, invite by email right from the app (Google sends the invitation email)
  - Colleagues join through **Team → Join team** and the [Join team](https://masadjie.github.io/djie-shell/team.html) page; team hosts appear in the Hosts list (read-only) together with their passwords & SSH keys
  - End-to-end encrypted in the admin's Google Drive: the team key is wrapped per member (X25519), team content is signed by the admin (Ed25519)
  - Host changes by the admin are sent automatically; removing a member revokes their Drive access and rotates the team key
- **📝 SFTP: edit & open with other apps**
  - **Built-in editor**: double-click a text file on the server — line numbers, search, save with ⌘S / Ctrl+S, a warning if someone else changed the file, CRLF/LF line endings kept
  - **Open with** VS Code, Sublime, Notepad++, Preview, or any app — every save uploads the file back to the server automatically

### Changed
- Google sign-in now also asks for the `drive.file` permission (only files created/chosen through Djie Shell) for the Team feature — existing users just click **Allow Google Drive access** on the Team page
- Privacy policy updated for the new permission
- Website: Local Server, Team, SFTP editor sections, and the *New in v0.4* / *Full tour* video options

### Fixed
- Windows: the SFTP editor showed only the first line of a file

## [0.3.0] — 2026-11-20

### New
- **📊 Server info** — click *Server info* in the active SSH tab (⇧⌘I / Ctrl+Shift+I)
  - Specs: OS & version, kernel, CPU (model, architecture, core count), uptime, load
  - **Live charts** for CPU, RAM, and network speed, refreshed every 3 seconds
  - RAM, swap, and per-partition storage usage
  - Linux servers (Ubuntu, Debian, CentOS, Alpine, …) & macOS, over SSH — uses the host's key & proxy, nothing installed on the server
- Promo video with narration and captions, plus a 9:16 version for Reels / TikTok / Shorts

### Changed
- Windows build pinned to the .NET 9 SDK for stable CI

## [0.2.0] — 2026-11-20

### New
- **🪟 Windows version** (WinUI 3) with every feature of the Mac version; per-user `Setup.exe` installer, no admin rights needed (x64 & ARM64)
- **🌐 SOCKS5 / HTTP proxy** per host, with login — used by the terminal, SFTP, port forwarding, and database tunnels
- **🗄️ phpMyAdmin-style database**: database & table tree, table overview, paging, structure, a per-column **Search** tab (`=`, `LIKE %…%`, `IN`, `BETWEEN`, `IS NULL`, …), quick search across all columns, a table list you can show/hide
- **⌨️ Local terminal**: zsh on Mac, PowerShell / CMD / WSL on Windows (⇧⌘T / Ctrl+Shift+T)
- Command **autocomplete** in the terminal from the host's history, snippets, and common commands
- SSH agent on Windows: OpenSSH agent & Pageant
- Website: direct DMG / EXE downloads, database, proxy, and local terminal sections

### Fixed
- Windows: blurry rendering on high-DPI screens
- Clearer error messages on macOS

## [0.1.0] — 2026-11-20

First release (macOS).

### New
- Encrypted vault (Argon2id + XChaCha20-Poly1305) with a master password and **Touch ID**
- **Hosts** in a grid or list, groups, tags, card colors, connect to many hosts at once
- SSH terminal (password, SSH key, agent), jump host, agent forwarding, startup snippet, env vars, 7 terminal themes
- Two-pane **SFTP** with drag & drop, progress, chmod
- SSH key **Keychain** (create Ed25519 / import), local/remote/SOCKS **Port forwarding**, **Snippets**, **Known Hosts**, **Logs**
- Database client (MySQL, PostgreSQL, SQL Server, SQLite, Redis, MongoDB, ClickHouse, …)
- **Google Drive sync** (hidden `drive.appdata` folder), Account page, dark & light mode
- Website with privacy policy & terms

[Unreleased]: https://github.com/masadjie/djie-shell/compare/v0.5.3...main
[0.5.3]: https://github.com/masadjie/djie-shell/releases/tag/v0.5.3
[0.5.2]: https://github.com/masadjie/djie-shell/releases/tag/v0.5.2
[0.5.1]: https://github.com/masadjie/djie-shell/releases/tag/v0.5.1
[0.5.0]: https://github.com/masadjie/djie-shell/releases/tag/v0.5.0
[0.4.0]: https://github.com/masadjie/djie-shell/releases/tag/v0.4.0
[0.3.0]: https://github.com/masadjie/djie-shell/releases/tag/v0.3.0
[0.2.0]: https://github.com/masadjie/djie-shell/releases/tag/v0.2.0
[0.1.0]: https://github.com/masadjie/djie-shell/tree/v0.1.0

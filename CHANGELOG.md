# Changelog

Semua perubahan penting di Djie Shell. Format mengikuti [Keep a Changelog](https://keepachangelog.com/id-ID/1.1.0/), versi mengikuti [Semantic Versioning](https://semver.org/lang/id/).

Versi bahasa Inggris: [CHANGELOG.en.md](CHANGELOG.en.md) · Download versi terbaru: [Releases](https://github.com/masadjie/djie-shell/releases/latest) · Website: [masadjie.github.io/djie-shell](https://masadjie.github.io/djie-shell/)

---

## [Unreleased]

## [0.5.6] — 2026-12-06

### Diperbaiki
- **Konfirmasi sebelum menghapus**: hapus host, snippet, port forwarding, koneksi database, dan file backup sekarang selalu bertanya dulu. Batal jadi pilihan bawaan, tombol hapus berwarna merah. Sebelumnya beberapa di antaranya langsung terhapus sekali klik (macOS, Windows & Linux)
- **Linux tidak lagi berlabel beta** di README, website, dan info aplikasi, karena fiturnya sudah sama dengan Mac & Windows

## [0.5.5] — 2026-12-06

### Baru
- **🎯 Target database di tab SQL** — dropdown "Database" yang bisa dicari selalu tampil di atas editor (SQL Server, MySQL, MariaDB). Target dipilih otomatis: database yang diklik di sidebar, lalu yang terakhir dipakai di koneksi itu, lalu database default koneksi. Isi query dibaca: kalau tabelnya hanya ada di satu database lain, target pindah sendiri (untuk query baca saja); kalau ada di beberapa database, kamu yang memilih; `USE db` dan `db.schema.tabel` diikuti. Query yang mengubah data (INSERT, UPDATE, DELETE, DROP, …) tidak pernah dipindah otomatis dan selalu minta konfirmasi dengan nama koneksi & database. Riwayat query ikut menyimpan database-nya. Ide & implementasi awal oleh [@dimasardnsyh](https://github.com/dimasardnsyh) ([#4](https://github.com/masadjie/djie-shell/issues/4), [#5](https://github.com/masadjie/djie-shell/pull/5)) (core, macOS, Windows & Linux)
- **🔎 Saran tabel dari semua database** — saat mengetik nama tabel di tab SQL, daftar saran mencari di semua database yang bisa diakses, lengkap dengan jumlah baris. Tabel bernama sama di beberapa database (mis. `d_account` di NayagaOMS_BB dan NayagaOMS_Dev) muncul sekali per database dengan label nama database-nya; memilih tabel dari database lain langsung memindah target ke sana. Tab / ⏎ memilih, ↑↓ pindah, Esc menutup (macOS, Windows & Linux)
- **✨ Halaman Tentang baru + Keluarga Djie** — kartu besar dengan logo bercahaya, versi, dan tombol pembaruan/GitHub/website, plus kartu semua aplikasi Djie: Djie Shell, Djie Clean, Djie Cast, dan Djie CMS Pro (macOS, Windows & Linux)
- **🔑 Buat SSH key langsung dari New Host** — pilih **Buat / impor SSH key…** di editor host untuk generate key Ed25519 atau impor key yang sudah ada tanpa menutup editor; tombol **Kembali ke host** kembali ke form dan semua yang sudah diketik tetap ada. Key baru langsung terpilih dan public key-nya disalin ke clipboard (macOS, Windows & Linux)
- **🐧 Linux setara macOS & Windows** — app Linux kini punya semua halaman yang sama: Dashboard semua server (notifikasi server mati/CPU-RAM-disk penuh), Info Server, Kelola Server (proses, service systemd, cron, log), SFTP dua panel + editor file remote, Database (23 jenis, lewat tunnel SSH, backup & restore), Docker (lokal atau lewat SSH, kolom rapi, Compose), split & broadcast, jalankan perintah di banyak server, Port Forwarding, Known Hosts, Logs, Tim, sync vault lewat Google Drive, autocomplete + isi password sudo, impor host dari PuTTY/WinSCP/MobaXterm/ssh config/CSV, menu berkategori, buka otomatis dengan kunci di keyring (Secret Service) + kunci otomatis, tema Tenang/Aurora, Donasi, dan riwayat versi (Linux)
- **⚙️ Halaman Pengaturan di Linux** — tombol roda gigi di sidebar atau Ctrl+, menggantikan menu Tampilan: gaya tema dengan pratinjau, mode terang/gelap/sistem, bahasa, tema terminal bawaan (Otomatis + semua tema), ukuran font terminal (Ctrl+0 kembali ke ukuran ini, Ctrl+= / Ctrl+− untuk zoom), autocomplete & riwayat perintah, kunci otomatis, dan pembaruan. Perubahan langsung berlaku di tab terminal yang terbuka (Linux)
- **✨ Tema Elegan di Linux** — arang hangat, aksen emas sampanye, judul serif; disimpan bersama pilihan Tenang/Aurora (Linux)
- **🖥️ Server Lokal di Linux** — Nginx + PHP, MySQL, PostgreSQL, dan MongoDB diunduh sekali (binari portabel x86_64 & aarch64) lalu dinyalakan/dihentikan dari app; Apache memakai paket distro (`apache2` / `httpd`) bila terpasang; buka di browser, buka di Database, log, ganti port & folder proyek (core & Linux)
- **👤 Halaman Akun di Linux** — akun Google, status sync Drive, isi vault, tautan ke Pengaturan, keluar, atau keluar & hapus data dari komputer ini (Linux)
- **🔔 Pembaruan otomatis di Linux** — pemberitahuan saat versi baru ada di GitHub Releases; bila app berjalan sebagai AppImage, **Unduh & pasang** mengambil AppImage sesuai arsitektur (x86_64/aarch64), menggantikan file yang sedang berjalan, lalu menawarkan mulai ulang; selain itu membuka halaman unduhan (Linux)
- **Ikon prompt Oh My Posh / Starship di Linux** — Symbols Nerd Font ikut dibawa sebagai cadangan di terminal, sama seperti Mac & Windows (Linux)

### Diperbaiki
- **Menu Docker tidak lagi blank saat Docker belum jalan** — sebelumnya seluruh jendela kosong kalau Docker Desktop/OrbStack belum dijalankan, dan baru normal setelah aplikasi di-restart. Sekarang halaman Docker menampilkan "Docker belum berjalan" dengan tombol Coba lagi, dan tersambung sendiri begitu Docker siap. Dilaporkan oleh [@PurwadiPw](https://github.com/PurwadiPw) ([#3](https://github.com/masadjie/djie-shell/issues/3)) (macOS)
- **Server Lokal: PostgreSQL berhenti seketika** — Stop kini memakai "fast shutdown" sehingga tidak menunggu 30 detik saat tab Database masih tersambung (core: macOS & Linux)

## [0.5.4] — 2026-12-03

### Baru
- **⚙️ Halaman Pengaturan** — tombol roda gigi di sidebar (atau ⌘, / Ctrl+,) membuka satu halaman berisi semua pengaturan: gaya tema, mode terang/gelap, bahasa, **tema terminal bawaan** untuk semua host, **ukuran font terminal**, autocomplete & riwayat perintah, Touch ID / Windows Hello, kunci otomatis, dan pembaruan (macOS & Windows)
- **✨ Tema ketiga: Elegan** — arang hangat dengan aksen emas sampanye dan judul serif, di samping Tenang dan Aurora; pilih di Pengaturan → Gaya tema (macOS & Windows)
- **🎨 Tema baru "Tenang" + switch tema** — tampilan baru yang polos dan rapi ala app native (latar netral tanpa gradien bergerak, ikon menu garis satu warna, tombol rata, kartu tanpa glow) jadi bawaan; tema lama tetap ada sebagai **Aurora** di menu Tampilan → Gaya tema (macOS & Windows)
- **🔓 Buka otomatis** — app langsung terbuka tanpa master password; kunci vault disimpan di Keychain macOS / Credential Manager Windows. Pengaturan **Kunci otomatis** di Akun: tidak pernah, setelah 15 menit tidak dipakai, saat komputer tidur/layar dikunci, atau setiap app dibuka (macOS & Windows)
- **Windows: update otomatis** — tombol **Update sekarang** di pemberitahuan versi baru dan halaman Tentang mengunduh installer yang cocok (dengan progres), memasangnya, lalu membuka Djie Shell lagi ([#1](https://github.com/masadjie/djie-shell/issues/1))
- **Windows: copy-paste ala PuTTY di terminal** — blok teks langsung tersalin; klik kanan menyalin bila ada blokan, menempel bila tidak; **Shift + klik kanan** membuka menu, tempat mode ini bisa dimatikan ([#2](https://github.com/masadjie/djie-shell/issues/2))
- **📜 Riwayat versi di Tentang** — halaman Tentang menampilkan semua rilis sejak 0.1.0 (baru, diubah, diperbaiki) sesuai bahasa app; rilis terbaru terbuka dan versi yang sedang dipakai ditandai (macOS & Windows)
- **Impor CSV gaya Termius** — impor CSV kini mengenali kolom `Hostname/IP`, `Groups` (subgrup `Induk > Anak`), `Tags`, `Password`, dan `Protocol` (sesi Telnet/serial dilewati); tag dan password ikut tersimpan. Termius sendiri belum punya fitur ekspor host, jadi ini berlaku untuk CSV yang disiapkan untuk Termius atau dibuat manual (core)

### Diubah
- **Menu berkategori** — sidebar dikelompokkan: Utama, Server, File & Data, Akses & Jaringan, Alat, Komunitas; judul kategori bisa diklik untuk melipat grup (macOS & Windows)
- **Docker lebih rapi** — daftar container berkolom lurus (Nama · Status · Port · CPU · Memori) dengan judul kolom, status singkat berwarna ("Aktif 4 hari", "Berhenti (0)"), memori per container, dan total CPU per proyek Compose (macOS & Windows)
- **❤️ Donasi lewat Saweria** — halaman Donasi (macOS & Windows), website, dan tombol Sponsor di GitHub kini mengarah ke [saweria.co/adjiedotapk](https://saweria.co/adjiedotapk): bayar lewat QRIS, GoPay, OVO, DANA, atau LinkAja tanpa perlu kirim bukti transfer; QR code menggantikan QRIS lama

### Diperbaiki
- **Windows: tombol update mengunduh installer yang benar** — sebelumnya pemberitahuan versi baru selalu mengunduh installer ARM64 walau PC-nya x64 ([#1](https://github.com/masadjie/djie-shell/issues/1)); kini dipilih sesuai arsitektur Windows
- **Tailscale SSH** — Dashboard, Info Server, Kelola Server, SFTP, Docker, database lewat SSH, dan tunnel kini bisa masuk ke server yang memakai Tailscale SSH (login lewat identitas tailnet tanpa password/key). Sebelumnya muncul "server menolak login" padahal terminal bisa connect; SSH bawaan app kini mencoba metode `none` lebih dulu, sama seperti OpenSSH (core, macOS, Windows, Linux & iOS)
- **Docker: tombol Start/Stop/Restart container berfungsi lagi** — di macOS klik tombol di baris container tidak sampai karena tertutup klik baris; kini tombol selalu terlihat samar (jelas saat disorot) dan bisa diklik di macOS & Windows. Saat panel detail terbuka, kolom Port/CPU/Memori disembunyikan supaya nama container tidak terpotong

## [0.5.3] — 2026-12-01

### Baru
- **📥 Impor host dari aplikasi lain** — tombol Impor di halaman Hosts memindahkan sesi sekaligus dari **PuTTY**, **WinSCP**, **MobaXterm**, **`~/.ssh/config`**, atau **CSV**, tanpa mengisi satu per satu. Di Windows, sesi PuTTY & WinSCP (registry) dan `WinSCP.ini` / `MobaXterm.ini` ditemukan otomatis; di macOS pilih file ekspornya (`.reg`, `.ini`, `.mxtsessions`). Ada pratinjau sebelum menyimpan: folder jadi grup, host yang sudah ada dilewati, sesi non-SSH (RDP, FTP, Telnet, …) diabaikan. Private key OpenSSH dan `.ppk` tanpa passphrase ikut masuk Keychain, password tersimpan WinSCP ikut diimpor (kecuali WinSCP memakai master password), dan ProxyJump di ssh config jadi jump host (core, macOS & Windows)

## [0.5.2] — 2026-11-26

### Baru
- **🔑 Isi password sudo dari host tersimpan** — saat terminal SSH menampilkan prompt `[sudo] password for <user>:` (atau `Password:` setelah perintah `sudo`), muncul tawaran mengisi password tersimpan host itu: **Tab** atau klik untuk mengisi, **Esc** untuk menutup. Hanya muncul jika user di prompt sama dengan user host dan password-nya tersimpan; tidak pernah mengisi otomatis, tidak ikut broadcast atau riwayat, dan tidak ditawarkan untuk `su` (password root) maupun login SSH ke server lain (macOS & Windows)

## [0.5.1] — 2026-11-23

Rilis perbaikan untuk v0.5.

### Diperbaiki
- Terminal: ikon prompt Oh My Posh / Starship / Powerlevel (folder, OS, git, panah powerline) tidak lagi tampil sebagai kotak □. Djie Shell kini membawa font ikon [Symbols Nerd Font](https://www.nerdfonts.com/) sebagai cadangan, tanpa perlu instal font apa pun; huruf biasa tetap memakai font terminal (macOS & Windows)
- Tim: admin tidak lagi berubah jadi anggota "menunggu admin" saat vault yang sama dipakai ganti akun Google lalu disinkron. Tim yang telanjur begitu dipulihkan saat sinkron jika kunci adminnya masih ada di vault; jika tidak, app menjelaskan masalahnya (core, tampilan macOS & Windows)
- Tim (macOS): keterangan waktu sinkron ikut bahasa app
- Broadcast terminal tidak lagi meneruskan balasan otomatis terminal (mis. laporan posisi kursor `ESC[10;10R`) ke panel lain — sebelumnya bisa muncul teks aneh seperti `;10R` di server lain (macOS & Windows)

## [0.5.0] — 2026-11-21

Rilis terbesar sejauh ini: Dashboard semua server, Kelola Server, backup database, Docker, split & broadcast, dan versi Linux (beta).

### Baru
- **🌐 Dwibahasa: Indonesia & English** di Mac, Windows, dan Linux — ikut bahasa sistem, atau pilih di menu Tampilan / halaman Tentang / Akun ("Bahasa / Language"). Pesan error dari server & core ikut diterjemahkan. Kamus bersama di `i18n/`

### Baru
- **🐧 Linux (beta)** — app Linux pertama (GTK4 + libadwaita + terminal VTE) di atas core Rust yang sama: vault terenkripsi, daftar & editor host (password / SSH key / agent, jump host, proxy), tab terminal SSH & lokal, Keychain, dan Snippets. Skrip build AppImage & Flatpak dasar di `scripts/`. SFTP, Database, Docker, Dashboard, Tim, dan sync Google menyusul
- **📊 Dashboard semua server** — menu baru paling atas di sidebar
  - Kartu per server: CPU dengan grafik kecil, RAM, disk, load, uptime, kecepatan jaringan — diperbarui tiap 5 detik, tanpa agen (cukup SSH)
  - Ringkasan: server online, yang perlu perhatian, CPU rata-rata, total RAM terpakai
  - Peringatan oranye di atas 75% dan merah di atas 90%; server offline ditandai dan dicoba ulang otomatis tiap 20 detik
  - Filter *Semua · Perlu perhatian · Offline* dan pencarian (nama, OS, grup)
  - Pilih 2–4 server → **Split & broadcast** dalam satu klik; atau buka terminal / SFTP langsung dari kartu
- **🔔 Notifikasi server** — tombol *Notifikasi* di Dashboard: tetap memantau di latar belakang dan memberi notifikasi desktop (macOS & Windows) saat server mati, pulih lagi, atau CPU/RAM/disk melewati 90%; klik notifikasi membuka Dashboard
- **▶️ Jalankan perintah di banyak server** — satu perintah ke banyak server sekaligus (8 paralel)
  - Hasil per server: sukses/gagal, exit code, output (stdout + stderr), durasi; yang gagal otomatis terbuka
  - Pilih server (semua / hanya online), ambil dari Snippet, atur batas waktu (30 detik – 30 menit)
  - *Ulangi yang gagal* dan *Salin semua* output
- **🛠️ Kelola Server** — menu baru: pilih server, lalu
  - **Proses** ala htop: urut CPU/memori/PID, cari, hentikan (SIGTERM) atau kill -9
  - **Service systemd**: start, stop, restart, reload, aktif/nonaktif saat boot, status lengkap, langsung ke log-nya (konfirmasi saat menghentikan SSH)
  - **Cron**: daftar jadwal dengan penjelasan bahasa biasa (“Tiap Senin–Jumat pukul 08.00”), tambah/ubah dengan preset, aktif/nonaktif, hapus
  - **Log**: journalctl per service & level, file log umum (nginx, syslog, auth, …), saring, mode ikuti
  - Aksi yang butuh root memakai `sudo -n` otomatis; user tanpa sudo mendapat penjelasan yang jelas
- **💾 Backup & restore database** — tombol backup di tiap koneksi MySQL, MariaDB, PostgreSQL, MongoDB, SQLite
  - Lewat host SSH: `mysqldump` / `pg_dump` / `mongodump` dijalankan di server, hasilnya dialirkan & dikompres di komputer ini (tanpa memasang apa pun)
  - Koneksi langsung: memakai alat di komputer ini (PATH, Homebrew, MAMP, komponen Server Lokal)
  - Jadwal harian / mingguan pada jam pilihan, simpan N backup terakhir, opsional unggah ke Google Drive; notifikasi bila backup terjadwal gagal
  - Restore dari daftar backup dengan konfirmasi; progres & tombol batal
- **🐳 Docker** — kelola Docker di komputer ini atau di server mana pun lewat SSH, tanpa expose port Docker
  - Container dikelompokkan per proyek Compose: start, stop, restart, pause, hapus
  - CPU & RAM live tiap container, log yang ikut berjalan (300 – 5.000 baris)
  - Satu klik buka shell di dalam container (tab SSH, atau terminal lokal)
  - Proyek Compose: up, restart, stop, down; daftar & hapus image
  - Mendukung Docker Desktop, OrbStack, Rancher, Colima; di server otomatis mencoba `sudo -n` bila user belum di grup `docker`
  - Tampilan gaya OrbStack: sidebar Container · Volume · Image · Network, proyek Compose yang bisa dilipat, tombol yang muncul saat disorot
  - Panel detail container: CPU & RAM, port yang bisa dibuka di browser, perintah, restart policy, health, IP & network, mount, environment (tersamar)
  - Daftar & hapus volume, daftar network
- **🪟 Split & broadcast terminal**
  - Bagi layar jadi 2–4 terminal berdampingan (2 kolom, 3 kolom, 2×2): duplikat tab (⌘D / Ctrl+Shift+D), gabung tab yang sudah terbuka, atau buka host baru
  - **Broadcast** (⇧⌘B / Ctrl+Shift+B): ketik sekali, dikirim ke semua panel split — panel bertanda oranye
  - Klik panel untuk memfokuskannya; keluarkan panel dari split tanpa menutup tab

## [0.4.0] — 2026-11-20

Tiga fitur besar: server lokal ala MAMP, berbagi host ke tim, dan edit file langsung di server. 🎬 [Video pengenalan](https://masadjie.github.io/djie-shell/#video)

### Baru
- **🧱 Server Lokal** — jalankan web server & database di komputer sendiri, seperti MAMP / XAMPP
  - **Apache atau Nginx + PHP 8.4** dengan port & folder proyek yang bisa diatur, tombol *Buka di browser*
  - **MySQL 8.4, PostgreSQL 17, MongoDB 8** — Start/Stop per database, tombol *Buka di Database*
  - Komponen diunduh otomatis saat pertama dipakai, lengkap dengan progress & tombol batal; Apache bawaan macOS dipakai langsung
  - Hanya mendengarkan di `127.0.0.1`; semua layanan berhenti saat app ditutup, proses sisa dibersihkan saat app dibuka lagi
  - Windows: tombol pasang Microsoft Visual C++ Runtime bila belum ada
- **👥 Tim** — admin membagikan host ke rekan kerja lewat email
  - Buat tim, pilih host yang dibagikan, undang email langsung dari app (Google mengirim email undangan)
  - Rekan bergabung lewat **Tim → Gabung tim** dan halaman [Gabung tim](https://masadjie.github.io/djie-shell/team.html); host tim muncul di daftar Hosts (read-only) lengkap dengan password & SSH key
  - Terenkripsi end-to-end di Google Drive admin: kunci tim dibungkus per anggota (X25519), isi tim ditandatangani admin (Ed25519)
  - Perubahan host oleh admin otomatis terkirim; anggota dikeluarkan → izin Drive dicabut dan kunci tim diganti
- **📝 SFTP: edit & buka dengan app lain**
  - **Editor bawaan**: klik dua kali file teks di server — nomor baris, cari, simpan ⌘S / Ctrl+S, peringatan bila file diubah orang lain, line ending CRLF/LF dijaga
  - **Buka dengan** VS Code, Sublime, Notepad++, Preview, atau app lain — setiap kali disimpan, file otomatis di-upload ke server

### Diubah
- Login Google kini juga meminta izin `drive.file` (hanya file yang dibuat/dipilih lewat Djie Shell) untuk fitur Tim — pengguna lama cukup klik **Izinkan akses Google Drive** di halaman Tim
- Kebijakan privasi diperbarui untuk izin baru tersebut
- Website: bagian Server Lokal, Tim, editor SFTP, dan pilihan video *Baru di v0.4* / *Tur lengkap*

### Diperbaiki
- Windows: editor SFTP sempat hanya menampilkan baris pertama file

## [0.3.0] — 2026-11-20

### Baru
- **📊 Info server** — klik *Info server* di tab SSH yang aktif (⇧⌘I / Ctrl+Shift+I)
  - Spesifikasi: OS & versi, kernel, CPU (model, arsitektur, jumlah core), uptime, load
  - **Grafik live** CPU, RAM, dan kecepatan jaringan, diperbarui tiap 3 detik
  - Pemakaian RAM, swap, dan tiap partisi storage
  - Server Linux (Ubuntu, Debian, CentOS, Alpine, …) & macOS, lewat SSH — ikut key & proxy host, tanpa install apa pun di server
- Video promo dengan narasi dan caption, plus versi 9:16 untuk Reels / TikTok / Shorts

### Diubah
- Build Windows dikunci ke .NET 9 SDK agar stabil di CI

## [0.2.0] — 2026-11-20

### Baru
- **🪟 Versi Windows** (WinUI 3) dengan semua fitur versi Mac; installer `Setup.exe` per user tanpa hak admin (x64 & ARM64)
- **🌐 Proxy SOCKS5 / HTTP** per host, lengkap dengan login — dipakai terminal, SFTP, port forwarding, dan tunnel database
- **🗄️ Database ala phpMyAdmin**: pohon database & tabel, ringkasan tabel, paging, struktur, tab **Cari** per kolom (`=`, `LIKE %…%`, `IN`, `BETWEEN`, `IS NULL`, …), cari cepat di semua kolom, daftar tabel bisa ditampilkan/disembunyikan
- **⌨️ Terminal lokal**: zsh di Mac, PowerShell / CMD / WSL di Windows (⇧⌘T / Ctrl+Shift+T)
- **Autocomplete** perintah di terminal dari riwayat host, snippet, dan perintah umum
- SSH agent di Windows: OpenSSH agent & Pageant
- Website: download langsung DMG / EXE, bagian database, proxy, dan terminal lokal

### Diperbaiki
- Windows: tampilan buram di layar skala tinggi
- Pesan error yang lebih jelas di macOS

## [0.1.0] — 2026-11-20

Rilis pertama (macOS).

### Baru
- Vault terenkripsi (Argon2id + XChaCha20-Poly1305) dengan master password dan **Touch ID**
- **Hosts** dalam grid atau list, grup, tag, warna kartu, connect banyak host sekaligus
- Terminal SSH (password, SSH key, agent), jump host, agent forwarding, startup snippet, env var, 7 tema terminal
- **SFTP** dua panel dengan drag & drop, progress, chmod
- **Keychain** SSH key (buat Ed25519 / impor), **Port forwarding** local/remote/SOCKS, **Snippets**, **Known Hosts**, **Logs**
- Klien database (MySQL, PostgreSQL, SQL Server, SQLite, Redis, MongoDB, ClickHouse, …)
- **Sync Google Drive** (folder tersembunyi `drive.appdata`), halaman Akun, mode gelap & terang
- Website dengan kebijakan privasi & ketentuan

[Unreleased]: https://github.com/masadjie/djie-shell/compare/v0.5.3...main
[0.5.3]: https://github.com/masadjie/djie-shell/releases/tag/v0.5.3
[0.5.2]: https://github.com/masadjie/djie-shell/releases/tag/v0.5.2
[0.5.1]: https://github.com/masadjie/djie-shell/releases/tag/v0.5.1
[0.5.0]: https://github.com/masadjie/djie-shell/releases/tag/v0.5.0
[0.4.0]: https://github.com/masadjie/djie-shell/releases/tag/v0.4.0
[0.3.0]: https://github.com/masadjie/djie-shell/releases/tag/v0.3.0
[0.2.0]: https://github.com/masadjie/djie-shell/releases/tag/v0.2.0
[0.1.0]: https://github.com/masadjie/djie-shell/tree/v0.1.0

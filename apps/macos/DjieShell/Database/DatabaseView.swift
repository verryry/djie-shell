import AppKit
import SwiftUI
import UniformTypeIdentifiers

struct DatabaseView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ZStack {
            if let ws = model.dbWorkspace {
                DbWorkspaceView(ws: ws)
                    .transition(.opacity.combined(with: .move(edge: .trailing)))
            } else {
                DbConnectionList()
                    .transition(.opacity.combined(with: .move(edge: .leading)))
            }
        }
        .animation(.djie, value: model.dbWorkspace?.id)
    }
}

// MARK: - Daftar koneksi

struct DbConnectionList: View {
    @Environment(AppModel.self) private var model
    @AppStorage(PrivacyKeys.hideAddresses) private var hideAddresses = true
    @State private var editing: DbConnection?
    @State private var picking = false
    @State private var backingUp: DbConnection?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                PageHeader(title: "Database", subtitle: L("PostgreSQL, MySQL, MariaDB, SQL Server, SQLite, Redis, MongoDB, ClickHouse & lainnya")) {
                    Button { picking = true } label: { Label(L("Koneksi Baru"), systemImage: "plus") }
                        .buttonStyle(PrimaryButtonStyle())
                }
                if model.databases.isEmpty {
                    EmptyState(icon: "cylinder.split.1x2", title: L("Belum ada koneksi database"),
                               text: L("Sambungkan langsung, atau lewat tunnel SSH ke database yang hanya bisa diakses dari dalam server."))
                    EngineGrid { p in editing = .blank(p) }
                } else {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 260), spacing: 14)], spacing: 14) {
                        ForEach(Array(model.databases.enumerated()), id: \.element.id) { i, db in
                            DbCard(db: db, hidden: hideAddresses, onEdit: { editing = db }, onBackup: { backingUp = db })
                                .staggerIn(i, base: 0)
                        }
                    }
                }
            }
            .padding(28)
        }
        .sheet(isPresented: $picking) {
            VStack(alignment: .leading, spacing: 14) {
                Text(L("Pilih database")).font(.title3.bold())
                EngineGrid { p in picking = false; DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { editing = .blank(p) } }
                HStack { Spacer(); Button(L("Batal")) { picking = false }.buttonStyle(SecondaryButtonStyle()) }
            }
            .padding(24)
            .frame(width: 640)
        }
        .sheet(item: $editing) { DbEditor(original: $0) }
        .sheet(item: $backingUp) { BackupSheet(db: $0) }
        .onAppear { if let d = model.demoBackup { backingUp = d; model.demoBackup = nil } }
    }
}

/// Logo engine: kotak warna dengan singkatan.
struct EngineBadge: View {
    let preset: DbPreset
    var size: CGFloat = 40
    var body: some View {
        Text(preset.abbr)
            .font(.system(size: size * 0.36, weight: .heavy, design: .rounded))
            .foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(Color(hex: preset.color).gradient, in: RoundedRectangle(cornerRadius: size * 0.26, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: size * 0.26, style: .continuous).strokeBorder(.white.opacity(0.2)))
            .shadow(color: Color(hex: preset.color).opacity(0.35), radius: 6, y: 2)
    }
}

struct EngineGrid: View {
    var onPick: (DbPreset) -> Void
    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), spacing: 10)], spacing: 10) {
            ForEach(Array(DbPreset.all.enumerated()), id: \.element.id) { i, p in
                Button { onPick(p) } label: {
                    VStack(spacing: 8) {
                        EngineBadge(preset: p, size: 38)
                        Text(p.name).font(.system(size: 12, weight: .semibold)).lineLimit(1)
                        Text(p.hint).font(.system(size: 10)).foregroundStyle(.secondary).lineLimit(1)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 12)
                }
                .buttonStyle(EngineTileStyle())
                .staggerIn(i, base: 0)
            }
        }
    }
}

private struct EngineTileStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { Tile(configuration: configuration) }
    private struct Tile: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                .background(hover ? Theme.cardHover : Theme.card, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(hover ? Theme.accent.opacity(0.5) : Theme.cardStroke))
                .scaleEffect(configuration.isPressed ? 0.96 : hover ? 1.02 : 1)
                .animation(.djieSnappy, value: hover)
                .animation(.djieSnappy, value: configuration.isPressed)
                .onHover { hover = $0 }
        }
    }
}

struct DbCard: View {
    @Environment(AppModel.self) private var model
    let db: DbConnection
    let hidden: Bool
    var onEdit: () -> Void
    var onBackup: () -> Void = {}
    @State private var confirmingDelete = false

    private var preset: DbPreset { DbPreset.find(db) }
    private var address: String {
        if db.engine == .sqlite { return (db.filePath as NSString).abbreviatingWithTildeInPath }
        return hidden ? "\(db.username.isEmpty ? "" : db.username + "@")••••••••" : "\(db.host):\(db.port)"
    }

    var body: some View {
        HoverCard {
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .top) {
                    EngineBadge(preset: preset, size: 42)
                    Spacer()
                    if backupSupported(engine: db.engine) {
                        let job = model.backups.jobs[db.id]
                        let sched = model.backups.schedule(db.id)
                        if job != nil {
                            ProgressView().controlSize(.small).frame(width: 28, height: 28).help(L("Backup berjalan…"))
                        } else {
                            IconButton(symbol: sched.frequency != .off ? "clock.badge.checkmark" : "externaldrive.badge.timemachine",
                                       help: sched.frequency != .off ? L("Backup terjadwal · {}", sched.frequency.title.lowercased()) : L("Backup & restore"),
                                       tint: sched.lastError != nil ? Color(hex: "#F0616D") : sched.frequency != .off ? Theme.accent : .primary, action: onBackup)
                        }
                    }
                    IconButton(symbol: "pencil", help: L("Edit"), action: onEdit)
                    IconButton(symbol: "trash", help: L("Hapus"), tint: .red) { confirmingDelete = true }
                        .confirmDelete($confirmingDelete, title: L("Hapus koneksi “{}”?", db.title),
                                       message: L("Koneksi ini dihapus dari Djie Shell. Database di server dan file backup tidak ikut terhapus.")) { model.delete(db) }
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(db.title).font(.system(size: 15, weight: .semibold)).lineLimit(1)
                    Text(address).font(.system(size: 11.5, design: .monospaced)).foregroundStyle(.secondary).lineLimit(1)
                }
                HStack(spacing: 6) {
                    Badge(text: preset.name.uppercased(), color: Color(hex: preset.color)).fixedSize()
                    if db.sshHostId != nil {
                        Badge(text: "SSH", color: Theme.accent).fixedSize()
                    }
                    if !db.database.isEmpty { Badge(text: db.database.uppercased(), color: .gray).lineLimit(1) }
                    Spacer(minLength: 0)
                }
                Button { Task { await model.openDatabase(db) } } label: {
                    Label(L("Buka"), systemImage: "bolt.fill").frame(maxWidth: .infinity)
                }
                .buttonStyle(PrimaryButtonStyle(wide: true))
            }
        }
        .onTapGesture(count: 2) { Task { await model.openDatabase(db) } }
    }
}

// MARK: - Form koneksi

struct DbEditor: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let original: DbConnection
    @State private var c: DbConnection
    @State private var testing = false
    @State private var testResult: String?
    @State private var testOK = false

    init(original: DbConnection) {
        self.original = original
        _c = State(initialValue: original)
    }

    private var preset: DbPreset { DbPreset.find(c) }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                EngineBadge(preset: preset, size: 40)
                VStack(alignment: .leading, spacing: 1) {
                    Text(original.id.isEmpty ? L("Koneksi {}", preset.name) : L("Edit koneksi")).font(.title3.bold())
                    Text(preset.hint).font(.caption).foregroundStyle(.secondary)
                }
            }
            TextField(L("Nama (mis. DB produksi)"), text: $c.label).djieField()

            if c.engine == .sqlite {
                HStack {
                    TextField(L("Path file .sqlite / .db"), text: $c.filePath).djieField()
                    Button(L("Pilih…")) { pickFile() }.buttonStyle(SecondaryButtonStyle())
                }
            } else {
                HStack(spacing: 8) {
                    TextField(c.engine == .mongodb ? L("Host atau URI mongodb+srv://…") : L("Host"), text: $c.host).djieField()
                    TextField(L("Port"), value: $c.port, format: .number.grouping(.never)).djieField().frame(width: 90)
                }
                HStack(spacing: 8) {
                    TextField(c.engine == .redis ? L("Username (opsional)") : L("Username"), text: $c.username).djieField()
                    SecureField(L("Password"), text: Binding(get: { c.password ?? "" }, set: { c.password = $0.isEmpty ? nil : $0 })).djieField()
                }
                TextField(c.engine == .redis ? L("Nomor database (0–15)") : L("Database (opsional)"), text: $c.database).djieField()
                Toggle(c.engine == .postgres ? L("Wajibkan SSL/TLS") : L("Pakai SSL/TLS"), isOn: $c.tls).toggleStyle(.switch).tint(Theme.accent)

                VStack(alignment: .leading, spacing: 6) {
                    Text(L("Tunnel SSH")).font(.system(size: 12, weight: .semibold))
                    Picker("", selection: $c.sshHostId) {
                        Text(L("Tanpa tunnel — koneksi langsung")).tag(String?.none)
                        ForEach(model.hosts) { h in Text(L("Lewat {}", h.title)).tag(Optional(h.id)) }
                    }
                    .labelsHidden()
                    if c.sshHostId != nil {
                        Text(L("Host & port di atas dilihat dari sisi server SSH, biasanya 127.0.0.1."))
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                .padding(12)
                .background(Theme.field, in: RoundedRectangle(cornerRadius: 10))
            }

            if let testResult {
                Label(testResult, systemImage: testOK ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    .font(.callout)
                    .foregroundStyle(testOK ? Color(hex: "#4ADE80") : .orange)
                    .lineLimit(3)
                    .transition(.opacity.combined(with: .move(edge: .top)))
            }

            HStack {
                Button {
                    Task { await test() }
                } label: {
                    HStack(spacing: 6) {
                        if testing { ProgressView().controlSize(.small) } else { Image(systemName: "bolt.horizontal") }
                        Text(L("Tes koneksi"))
                    }
                }
                .buttonStyle(SecondaryButtonStyle())
                .disabled(testing)
                Spacer()
                Button(L("Batal")) { dismiss() }.buttonStyle(SecondaryButtonStyle()).keyboardShortcut(.cancelAction)
                Button(L("Simpan")) { save(open: false) }.buttonStyle(SecondaryButtonStyle())
                Button { save(open: true) } label: { Label(L("Simpan & Buka"), systemImage: "bolt.fill") }
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(24)
        .frame(width: 520)
        .animation(.djie, value: testResult)
        .animation(.djie, value: c.sshHostId)
    }

    private func save(open: Bool) {
        var x = c
        if x.label.isEmpty { x.label = x.title }
        model.save(x)
        dismiss()
        if open, let saved = model.databases.first(where: { $0.label == x.label && $0.engine == x.engine }) {
            Task { await model.openDatabase(saved) }
        }
    }

    private func test() async {
        testing = true
        defer { testing = false }
        do {
            let s = try await DbSession.connect(conn: c, ssh: model.sshTarget(forId: c.sshHostId))
            let n = (try? await s.tables().count) ?? 0
            testOK = true
            testResult = L("Berhasil tersambung — {} tabel/koleksi/key ditemukan", n)
        } catch {
            testOK = false
            testResult = error.djieMessage
        }
    }

    private func pickFile() {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        if panel.runModal() == .OK, let url = panel.url {
            c.filePath = url.path
            if c.label.isEmpty { c.label = url.deletingPathExtension().lastPathComponent }
        }
    }
}

// MARK: - Workspace (ala phpMyAdmin)

struct DbWorkspaceView: View {
    @Environment(AppModel.self) private var model
    @Bindable var ws: DbWorkspace
    /// Daftar database & tabel di kiri bisa disembunyikan (diingat antar sesi).
    @AppStorage("db.showTree") private var showTree = true
    /// Database yang ditampilkan di konfirmasi query ubah data (nil = tidak ada konfirmasi).
    @State private var confirmWriteDb: String?
    @State private var adviceTask: Task<Void, Never>?
    @State private var completionIndex = 0
    /// Kata yang saran-nya ditutup (Esc) atau baru dipilih: jangan tampilkan lagi untuk kata itu.
    @State private var dismissedWord = ""

    private var preset: DbPreset { DbPreset.find(ws.conn) }

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            switch ws.status {
            case .connecting:
                VStack(spacing: 14) {
                    EngineBadge(preset: preset, size: 56).symbolEffect(.pulse)
                    ProgressView().controlSize(.small)
                    Text(L("Menyambung ke {}…", ws.conn.title)).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            case .failed(let msg):
                VStack(spacing: 12) {
                    Image(systemName: "bolt.horizontal.circle").font(.system(size: 40)).foregroundStyle(.orange)
                    Text(L("Gagal tersambung")).font(.title3.bold())
                    Text(msg).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 480).textSelection(.enabled)
                    HStack {
                        Button(L("Coba lagi")) { Task { await ws.connect(ssh: model.sshTarget(forId: ws.conn.sshHostId)) } }
                            .buttonStyle(PrimaryButtonStyle())
                        Button(L("Kembali")) { model.dbWorkspace = nil }.buttonStyle(SecondaryButtonStyle())
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            case .ready:
                HSplitView {
                    if showTree {
                        DbTree(ws: ws).frame(minWidth: 220, idealWidth: 270, maxWidth: 420)
                            .transition(.move(edge: .leading).combined(with: .opacity))
                    }
                    VStack(spacing: 0) {
                        breadcrumb
                        tabBar
                        Divider()
                        content
                    }
                    .frame(minWidth: 460)
                    .background(Theme.bg)
                }
            }
        }
        .animation(.djie, value: ws.status)
        .animation(.djie, value: showTree)
    }

    // MARK: Header & navigasi

    private var header: some View {
        HStack(spacing: 12) {
            IconButton(symbol: "chevron.left", help: L("Kembali ke daftar koneksi")) { model.dbWorkspace = nil }
            if ws.status == .ready {
                IconButton(symbol: showTree ? "sidebar.left" : "sidebar.squares.left",
                           help: showTree ? L("Sembunyikan daftar tabel (⌥⌘S)") : L("Tampilkan daftar tabel (⌥⌘S)")) { showTree.toggle() }
                    .keyboardShortcut("s", modifiers: [.command, .option])
            }
            EngineBadge(preset: preset, size: 30)
            VStack(alignment: .leading, spacing: 1) {
                Text(ws.conn.title).font(.system(size: 15, weight: .semibold))
                HStack(spacing: 6) {
                    Text(preset.name).font(.caption).foregroundStyle(.secondary)
                    if ws.conn.sshHostId != nil { Badge(text: L("SSH TUNNEL"), color: Theme.accent) }
                    if ws.status == .ready { PulseDot(color: Color(hex: "#4ADE80")) }
                }
            }
            Spacer()
            if ws.status == .ready {
                IconButton(symbol: "arrow.clockwise", help: L("Muat ulang")) { Task { await ws.refresh() } }
            }
        }
        .padding(.horizontal, 18).padding(.vertical, 12)
    }

    private var breadcrumb: some View {
        HStack(spacing: 6) {
            Button { withAnimation(.djie) { ws.selectedDb = nil; ws.selectedTable = nil; ws.tab = .overview } } label: {
                Label(L("Server"), systemImage: "server.rack")
            }
            .buttonStyle(.plain)
            if let db = ws.selectedDb {
                Image(systemName: "chevron.right").font(.system(size: 9, weight: .bold)).foregroundStyle(.tertiary)
                Button { Task { await ws.selectDatabase(db) } } label: { Label(db, systemImage: "cylinder") }
                    .buttonStyle(.plain)
            }
            if let t = ws.selectedTable {
                Image(systemName: "chevron.right").font(.system(size: 9, weight: .bold)).foregroundStyle(.tertiary)
                Label(t.name, systemImage: t.isView ? "eye" : "tablecells").foregroundStyle(.primary)
                    .transition(.opacity.combined(with: .move(edge: .leading)))
            }
            Spacer()
        }
        .font(.system(size: 12, weight: .medium))
        .foregroundStyle(.secondary)
        .padding(.horizontal, 16).padding(.top, 12).padding(.bottom, 6)
        .animation(.djie, value: ws.selectedTable?.name)
    }

    private var tabBar: some View {
        HStack(spacing: 4) {
            ForEach(ws.availableTabs) { t in
                Button {
                    withAnimation(.djieSnappy) { ws.tab = t }
                    Task { await ws.loadTab() }
                } label: {
                    Label(t.title, systemImage: t.icon)
                        .font(.system(size: 12.5, weight: ws.tab == t ? .semibold : .regular))
                        .padding(.horizontal, 12).padding(.vertical, 7)
                        .foregroundStyle(ws.tab == t ? .primary : .secondary)
                        .background(RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .fill(Theme.accent.opacity(ws.tab == t ? 0.14 : 0)))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            Spacer()
            if let r = ws.shownResult, !r.columns.isEmpty {
                Button { ws.exportCSV() } label: { Label(L("Ekspor CSV"), systemImage: "square.and.arrow.down") }
                    .buttonStyle(SecondaryButtonStyle())
            }
        }
        .padding(.horizontal, 12).padding(.bottom, 8)
        .animation(.djieSnappy, value: ws.tab)
    }

    @ViewBuilder private var content: some View {
        ZStack {
            switch ws.tab {
            case .overview:
                if let db = ws.selectedDb { DbOverview(ws: ws, db: db) } else { ServerOverview(ws: ws) }
            case .browse: browse
            case .structure: structureView
            case .search: DbSearchForm(ws: ws)
            case .sql: sqlView
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .transition(.opacity)
        .animation(.djie, value: ws.tab)
    }

    // MARK: Telusuri

    private var browse: some View {
        VStack(spacing: 0) {
            if ws.conn.engine.isSQL { browseBar }
            errorBar
            if let r = ws.page, !r.columns.isEmpty {
                ResultGrid(result: r, rowOffset: Int(ws.offset)).id("page\(ws.offset)\(r.rows.count)\(r.elapsedMs)")
                    .transition(.opacity)
            } else if ws.running {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if let r = ws.page {
                Text(r.rows.isEmpty ? (ws.isFiltered ? L("Tidak ada baris yang cocok") : L("Tabel kosong")) : "").foregroundStyle(.secondary).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                Color.clear
            }
            if ws.conn.engine.isSQL { pager }
        }
    }

    /// Cari cepat di semua kolom + keterangan filter aktif.
    private var browseBar: some View {
        HStack(spacing: 10) {
            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField(L("Cari di tabel ini (semua kolom)"), text: $ws.quickSearch)
                    .textFieldStyle(.plain)
                    .onSubmit { Task { await ws.submitQuickSearch() } }
                if !ws.quickSearch.isEmpty {
                    Button { Task { await ws.clearFilters() } } label: { Image(systemName: "xmark.circle.fill") }
                        .buttonStyle(.plain).foregroundStyle(.secondary).help(L("Hapus pencarian"))
                }
            }
            .font(.system(size: 12.5))
            .padding(.horizontal, 10).padding(.vertical, 6)
            .background(Theme.field, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(Theme.ink.opacity(0.1)))
            .frame(maxWidth: 320)
            if ws.isFiltered {
                HStack(spacing: 6) {
                    Image(systemName: "line.3.horizontal.decrease.circle.fill").foregroundStyle(Theme.accent)
                    Text(ws.filterSummary).lineLimit(1).truncationMode(.tail)
                    Button(L("Hapus filter")) { Task { await ws.clearFilters() } }
                        .buttonStyle(.plain).foregroundStyle(Theme.accent)
                }
                .font(.system(size: 12))
                .transition(.opacity.combined(with: .move(edge: .leading)))
            }
            Spacer()
            Button {
                withAnimation(.djieSnappy) { ws.tab = .search }
                Task { await ws.loadTab() }
            } label: { Label(L("Cari per kolom"), systemImage: "slider.horizontal.3") }
            .buttonStyle(.plain).font(.system(size: 12)).foregroundStyle(.secondary)
        }
        .padding(.horizontal, 12).padding(.vertical, 7)
        .animation(.djie, value: ws.isFiltered)
    }

    private var pager: some View {
        let shown = UInt64(ws.page?.rows.count ?? 0)
        let total = ws.totalRows
        let hasNext = total.map { ws.offset + shown < $0 } ?? (shown == UInt64(ws.pageSize))
        return HStack(spacing: 10) {
            if ws.running { ProgressView().controlSize(.small) }
            Group {
                if shown == 0 {
                    Text(L("0 baris"))
                } else {
                    Text(L("Baris {}–{}", (ws.offset + 1).formatted(), (ws.offset + shown).formatted()))
                        + Text(total.map { L(" dari {}{}", ws.totalIsEstimate ? "~" : "", $0.formatted()) } ?? "")
                }
            }
            .font(.system(size: 12, weight: .medium))
            if let ms = ws.page?.elapsedMs { Text(L("· {} ms", ms)).font(.system(size: 12)).foregroundStyle(.secondary) }
            Spacer()
            Picker("", selection: Binding(get: { ws.pageSize }, set: { n in Task { await ws.setPageSize(n) } })) {
                ForEach([25, 50, 100, 250, 500] as [UInt32], id: \.self) { Text(L("{} / halaman", $0)).tag($0) }
            }
            .labelsHidden().fixedSize()
            HStack(spacing: 2) {
                IconButton(symbol: "chevron.left.2", help: L("Halaman pertama")) { Task { await ws.goToPage(offset: 0) } }
                    .disabled(ws.offset == 0)
                IconButton(symbol: "chevron.left", help: L("Sebelumnya")) {
                    Task { await ws.goToPage(offset: ws.offset >= UInt64(ws.pageSize) ? ws.offset - UInt64(ws.pageSize) : 0) }
                }
                .disabled(ws.offset == 0)
                if let total, total > 0 {
                    Text("\(ws.offset / UInt64(ws.pageSize) + 1) / \((total + UInt64(ws.pageSize) - 1) / UInt64(ws.pageSize))")
                        .font(.system(size: 11.5, design: .monospaced)).foregroundStyle(.secondary)
                        .frame(minWidth: 54)
                        .contentTransition(.numericText())
                }
                IconButton(symbol: "chevron.right", help: L("Berikutnya")) { Task { await ws.goToPage(offset: ws.offset + UInt64(ws.pageSize)) } }
                    .disabled(!hasNext)
                IconButton(symbol: "chevron.right.2", help: L("Halaman terakhir")) {
                    if let total, total > 0 { Task { await ws.goToPage(offset: (total - 1) / UInt64(ws.pageSize) * UInt64(ws.pageSize)) } }
                }
                .disabled(!hasNext || total == nil)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 7)
        .background(Theme.panel)
        .overlay(alignment: .top) { Divider() }
        .animation(.djieSnappy, value: ws.offset)
    }

    // MARK: Struktur

    private var structureView: some View {
        VStack(spacing: 0) {
            errorBar
            if let r = ws.structure, !r.columns.isEmpty {
                ResultGrid(result: r, highlightColumn: "Kunci").transition(.opacity)
            } else if ws.running {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                Color.clear
            }
        }
    }

    // MARK: SQL

    private var sqlView: some View {
        VSplitView {
            editor.frame(minHeight: 120, idealHeight: 180)
            results.frame(minHeight: 160)
        }
    }

    @ViewBuilder private var errorBar: some View {
        if let e = ws.error {
            Label(e, systemImage: "exclamationmark.triangle.fill")
                .font(.system(size: 12)).foregroundStyle(.orange).lineLimit(3).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 12).padding(.vertical, 8)
                .background(Color.orange.opacity(0.08))
                .transition(.move(edge: .top).combined(with: .opacity))
        }
    }

    private var editor: some View {
        VStack(spacing: 0) {
            if ws.usesSqlTarget {
                sqlTargetBar
                sqlTargetNotes
            }
            ZStack(alignment: .topLeading) {
                TextEditor(text: $ws.query)
                    .font(.system(size: 13, design: .monospaced))
                    .scrollContentBackground(.hidden)
                    .padding(8)
                    .onKeyPress(keys: [.tab, .return, .upArrow, .downArrow, .escape]) { press in
                        completionKey(press.key)
                    }
                if ws.query.isEmpty {
                    Text(ws.conn.engine.placeholderQuery)
                        .font(.system(size: 13, design: .monospaced))
                        .foregroundStyle(.tertiary)
                        .padding(13)
                        .allowsHitTesting(false)
                }
            }
            .overlay(alignment: .bottomLeading) {
                if ws.usesSqlTarget || !completionHits.isEmpty {
                    tableCompletions
                        .alignmentGuide(.bottom) { $0[.top] - 2 }
                        .padding(.leading, 14)
                }
            }
            .zIndex(2)
            HStack(spacing: 8) {
                if !ws.history.isEmpty {
                    Menu {
                        ForEach(ws.history, id: \.self) { h in
                            Button((h.db.map { "[\($0)]  " } ?? "") + String(h.sql.prefix(80))) {
                                ws.query = h.sql
                                if let db = h.db, ws.usesSqlTarget { ws.setSqlTarget(db, manual: true) }
                            }
                        }
                    } label: { Label(L("Riwayat"), systemImage: "clock.arrow.circlepath") }
                    .menuStyle(.borderlessButton).fixedSize()
                }
                if !ws.usesSqlTarget, let db = ws.activeDatabase {
                    Label(db, systemImage: "cylinder").font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                Text(ws.conn.engine.isSQL ? L("⌘⏎ untuk menjalankan") : L("Satu perintah per baris"))
                    .font(.caption).foregroundStyle(.tertiary)
                Button {
                    runSql()
                } label: {
                    HStack(spacing: 6) {
                        if ws.running { ProgressView().controlSize(.small).tint(.black) } else { Image(systemName: "play.fill") }
                        Text(L("Jalankan"))
                    }
                }
                .buttonStyle(PrimaryButtonStyle())
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(ws.running || (ws.usesSqlTarget && ws.sqlTarget == nil))
                .help(ws.usesSqlTarget && ws.sqlTarget == nil ? L("Pilih database target dulu") : "⌘⏎")
            }
            .padding(.horizontal, 10).padding(.vertical, 8)
        }
        .background(Theme.bg)
        .onChange(of: ws.query) {
            completionIndex = 0
            guard ws.usesSqlTarget else { return }
            // Deteksi target setelah user berhenti mengetik sebentar
            adviceTask?.cancel()
            adviceTask = Task {
                try? await Task.sleep(for: .milliseconds(450))
                if !Task.isCancelled { ws.updateAdvice() }
            }
        }
        .alert(L("Jalankan query yang mengubah data?"), isPresented: Binding(get: { confirmWriteDb != nil }, set: { if !$0 { confirmWriteDb = nil } })) {
            Button(L("Jalankan"), role: .destructive) { Task { await ws.run() } }
            Button(L("Batal"), role: .cancel) {}
        } message: {
            Text(L("Koneksi: {}\nDatabase: {}\n\nQuery ini bisa mengubah atau menghapus data. Pastikan targetnya benar.", ws.conn.title, confirmWriteDb ?? ""))
        }
    }

    /// Jalankan query tab SQL. SQL Server: deteksi target terbaru, lalu konfirmasi untuk query yang mengubah data.
    private func runSql() {
        guard ws.usesSqlTarget else { Task { await ws.run() }; return }
        adviceTask?.cancel()
        ws.updateAdvice()
        guard let db = ws.sqlTarget, !ws.running else { return }
        if let a = ws.advice, a.isWrite {
            if a.action == .explicit, let q = a.database, q.caseInsensitiveCompare(db) != .orderedSame {
                confirmWriteDb = L("{} (ditulis di query)", q)
            } else {
                confirmWriteDb = db
            }
            return
        }
        Task { await ws.run() }
    }

    /// Dropdown "Database" (bisa dicari) + status target.
    private var sqlTargetBar: some View {
        HStack(spacing: 8) {
            Image(systemName: "cylinder").foregroundStyle(Color(hex: "#F97316"))
            Text("Database").font(.system(size: 12, weight: .semibold))
            SqlTargetPicker(ws: ws)
            if ws.catalogLoading {
                ProgressView().controlSize(.small).help(L("Memuat daftar tabel semua database…"))
            }
            if ws.sqlTarget != nil {
                Text(ws.sqlTargetManual ? L("dipilih manual") : L("otomatis")).font(.caption).foregroundStyle(.secondary)
            }
            if ws.sqlTargetManual {
                Button(L("Kembali ke otomatis")) { ws.clearManualTarget() }
                    .buttonStyle(.link).font(.caption)
                    .help(L("Target boleh dipindah lagi berdasarkan tabel di query"))
            }
            Spacer()
        }
        .padding(.horizontal, 10).padding(.vertical, 7)
        .background(Theme.panel)
    }

    /// Info pindah otomatis, saran database lain, daftar kandidat, peringatan belum ada target.
    @ViewBuilder private var sqlTargetNotes: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let n = ws.targetNotice {
                Label(n, systemImage: "info.circle.fill").foregroundStyle(.blue)
            }
            if let a = ws.advice {
                switch a.action {
                case .suggest:
                    if let db = a.database {
                        HStack(spacing: 8) {
                            Label(a.isWrite
                                  ? L("Tabel {} ada di database {}. Query ini mengubah data, jadi target tidak dipindah otomatis.", a.table ?? "", db)
                                  : L("Tabel {} tidak ada di {}, tapi ada di {}.", a.table ?? "", ws.sqlTarget ?? "—", db),
                                  systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                            Button(L("Pakai {}", db)) { ws.setSqlTarget(db, manual: true) }.controlSize(.small)
                        }
                    }
                case .choose:
                    VStack(alignment: .leading, spacing: 4) {
                        Label(L("Tabel {} ada di beberapa database. Pilih target:", a.table ?? ""), systemImage: "square.stack.3d.up")
                            .foregroundStyle(a.isWrite ? Color.orange : Color.blue)
                        HStack(spacing: 6) {
                            ForEach(a.candidates.prefix(8), id: \.self) { c in
                                Button(c) { ws.setSqlTarget(c, manual: true) }.controlSize(.small)
                            }
                            if a.candidates.count > 8 {
                                Text(L("+{} lainnya — pilih lewat dropdown", a.candidates.count - 8)).font(.caption).foregroundStyle(.secondary)
                            }
                        }
                    }
                case .explicit:
                    if let db = a.database, db.caseInsensitiveCompare(ws.sqlTarget ?? "") != .orderedSame {
                        Label(L("Query menyebut database {} sendiri, jadi yang tertulis di query yang diikuti.", db), systemImage: "info.circle")
                            .foregroundStyle(.secondary)
                    }
                case .keep, .autoSwitch:
                    EmptyView()
                }
            }
            if ws.sqlTarget == nil {
                Label(L("Pilih database target sebelum menjalankan query."), systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            }
        }
        .font(.system(size: 12))
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 12)
        .padding(.vertical, (ws.targetNotice != nil || ws.sqlTarget == nil || ws.advice.map { $0.action != .keep && $0.action != .autoSwitch } == true) ? 6 : 0)
    }

    /// Kata (nama tabel) yang sedang diketik di akhir query.
    private var typedWord: String {
        String(ws.query.reversed().prefix { $0.isLetter || $0.isNumber || $0 == "_" || $0 == "$" }.reversed())
    }

    /// Saran tabel untuk kata terakhir: semua database, tabel bernama sama muncul per database.
    private var completionHits: [CatalogHit] {
        let _ = ws.targetTablesVersion
        let word = typedWord
        guard word.count >= 2, word != dismissedWord else { return [] }
        // Hanya di tempat nama tabel (setelah FROM, JOIN, UPDATE, INTO, …), supaya ⏎ tidak dibajak saat mengetik kata kunci/kolom
        var before = String(ws.query.dropLast(word.count))
        if before.hasSuffix(".") {
            before.removeLast()
            while let c = before.last, c.isLetter || c.isNumber || "_[]`\"".contains(c) { before.removeLast() }
        }
        guard Self.tableContext(before) else { return [] }
        let hits = ws.searchTables(word)
        // Sudah ditulis lengkap & hanya ada satu: tidak perlu saran
        if hits.count == 1, hits[0].name.caseInsensitiveCompare(word) == .orderedSame, hits[0].database == (ws.sqlTarget ?? "") { return [] }
        return hits
    }

    private static let tableWords: Set<String> = ["from", "join", "update", "into", "table", "truncate", "merge", "using", "describe"]
    private static let nonTableWords: Set<String> = [
        "select", "where", "on", "and", "or", "set", "values", "group", "order", "by", "having", "limit", "top", "case", "when", "then",
        "else", "end", "not", "in", "is", "null", "like", "between", "union", "offset", "output", "returning", "with", "use", "exec",
        "execute", "declare", "if", "begin", "distinct", "count", "sum", "max", "min", "avg", "go",
    ]

    /// Teks sebelum kata yang diketik berada di tempat nama tabel? Telusuri mundur melewati nama tabel
    /// sebelumnya, alias, dan koma sampai ketemu kata kunci (sama dengan versi Linux & Windows).
    static func tableContext(_ before: String) -> Bool {
        func isWordChar(_ c: Character) -> Bool { c.isLetter || c.isNumber || "_[]`\"#@$".contains(c) }
        let chars = Array(before)
        var i = chars.count
        var words = 0
        while i > 0 {
            while i > 0, !isWordChar(chars[i - 1]) { i -= 1 }
            let end = i
            while i > 0, isWordChar(chars[i - 1]) { i -= 1 }
            if end == i { break }
            let raw = String(chars[i..<end])
            let quoted = raw.first.map { "[`\"".contains($0) } ?? false
            let w = raw.trimmingCharacters(in: CharacterSet(charactersIn: "[]`\"")).lowercased()
            if !quoted, tableWords.contains(w) { return true }
            if !quoted, nonTableWords.contains(w) { return false }
            words += 1
            if words > 6 { return false }
        }
        return false
    }

    /// Daftar saran di bawah editor (Tab/⏎ pilih, ↑↓ pindah, Esc tutup).
    @ViewBuilder private var tableCompletions: some View {
        let hits = completionHits
        if !hits.isEmpty {
            let sel = min(completionIndex, hits.count - 1)
            VStack(alignment: .leading, spacing: 0) {
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(spacing: 1) {
                            ForEach(Array(hits.enumerated()), id: \.offset) { i, h in
                                completionRow(h, selected: i == sel)
                                    .id(i)
                                    .onTapGesture { pickCompletion(h) }
                            }
                        }
                        .padding(4)
                    }
                    .onChange(of: sel) { proxy.scrollTo(sel) }
                }
                Divider()
                Text(L("Tab / ⏎ pilih · ↑↓ pindah · Esc tutup"))
                    .font(.system(size: 10)).foregroundStyle(.tertiary)
                    .padding(.horizontal, 10).padding(.vertical, 5)
            }
            .frame(width: 400)
            .frame(maxHeight: 280)
            .fixedSize(horizontal: false, vertical: true)
            .background(Theme.card, in: RoundedRectangle(cornerRadius: 10))
            .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Theme.ink.opacity(0.12)))
            .shadow(color: .black.opacity(0.35), radius: 14, y: 6)
            .transition(.opacity)
        }
    }

    private func completionRow(_ h: CatalogHit, selected: Bool) -> some View {
        let other = h.database != (ws.sqlTarget ?? "")
        return HStack(spacing: 8) {
            RoundedRectangle(cornerRadius: 1).fill(selected ? Theme.accent : .clear).frame(width: 2, height: 16)
            Image(systemName: h.isView ? "eye" : "tablecells").font(.system(size: 11)).foregroundStyle(.secondary)
            Text(h.schema.isEmpty || h.schema == "dbo" || h.schema == h.database ? h.name : "\(h.schema).\(h.name)")
                .font(.system(size: 12.5, weight: .medium, design: .monospaced)).lineLimit(1)
            if !h.database.isEmpty && (other || h.duplicated) {
                HStack(spacing: 3) {
                    Image(systemName: "cylinder").font(.system(size: 8))
                    Text(h.database).lineLimit(1)
                }
                .font(.system(size: 10, weight: .medium))
                .foregroundStyle(other ? Color(hex: "#F97316") : .secondary)
                .padding(.horizontal, 6).padding(.vertical, 2)
                .background((other ? Color(hex: "#F97316") : Theme.ink).opacity(0.12), in: Capsule())
                .help(other ? L("Ada di database {} — memilih ini memindah target ke sana", h.database) : L("Tabel ini juga ada di database lain"))
            }
            Spacer(minLength: 8)
            if let r = h.rows {
                Text(r.formatted()).font(.system(size: 10.5, design: .monospaced)).foregroundStyle(.tertiary)
            }
        }
        .padding(.horizontal, 6).padding(.vertical, 5)
        .background(selected ? Theme.accent.opacity(0.14) : .clear, in: RoundedRectangle(cornerRadius: 6))
        .contentShape(Rectangle())
    }

    private func pickCompletion(_ h: CatalogHit) {
        let word = typedWord
        let text = ws.query
        let afterDot = text.dropLast(word.count).last == "."
        let plain = h.schema.isEmpty || h.schema == "dbo" || h.schema == h.database
        ws.query = String(text.dropLast(word.count)) + (afterDot || plain ? h.name : "\(h.schema).\(h.name)")
        dismissedWord = h.name
        completionIndex = 0
        if ws.usesSqlTarget, !h.database.isEmpty, h.database != ws.sqlTarget {
            ws.setSqlTarget(h.database, manual: true)
            ws.targetNotice = L("Target diubah ke {} karena tabel {} ada di sana", h.database, h.name)
        }
    }

    /// Tombol keyboard di editor saat daftar saran tampil.
    private func completionKey(_ key: KeyEquivalent) -> KeyPress.Result {
        let hits = completionHits
        guard !hits.isEmpty else { return .ignored }
        switch key {
        case .downArrow: completionIndex = min(completionIndex + 1, hits.count - 1)
        case .upArrow: completionIndex = max(completionIndex - 1, 0)
        case .escape: dismissedWord = typedWord
        default: pickCompletion(hits[min(completionIndex, hits.count - 1)])
        }
        return .handled
    }

    private var results: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                if let e = ws.error {
                    Label(e, systemImage: "exclamationmark.triangle.fill")
                        .font(.system(size: 12)).foregroundStyle(.orange).lineLimit(2).textSelection(.enabled)
                } else if let r = ws.result {
                    Text(r.columns.isEmpty
                         ? (r.affected.map { L("✓ {} baris terpengaruh", $0) } ?? L("✓ Selesai"))
                         : (L10n.shared.english ? "\(r.rows.count) rows" : "\(r.rows.count) baris") + (r.truncated ? " " + L("(dipotong)") : ""))
                        .font(.system(size: 12, weight: .semibold))
                    Text(L("· {} ms", r.elapsedMs)).font(.system(size: 12)).foregroundStyle(.secondary)
                } else {
                    Text(L("Tulis query lalu tekan Jalankan")).font(.system(size: 12)).foregroundStyle(.secondary)
                }
                Spacer()
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            .background(Theme.panel)
            Divider()
            if let r = ws.result, !r.columns.isEmpty {
                ResultGrid(result: r).id(r.columns.joined() + "\(r.rows.count)\(r.elapsedMs)")
                    .transition(.opacity)
            } else {
                Color.clear
            }
        }
        .animation(.djie, value: ws.result?.elapsedMs)
        .animation(.djie, value: ws.error)
    }
}

// MARK: - Target database tab SQL

/// Dropdown database target yang bisa dicari (database-nya bisa banyak).
private struct SqlTargetPicker: View {
    @Bindable var ws: DbWorkspace
    @State private var open = false
    @State private var search = ""

    private var all: [String] { ws.targetDatabases.isEmpty ? ws.databases : ws.targetDatabases }
    private var shown: [String] {
        let q = search.trimmingCharacters(in: .whitespaces)
        return q.isEmpty ? all : all.filter { $0.localizedCaseInsensitiveContains(q) }
    }

    var body: some View {
        Button { search = ""; open = true } label: {
            HStack(spacing: 6) {
                Text(ws.sqlTarget ?? L("Pilih database target…"))
                    .foregroundStyle(ws.sqlTarget == nil ? .secondary : .primary)
                    .lineLimit(1)
                Image(systemName: "chevron.up.chevron.down").font(.system(size: 9)).foregroundStyle(.secondary)
            }
            .frame(minWidth: 220, alignment: .leading)
        }
        .buttonStyle(.bordered)
        .popover(isPresented: $open, arrowEdge: .bottom) {
            VStack(spacing: 6) {
                TextField(L("Cari database…"), text: $search)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit { if let first = shown.first { pick(first) } }
                List(shown, id: \.self) { db in
                    Button { pick(db) } label: {
                        HStack {
                            Text(db).lineLimit(1)
                            Spacer()
                            if db == ws.sqlTarget { Image(systemName: "checkmark").foregroundStyle(Color.accentColor) }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
                .listStyle(.plain)
            }
            .padding(10)
            .frame(width: 300, height: 340)
        }
    }

    private func pick(_ db: String) {
        ws.setSqlTarget(db, manual: true)
        open = false
    }
}

// MARK: - Cari (kueri dengan contoh)

/// Tab "Cari" ala phpMyAdmin: satu baris per kolom — operator & nilai — lalu Kirim.
private struct DbSearchForm: View {
    @Bindable var ws: DbWorkspace

    var body: some View {
        VStack(spacing: 0) {
            if ws.searchForm.isEmpty {
                if ws.running { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) } else { Color.clear }
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        Label(L("Kueri dengan contoh — isi kolom yang ingin dicari, kosongkan sisanya. Wildcard: %"),
                              systemImage: "magnifyingglass")
                            .font(.system(size: 12.5)).foregroundStyle(.secondary)
                        VStack(spacing: 0) {
                            row(header: true, Text(L("Kolom")), Text(L("Jenis")), Text(L("Operator")), Text(L("Nilai")))
                            ForEach($ws.searchForm) { $f in
                                Divider().opacity(0.5)
                                row(header: false,
                                    Text(f.column).font(.system(size: 12.5, weight: .semibold)).lineLimit(1),
                                    Text(f.type).font(.system(size: 11.5, design: .monospaced)).foregroundStyle(.secondary).lineLimit(1),
                                    Picker("", selection: $f.op) { ForEach(f.ops, id: \.self) { Text($0).tag($0) } }
                                        .labelsHidden().controlSize(.small),
                                    TextField(placeholder(f), text: $f.value)
                                        .frame(maxWidth: .infinity)
                                        .textFieldStyle(.roundedBorder).font(.system(size: 12, design: .monospaced))
                                        .disabled(!f.needsValue).opacity(f.needsValue ? 1 : 0.4)
                                        .onSubmit { Task { await ws.submitSearch() } })
                            }
                        }
                        .background(Theme.panel, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(Theme.ink.opacity(0.08)))
                    }
                    .padding(16)
                }
                HStack(spacing: 10) {
                    let n = ws.searchForm.filter(\.isActive).count
                    Text(n == 0 ? L("Belum ada syarat — Kirim menampilkan semua baris") : L("{} syarat", n))
                        .font(.system(size: 12)).foregroundStyle(.secondary)
                    Spacer()
                    Button(L("Reset")) { for i in ws.searchForm.indices { ws.searchForm[i].value = "" } }
                        .buttonStyle(SecondaryButtonStyle())
                    Button { Task { await ws.submitSearch() } } label: { Label(L("Kirim"), systemImage: "magnifyingglass") }
                        .buttonStyle(PrimaryButtonStyle())
                        .keyboardShortcut(.return, modifiers: .command)
                }
                .padding(.horizontal, 14).padding(.vertical, 9)
                .background(Theme.panel)
                .overlay(alignment: .top) { Divider() }
            }
        }
    }

    private func placeholder(_ f: DbWorkspace.SearchField) -> String {
        switch f.op {
        case "IN (...)", "NOT IN (...)": L("nilai1, nilai2, …")
        case "BETWEEN", "NOT BETWEEN": L("awal, akhir")
        case "LIKE", "NOT LIKE": L("mis. abc%")
        default: f.needsValue ? "" : "—"
        }
    }

    private func row(header: Bool, _ a: some View, _ b: some View, _ c: some View, _ d: some View) -> some View {
        HStack(spacing: 12) {
            a.frame(minWidth: 80, maxWidth: 170, alignment: .leading)
            b.frame(minWidth: 60, maxWidth: 120, alignment: .leading)
            c.frame(width: 140, alignment: .leading)
            d.frame(minWidth: 100, maxWidth: .infinity, alignment: .leading)
        }
        .font(header ? .system(size: 11, weight: .semibold) : .system(size: 12.5))
        .foregroundStyle(header ? .secondary : .primary)
        .textCase(header ? .uppercase : nil)
        .padding(.horizontal, 14).padding(.vertical, header ? 9 : 6)
    }
}

// MARK: - Pohon database

private struct DbTree: View {
    @Bindable var ws: DbWorkspace
    @State private var filter = ""

    private func matches(_ t: DbTable) -> Bool { filter.isEmpty || t.name.localizedCaseInsensitiveContains(filter) }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary).font(.caption)
                TextField(ws.conn.engine == .redis ? L("Cari key…") : L("Cari tabel…"), text: $filter).textFieldStyle(.plain).font(.system(size: 12))
                if !filter.isEmpty {
                    Button { filter = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(.tertiary) }.buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 9).frame(height: 28)
            .background(Theme.field, in: RoundedRectangle(cornerRadius: 7))
            .padding(10)

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 1) {
                    sectionLabel(ws.conn.engine == .redis ? L("DATABASE REDIS") : "DATABASE", count: ws.userDatabases.count)
                    ForEach(ws.userDatabases, id: \.self) { db in node(db) }

                    if !ws.systemDatabases.isEmpty {
                        Button {
                            withAnimation(.djieSnappy) { ws.showSystem.toggle() }
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "chevron.right").font(.system(size: 9, weight: .bold))
                                    .rotationEffect(.degrees(ws.showSystem ? 90 : 0))
                                Text(L("SISTEM")).tracking(1.2)
                                Text("\(ws.systemDatabases.count)").padding(.horizontal, 5).background(Theme.ink.opacity(0.08), in: Capsule())
                                Spacer()
                            }
                            .font(.system(size: 10, weight: .semibold)).foregroundStyle(.tertiary)
                            .padding(.horizontal, 8).padding(.top, 14).padding(.bottom, 4)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        if ws.showSystem {
                            ForEach(ws.systemDatabases, id: \.self) { db in node(db, system: true) }
                        }
                    }
                }
                .padding(.horizontal, 6).padding(.bottom, 10)
            }
        }
        .background(Theme.panel)
    }

    private func sectionLabel(_ text: String, count: Int) -> some View {
        HStack(spacing: 6) {
            Text(text).tracking(1.2)
            Text("\(count)").padding(.horizontal, 5).background(Theme.ink.opacity(0.08), in: Capsule())
            Spacer()
        }
        .font(.system(size: 10, weight: .semibold)).foregroundStyle(.tertiary)
        .padding(.horizontal, 8).padding(.bottom, 4)
    }

    @ViewBuilder private func node(_ db: String, system: Bool = false) -> some View {
        let open = ws.expanded.contains(db)
        let tables = (ws.dbTables[db] ?? []).filter(matches)
        DbNodeRow(name: db, open: open, loading: ws.loadingDbs.contains(db),
                  count: ws.dbTables[db]?.count, selected: ws.selectedDb == db && ws.selectedTable == nil,
                  active: ws.activeDatabase == db, system: system,
                  onToggle: { Task { await ws.toggle(db) } },
                  onSelect: { Task { await ws.selectDatabase(db) } })
        if open {
            ForEach(tables, id: \.name) { t in
                TableRow(table: t, engine: ws.conn.engine,
                         selected: ws.selectedDb == db && ws.selectedTable?.name == t.name && ws.selectedTable?.schema == t.schema) {
                    Task { await ws.openTable(t, in: db) }
                }
                .padding(.leading, 18)
                .transition(.opacity.combined(with: .move(edge: .top)))
            }
            if let all = ws.dbTables[db], all.isEmpty {
                Text(L("Tidak ada tabel")).font(.caption).foregroundStyle(.tertiary).padding(.leading, 40).padding(.vertical, 4)
            }
        }
    }
}

private struct DbNodeRow: View {
    let name: String
    let open: Bool
    let loading: Bool
    let count: Int?
    let selected: Bool
    let active: Bool
    let system: Bool
    var onToggle: () -> Void
    var onSelect: () -> Void
    @State private var hover = false

    var body: some View {
        HStack(spacing: 6) {
            Button(action: onToggle) {
                Group {
                    if loading { ProgressView().controlSize(.mini) }
                    else { Image(systemName: "chevron.right").font(.system(size: 9, weight: .bold)).rotationEffect(.degrees(open ? 90 : 0)) }
                }
                .frame(width: 14, height: 22)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(.secondary)

            Button(action: onSelect) {
                HStack(spacing: 7) {
                    Image(systemName: open ? "cylinder.split.1x2.fill" : "cylinder.split.1x2")
                        .font(.system(size: 11.5))
                        .foregroundStyle(system ? AnyShapeStyle(.tertiary) : AnyShapeStyle(Theme.accent))
                    Text(name).font(.system(size: 12.5, weight: active ? .semibold : .regular)).lineLimit(1).truncationMode(.middle)
                        .foregroundStyle(system ? .secondary : .primary)
                    Spacer(minLength: 0)
                    if let count {
                        Text("\(count)").font(.system(size: 10, weight: .semibold, design: .rounded)).foregroundStyle(.secondary)
                            .padding(.horizontal, 6).padding(.vertical, 1)
                            .background(Theme.ink.opacity(0.07), in: Capsule())
                            .transition(.scale.combined(with: .opacity))
                    }
                }
                .frame(height: 26)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 6)
        .background(selected ? Theme.accent.opacity(0.16) : hover ? Theme.ink.opacity(0.05) : .clear,
                    in: RoundedRectangle(cornerRadius: 6, style: .continuous))
        .onHover { hover = $0 }
        .animation(.djieSnappy, value: open)
        .animation(.djieSnappy, value: count)
    }
}

struct TableRow: View {
    let table: DbTable
    let engine: DbEngine
    let selected: Bool
    var onOpen: () -> Void
    @State private var hover = false

    var body: some View {
        Button(action: onOpen) {
            HStack(spacing: 8) {
                Image(systemName: icon).font(.system(size: 11)).foregroundStyle(table.isView ? Theme.accent3 : Theme.accent2).frame(width: 14)
                Text(table.name).font(.system(size: 12)).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 0)
                if engine == .postgres || engine == .sqlserver, !["public", "dbo"].contains(table.schema) {
                    Text(table.schema).font(.system(size: 9.5)).foregroundStyle(.tertiary)
                } else if hover, let rows = table.rowsText {
                    Text(rows).font(.system(size: 9.5, design: .rounded)).foregroundStyle(.tertiary)
                }
            }
            .padding(.horizontal, 8).frame(height: 25)
            .background(selected ? Theme.accent.opacity(0.16) : hover ? Theme.ink.opacity(0.05) : .clear,
                        in: RoundedRectangle(cornerRadius: 6, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
    }

    private var icon: String {
        switch engine {
        case .redis: "key.fill"
        case .mongodb: "doc.on.doc.fill"
        default: table.isView ? "eye" : "tablecells"
        }
    }
}

// MARK: - Ringkasan

/// Daftar tabel satu database: baris, ukuran, tipe (seperti halaman database phpMyAdmin).
private struct DbOverview: View {
    @Bindable var ws: DbWorkspace
    let db: String
    @State private var filter = ""

    private var tables: [DbTable] {
        let all = ws.dbTables[db] ?? []
        return filter.isEmpty ? all : all.filter { $0.name.localizedCaseInsensitiveContains(filter) }
    }

    var body: some View {
        let all = ws.dbTables[db] ?? []
        VStack(spacing: 0) {
            HStack(spacing: 16) {
                stat("\(all.filter { !$0.isView }.count)", L("tabel"), "tablecells", Theme.accent2)
                stat("\(all.filter(\.isView).count)", "view", "eye", Theme.accent3)
                stat(all.compactMap(\.rows).reduce(0, +).formatted(), L("baris (perkiraan)"), "list.number", Theme.accent)
                stat(ByteCountFormatter.string(fromByteCount: Int64(all.compactMap(\.sizeBytes).reduce(0, +)), countStyle: .file),
                     L("ukuran"), "internaldrive", Color(hex: "#F59E0B"))
                Spacer()
                HStack(spacing: 6) {
                    Image(systemName: "magnifyingglass").foregroundStyle(.secondary).font(.caption)
                    TextField(L("Filter tabel"), text: $filter).textFieldStyle(.plain).font(.system(size: 12))
                }
                .padding(.horizontal, 9).frame(width: 200, height: 28)
                .background(Theme.field, in: RoundedRectangle(cornerRadius: 7))
            }
            .padding(14)

            HStack(spacing: 0) {
                Text(L("Tabel")).frame(maxWidth: .infinity, alignment: .leading)
                Text(L("Tipe")).frame(width: 80, alignment: .leading)
                Text(L("Baris")).frame(width: 110, alignment: .trailing)
                Text(L("Ukuran")).frame(width: 100, alignment: .trailing)
            }
            .font(.system(size: 11, weight: .semibold)).foregroundStyle(.secondary)
            .padding(.horizontal, 18).padding(.vertical, 6)
            .background(.bar)
            .overlay(alignment: .bottom) { Divider() }

            if ws.loadingDbs.contains(db) && all.isEmpty {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if all.isEmpty {
                Text(L("Database ini belum punya tabel")).foregroundStyle(.secondary).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(Array(tables.enumerated()), id: \.element.name) { i, t in
                            OverviewRow(table: t, striped: i % 2 == 1) { Task { await ws.openTable(t, in: db) } }
                                .staggerIn(min(i, 14), base: 0)
                        }
                    }
                }
            }
        }
    }

    private func stat(_ value: String, _ label: String, _ icon: String, _ tint: Color) -> some View {
        HStack(spacing: 8) {
            Image(systemName: icon).foregroundStyle(tint)
            VStack(alignment: .leading, spacing: 0) {
                Text(value).font(.system(size: 16, weight: .bold, design: .rounded)).contentTransition(.numericText())
                Text(label).font(.system(size: 10.5)).foregroundStyle(.secondary)
            }
        }
    }
}

private struct OverviewRow: View {
    let table: DbTable
    let striped: Bool
    var onOpen: () -> Void
    @State private var hover = false

    var body: some View {
        Button(action: onOpen) {
            HStack(spacing: 0) {
                HStack(spacing: 8) {
                    Image(systemName: table.isView ? "eye" : "tablecells").foregroundStyle(table.isView ? Theme.accent3 : Theme.accent2)
                    Text(table.name).lineLimit(1)
                    if hover {
                        Text(L("Telusuri →")).font(.system(size: 10.5, weight: .semibold)).foregroundStyle(Theme.accent)
                            .transition(.opacity.combined(with: .move(edge: .leading)))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Text(table.isView ? "VIEW" : "TABLE").font(.system(size: 10, weight: .semibold)).foregroundStyle(.secondary)
                    .frame(width: 80, alignment: .leading)
                Text(table.rowsText ?? "—").font(.system(size: 12, design: .monospaced)).frame(width: 110, alignment: .trailing)
                Text(table.sizeText ?? "—").font(.system(size: 12, design: .monospaced)).foregroundStyle(.secondary)
                    .frame(width: 100, alignment: .trailing)
            }
            .font(.system(size: 12.5))
            .padding(.horizontal, 18).frame(height: 30)
            .background(hover ? Theme.accent.opacity(0.09) : striped ? Theme.ink.opacity(0.025) : .clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { h in withAnimation(.djieSnappy) { hover = h } }
    }
}

/// Belum memilih database: kartu-kartu database.
private struct ServerOverview: View {
    @Bindable var ws: DbWorkspace

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text(L("Pilih database")).font(.title3.bold())
                Text(L("{} database pengguna · {} database sistem", ws.userDatabases.count, ws.systemDatabases.count))
                    .font(.callout).foregroundStyle(.secondary)
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 190), spacing: 12)], spacing: 12) {
                    ForEach(Array(ws.userDatabases.enumerated()), id: \.element) { i, db in
                        Button { Task { await ws.selectDatabase(db) } } label: {
                            HStack(spacing: 10) {
                                Image(systemName: "cylinder.split.1x2.fill").font(.system(size: 18))
                                    .foregroundStyle(Theme.brandGradient)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(db).font(.system(size: 13.5, weight: .semibold)).lineLimit(1)
                                    Text(ws.dbTables[db].map { L("{} tabel", $0.count) } ?? L("Klik untuk membuka"))
                                        .font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer(minLength: 0)
                            }
                            .padding(14)
                            .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(DbTileStyle())
                        .staggerIn(min(i, 16), base: 0)
                    }
                }
            }
            .padding(22)
        }
    }
}

private struct DbTileStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { Tile(configuration: configuration) }
    private struct Tile: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                .background(hover ? Theme.cardHover : Theme.card, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(hover ? Theme.accent.opacity(0.5) : Theme.cardStroke))
                .scaleEffect(configuration.isPressed ? 0.97 : hover ? 1.015 : 1)
                .animation(.djieSnappy, value: hover)
                .animation(.djieSnappy, value: configuration.isPressed)
                .onHover { hover = $0 }
        }
    }
}

/// Tabel hasil: header tetap, gulir dua arah, NULL ditampilkan miring, klik ganda menyalin nilai.
struct ResultGrid: View {
    let result: QueryResult
    var rowOffset = 0
    /// Kolom yang nilainya disorot sebagai badge (mis. "Kunci" di tab Struktur).
    var highlightColumn: String? = nil
    @State private var copied: String?

    private var widths: [CGFloat] {
        result.columns.enumerated().map { i, name in
            if name == highlightColumn { return 112 }
            let sample = result.rows.prefix(60).map { ($0[safe: i] ?? nil)?.count ?? 4 }.max() ?? 4
            return min(360, max(70, CGFloat(max(name.count, sample)) * 7.4 + 22))
        }
    }

    var body: some View {
        let w = widths
        ScrollView([.horizontal, .vertical]) {
            LazyVStack(alignment: .leading, spacing: 0, pinnedViews: [.sectionHeaders]) {
                SwiftUI.Section {
                    ForEach(result.rows.indices, id: \.self) { r in
                        HStack(spacing: 0) {
                            Text("\(rowOffset + r + 1)").font(.system(size: 10.5, design: .monospaced)).foregroundStyle(.tertiary)
                                .frame(width: 44, alignment: .trailing).padding(.trailing, 8)
                            ForEach(result.columns.indices, id: \.self) { c in
                                if result.columns[c] == highlightColumn {
                                    keyCell(result.rows[r][safe: c] ?? nil).frame(width: w[c], alignment: .leading)
                                } else {
                                    cell(result.rows[r][safe: c] ?? nil).frame(width: w[c], alignment: .leading)
                                }
                            }
                        }
                        .frame(height: 26)
                        .background(r % 2 == 1 ? Theme.ink.opacity(0.025) : .clear)
                    }
                } header: {
                    HStack(spacing: 0) {
                        Text("#").frame(width: 44, alignment: .trailing).padding(.trailing, 8).foregroundStyle(.tertiary)
                        ForEach(result.columns.indices, id: \.self) { c in
                            Text(result.columns[c]).lineLimit(1).frame(width: w[c], alignment: .leading).padding(.leading, 8)
                        }
                    }
                    .font(.system(size: 11.5, weight: .semibold))
                    .frame(height: 28)
                    .background(.bar)
                    .overlay(alignment: .bottom) { Divider() }
                }
            }
        }
        .background(Theme.bg)
        .overlay(alignment: .bottom) {
            if let copied {
                Text(L("Disalin: {}", copied.prefix(40)))
                    .font(.caption).padding(.horizontal, 12).padding(.vertical, 6)
                    .background(.ultraThickMaterial, in: Capsule()).padding(10)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.djie, value: copied)
    }

    @ViewBuilder private func keyCell(_ v: String?) -> some View {
        let key = v ?? ""
        let color: Color = key == "PRI" ? Color(hex: "#F59E0B") : key == "UNI" ? Theme.accent3 : Theme.accent2
        HStack {
            if !key.isEmpty {
                Label(key == "PRI" ? "PRIMARY" : key == "UNI" ? "UNIQUE" : key == "MUL" ? "INDEX" : key, systemImage: "key.fill")
                    .font(.system(size: 10, weight: .bold)).foregroundStyle(color)
                    .padding(.horizontal, 6).padding(.vertical, 2)
                    .background(color.opacity(0.14), in: Capsule())
            }
        }
        .padding(.leading, 8)
    }

    private func cell(_ v: String?) -> some View {
        Group {
            if let v {
                Text(v.replacingOccurrences(of: "\n", with: " ⏎ ")).lineLimit(1).truncationMode(.tail)
            } else {
                Text("NULL").italic().foregroundStyle(.tertiary)
            }
        }
        .font(.system(size: 12, design: .monospaced))
        .padding(.leading, 8)
        .contentShape(Rectangle())
        .onTapGesture(count: 2) {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(v ?? "", forType: .string)
            copied = v ?? "NULL"
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) { if copied == (v ?? "NULL") { copied = nil } }
        }
    }
}

extension Array {
    subscript(safe i: Int) -> Element? { indices.contains(i) ? self[i] : nil }
}

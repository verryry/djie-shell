import AppKit
import SwiftUI

enum Links {
    static let website = URL(string: "https://masadjie.github.io/djie-shell/")!
    static let github = URL(string: "https://github.com/masadjie/djie-shell")!
    static let issues = URL(string: "https://github.com/masadjie/djie-shell/issues")!
    static let releases = URL(string: "https://github.com/masadjie/djie-shell/releases")!
    static let privacy = URL(string: "https://masadjie.github.io/djie-shell/privacy.html")!
    static let terms = URL(string: "https://masadjie.github.io/djie-shell/terms.html")!
    static let saweria = URL(string: "https://saweria.co/adjiedotapk")!
}

// MARK: - Tentang

struct AboutView: View {
    @State private var appear = false
    @State private var glow = false

    private var version: String {
        let v = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "?"
        let b = Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "?"
        return L("Versi {} ({})", v, b)
    }

    var body: some View {
        ScrollView {
            VStack(spacing: 28) {
                hero
                    .padding(.top, 20)

                DjieFamily()
                    .staggerIn(4, base: 0.1)

                VStack(alignment: .leading, spacing: 0) {
                    InfoRow(label: L("Dibuat oleh"), value: "Adjie Kurniawan")
                    InfoRow(label: L("Antarmuka"), value: "SwiftUI (native macOS)")
                    InfoRow(label: L("Inti"), value: "djie-core · Rust (vault, sync, keychain)")
                    InfoRow(label: L("Enkripsi"), value: "Argon2id + XChaCha20-Poly1305")
                    InfoRow(label: L("Terminal"), value: "SwiftTerm · OpenSSH")
                    InfoRow(label: L("Sync"), value: L("Google Drive (appDataFolder), zero-knowledge"), last: true)
                }
                .glassCard(padding: 4)
                .frame(maxWidth: 760)
                .staggerIn(5, base: 0.1)

                LanguagePicker()
                    .staggerIn(5, base: 0.1)

                ChangelogView()
                    .frame(maxWidth: 760)
                    .staggerIn(6, base: 0.1)

                HStack(spacing: 16) {
                    Link(L("Kebijakan Privasi"), destination: Links.privacy)
                    Link(L("Syarat Layanan"), destination: Links.terms)
                    Link(L("Laporkan bug"), destination: Links.issues)
                }
                .font(.callout)
                .foregroundStyle(.secondary)

                Text(L("© 2026 Adjie Kurniawan · Lisensi MIT"))
                    .font(.caption).foregroundStyle(.tertiary)
                    .padding(.bottom, 24)
            }
            .frame(maxWidth: .infinity)
            .padding(.horizontal, 28)
        }
        .onAppear { withAnimation(.spring(response: 0.6, dampingFraction: 0.65)) { appear = true } }
    }

    /// Kartu besar di atas: logo bercahaya, nama, tagline, versi, tombol utama, status pembaruan.
    private var hero: some View {
        VStack(spacing: 16) {
            ZStack {
                Circle()
                    .fill(RadialGradient(colors: [Theme.accent.opacity(0.45), .clear], center: .center, startRadius: 4, endRadius: 110))
                    .frame(width: 220, height: 220)
                    .blur(radius: 18)
                    .scaleEffect(glow ? 1.08 : 0.92)
                DjieLogo(size: 104)
                    .shadow(color: Theme.accent.opacity(0.45), radius: 22, y: 8)
                    .offset(y: glow ? -3 : 3)
            }
            .frame(height: 150)
            .scaleEffect(appear ? 1 : 0.7)
            .opacity(appear ? 1 : 0)
            .onAppear { withAnimation(.easeInOut(duration: 3.2).repeatForever(autoreverses: true)) { glow = true } }

            Text("Djie Shell")
                .font(.system(size: 40, weight: .heavy, design: Theme.titleDesign))
                .foregroundStyle(Theme.calm && !Theme.elegant ? AnyShapeStyle(Theme.ink) : AnyShapeStyle(Theme.brandGradient))
                .staggerIn(1, base: 0.1)
            TypewriterText(L("Semua servermu, satu terminal."), delay: 0.4)
                .font(.system(size: 14, design: .monospaced))
                .foregroundStyle(.secondary)
                .frame(height: 20)
            Text(L("SSH client untuk Mac, Windows & Linux — gratis & open source. Host, SSH key, dan snippet dienkripsi di perangkatmu dan tersinkron lewat Google Drive milikmu sendiri."))
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
                .frame(maxWidth: 540)
                .staggerIn(2, base: 0.1)
            HStack(spacing: 8) {
                Badge(text: version.uppercased())
                Badge(text: L("CORE {}", coreVersion()), color: Theme.accent2)
                Badge(text: "MIT", color: Theme.accent3)
                Badge(text: "OPEN SOURCE", color: Color(hex: "#F2A65A"))
            }
            .staggerIn(2, base: 0.1)
            HStack(spacing: 10) {
                LinkButton(title: L("Website"), icon: "globe", url: Links.website)
                LinkButton(title: L("GitHub"), icon: "chevron.left.forwardslash.chevron.right", url: Links.github)
                LinkButton(title: L("Catatan rilis"), icon: "sparkles", url: Links.releases)
            }
            .staggerIn(3, base: 0.1)
            UpdateStatus()
                .staggerIn(3, base: 0.1)
        }
        .padding(.vertical, 28).padding(.horizontal, 24)
        .frame(maxWidth: 760)
        .background {
            RoundedRectangle(cornerRadius: 22)
                .fill(Theme.card)
                .overlay {
                    RoundedRectangle(cornerRadius: 22)
                        .fill(LinearGradient(colors: [Theme.accent.opacity(0.16), Theme.accent2.opacity(Theme.calm ? 0.0 : 0.08), .clear],
                                             startPoint: .top, endPoint: .bottom))
                }
                .overlay(RoundedRectangle(cornerRadius: 22).strokeBorder(Theme.accent.opacity(0.22)))
                .shadow(color: Theme.shadow, radius: 18, y: 8)
        }
    }
}

// MARK: - Keluarga Djie

/// Produk Djie lain, ditampilkan di halaman Tentang.
struct DjieProduct: Identifiable {
    let id: String
    let name: String
    let tagline: String
    let platforms: [String]
    let url: URL
    let tint: String
    var current = false

    static let all: [DjieProduct] = [
        DjieProduct(id: "shell", name: "Djie Shell", tagline: L("SSH client untuk Mac, Windows & Linux"),
                    platforms: ["macOS", "Windows", "Linux"], url: URL(string: "https://masadjie.github.io/djie-shell/")!, tint: "#3FD0B4", current: true),
        DjieProduct(id: "clean", name: "Djie Clean", tagline: L("Pembersih & perawatan Mac, gratis"),
                    platforms: ["macOS"], url: URL(string: "https://masadjie.github.io/djie-clean/")!, tint: "#5B9CF5"),
        DjieProduct(id: "cast", name: "Djie Cast", tagline: L("Mirror & kontrol HP Android/iOS dari komputer"),
                    platforms: ["macOS", "Windows"], url: URL(string: "https://masadjie.github.io/djie-cast/")!, tint: "#9D7CF2"),
        DjieProduct(id: "cms-pro", name: "Djie CMS Pro", tagline: L("CMS modern untuk portal berita & website (self-hosted)"),
                    platforms: ["Web"], url: URL(string: "https://github.com/masadjie/djie-cms-pro")!, tint: "#F2A65A"),
    ]
}

struct DjieFamily: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text(L("Keluarga Djie")).font(.system(size: 20, weight: .bold, design: Theme.titleDesign))
                Text(L("Aplikasi gratis & open source lainnya dari pembuat yang sama"))
                    .font(.callout).foregroundStyle(.secondary)
                Spacer()
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 320), spacing: 12)], spacing: 12) {
                ForEach(DjieProduct.all) { ProductCard(product: $0) }
            }
        }
        .frame(maxWidth: 760)
    }
}

private struct ProductCard: View {
    let product: DjieProduct
    @State private var hover = false

    var body: some View {
        let tint = Color(hex: product.tint)
        Button { NSWorkspace.shared.open(product.url) } label: {
            HStack(alignment: .top, spacing: 14) {
                Image("Product-\(product.id)")
                    .resizable().interpolation(.high)
                    .frame(width: 56, height: 56)
                    .clipShape(RoundedRectangle(cornerRadius: 13))
                    .shadow(color: tint.opacity(hover ? 0.5 : 0.25), radius: hover ? 12 : 6, y: 4)
                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 6) {
                        Text(product.name).font(.system(size: 15, weight: .bold))
                        if product.current {
                            Text(L("Sedang dipakai")).font(.system(size: 9.5, weight: .bold))
                                .padding(.horizontal, 6).padding(.vertical, 2)
                                .background(Theme.accent.opacity(0.16), in: Capsule())
                                .foregroundStyle(Theme.accent)
                        }
                    }
                    Text(product.tagline).font(.system(size: 12)).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    HStack(spacing: 4) {
                        ForEach(product.platforms, id: \.self) { p in
                            Text(p).font(.system(size: 9.5, weight: .semibold))
                                .padding(.horizontal, 6).padding(.vertical, 2)
                                .background(Theme.ink.opacity(0.07), in: Capsule())
                                .foregroundStyle(.secondary)
                        }
                    }
                    .padding(.top, 2)
                }
                Spacer(minLength: 0)
                Image(systemName: "arrow.up.right")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(hover ? tint : Color.secondary)
                    .padding(6)
                    .background((hover ? tint : Theme.ink).opacity(0.1), in: Circle())
            }
            .padding(14)
            .frame(maxWidth: .infinity, minHeight: 96, alignment: .topLeading)
            .background(hover ? Theme.cardHover : Theme.card, in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(product.current ? Theme.accent.opacity(0.45) : (hover ? tint.opacity(0.4) : Theme.cardStroke)))
            .offset(y: hover ? -2 : 0)
            .contentShape(RoundedRectangle(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .onHover { h in withAnimation(.djieHover) { hover = h } }
        .help(product.url.absoluteString)
    }
}

struct InfoRow: View {
    let label: String
    let value: String
    var last = false
    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(label).foregroundStyle(.secondary)
                Spacer()
                Text(value).multilineTextAlignment(.trailing)
            }
            .font(.system(size: 13))
            .padding(.horizontal, 14).padding(.vertical, 11)
            if !last { Divider().padding(.horizontal, 14) }
        }
    }
}

struct LinkButton: View {
    let title: String
    let icon: String
    let url: URL
    var body: some View {
        Button { NSWorkspace.shared.open(url) } label: { Label(title, systemImage: icon) }
            .buttonStyle(SecondaryButtonStyle())
    }
}

// MARK: - Donasi

struct DonateView: View {
    @State private var tilt = false
    @State private var copied = false

    var body: some View {
        ScrollView {
            HStack(alignment: .center, spacing: 44) {
                VStack(spacing: 10) {
                    Image("SaweriaQR")
                        .resizable()
                        .interpolation(.none)
                        .aspectRatio(1, contentMode: .fit)
                        .frame(width: 250)
                        .padding(22)
                        .background(.white, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
                        .shadow(color: Theme.accent.opacity(0.25), radius: 30, y: 12)
                        .rotation3DEffect(.degrees(tilt ? 2 : -2), axis: (x: 0, y: 1, z: 0))
                        .animation(.easeInOut(duration: 3).repeatForever(), value: tilt)
                        .onTapGesture { NSWorkspace.shared.open(Links.saweria) }
                        .help(L("Buka halaman Saweria"))
                    HStack {
                        Text("Saweria")
                        Spacer()
                        Text("saweria.co/adjiedotapk")
                    }
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .frame(width: 294)
                }
                .staggerIn(0, base: 0.05)

                VStack(alignment: .leading, spacing: 16) {
                    Text(L("DONASI")).font(.system(size: 11, weight: .semibold, design: .monospaced)).tracking(2)
                        .foregroundStyle(Theme.accent)
                    Text(L("Traktir kopi\npembuatnya."))
                        .font(.system(size: 40, weight: .heavy, design: .rounded))
                        .lineSpacing(-4)
                    (Text(L("Djie Shell dibuat oleh ")) + Text("Adjie Kurniawan").bold()
                        + Text(L(" dan dibagikan gratis. Donasi membantu fitur berikutnya lahir lebih cepat.")))
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)

                    VStack(alignment: .leading, spacing: 10) {
                        Step(n: 1, text: L("Buka halaman Saweria Djie Shell, atau scan QR code dari HP."))
                        Step(n: 2, text: L("Isi nominal seikhlasnya dan pesan (boleh pakai nama samaran)."))
                        Step(n: 3, text: L("Bayar lewat QRIS, GoPay, OVO, DANA, atau LinkAja — selesai, tanpa perlu kirim bukti transfer."))
                    }

                    HStack(spacing: 8) {
                        Button { NSWorkspace.shared.open(Links.saweria) } label: {
                            Label(L("Dukung lewat Saweria"), systemImage: "heart.fill")
                        }
                        .buttonStyle(PrimaryButtonStyle(size: .large))
                        Button {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(Links.saweria.absoluteString, forType: .string)
                            withAnimation(.djieSnappy) { copied = true }
                            DispatchQueue.main.asyncAfter(deadline: .now() + 1.6) { withAnimation(.djie) { copied = false } }
                        } label: {
                            Label(copied ? L("Tersalin!") : L("Salin link"), systemImage: copied ? "checkmark" : "link")
                                .contentTransition(.symbolEffect(.replace))
                        }
                        .buttonStyle(SecondaryButtonStyle(size: .large))
                    }
                }
                .frame(maxWidth: 440, alignment: .leading)
                .staggerIn(1, base: 0.1)
            }
            .padding(40)
            .frame(maxWidth: .infinity)
        }
        .onAppear { tilt = true }
    }
}

private struct Step: View {
    let n: Int
    let text: String
    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text("\(n).").font(.system(size: 12, design: .monospaced)).foregroundStyle(Theme.accent)
            Text(text).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// Status versi di halaman Tentang + tombol cek pembaruan.
struct UpdateStatus: View {
    @Environment(AppModel.self) private var model
    @State private var checking = false

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: model.update == nil ? "checkmark.seal.fill" : "arrow.down.circle.fill")
                .foregroundStyle(model.update == nil ? Theme.accent : .orange)
                .contentTransition(.symbolEffect(.replace))
            Text(model.update.map { L("Versi {} tersedia", $0.version) } ?? L("Kamu memakai versi terbaru ({})", AppVersion.current))
                .font(.callout)
            Button {
                Task {
                    checking = true
                    await model.checkForUpdates(manual: true)
                    checking = false
                }
            } label: {
                if checking { ProgressView().controlSize(.small) } else { Text(L("Periksa")) }
            }
            .buttonStyle(SecondaryButtonStyle())
            if let u = model.update {
                Button(L("Download")) { NSWorkspace.shared.open(u.download ?? u.page) }
                    .buttonStyle(PrimaryButtonStyle())
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 10)
        .glassCard(padding: 0)
    }
}

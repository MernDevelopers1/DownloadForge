// Phase 13 (P13-1): every icon file comes from design/canvas/logo.svg and design/icons/*.svg.
//
//   icon_generator <downloadforge root>           write the files that differ
//   icon_generator <downloadforge root> --check   write nothing; exit 1 if a file would change
//
// The SVGs are read through Qt's SVG image plugin (qt6-svg-plugins, user decision 2026-11-25);
// nothing here is linked into the app. Without the plugin the tool exits 77 (ctest: skipped).
// Small sizes (<= 24 px) use the logo without the "DF" letters, as the Logo board asks.

#include <QBuffer>
#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QImageReader>
#include <QRegularExpression>
#include <QtEndian>
#include <cstdio>
#include <vector>

#include "ThemeTokens.h"

namespace {

QString g_root;
bool g_check = false;
QStringList g_changed;

QByteArray readFile(const QString& path)
{
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly)) {
        std::fprintf(stderr, "cannot read %s\n", qPrintable(path));
        std::exit(2);
    }
    return f.readAll();
}

QImage render(const QByteArray& svg, int size)
{
    QBuffer buffer;
    buffer.setData(svg);
    buffer.open(QIODevice::ReadOnly);
    QImageReader reader(&buffer, "svg");
    reader.setScaledSize(QSize(size, size));
    QImage img = reader.read();
    if (img.isNull()) {
        std::fprintf(stderr, "SVG render failed: %s\n", qPrintable(reader.errorString()));
        std::exit(2);
    }
    return img.convertToFormat(QImage::Format_ARGB32);
}

QByteArray pngBytes(const QImage& img)
{
    QByteArray out;
    QBuffer b(&out);
    b.open(QIODevice::WriteOnly);
    img.save(&b, "PNG");
    return out;
}

// Pixel comparison with a small tolerance, so a different Qt build that rasterises a hair
// differently does not count as a change.
bool samePixels(const QImage& a, const QImage& b)
{
    if (a.size() != b.size()) return false;
    const QImage x = a.convertToFormat(QImage::Format_ARGB32), y = b.convertToFormat(QImage::Format_ARGB32);
    qint64 off = 0;
    for (int r = 0; r < x.height(); ++r) {
        const QRgb* p = reinterpret_cast<const QRgb*>(x.constScanLine(r));
        const QRgb* q = reinterpret_cast<const QRgb*>(y.constScanLine(r));
        for (int c = 0; c < x.width(); ++c) {
            const int d = qMax(qMax(qAbs(qRed(p[c]) - qRed(q[c])), qAbs(qGreen(p[c]) - qGreen(q[c]))),
                               qMax(qAbs(qBlue(p[c]) - qBlue(q[c])), qAbs(qAlpha(p[c]) - qAlpha(q[c]))));
            if (d > 3) ++off;
        }
    }
    return off <= qint64(x.width()) * x.height() / 200; // at most 0.5 % of the pixels
}

void writeBytes(const QString& rel, const QByteArray& bytes, bool same)
{
    if (same) return;
    g_changed << rel;
    if (g_check) return;
    const QString path = QDir(g_root).filePath(rel);
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile f(path);
    if (!f.open(QIODevice::WriteOnly) || f.write(bytes) != bytes.size()) {
        std::fprintf(stderr, "cannot write %s\n", qPrintable(path));
        std::exit(2);
    }
}

void writePng(const QString& rel, const QImage& img)
{
    const QImage old(QDir(g_root).filePath(rel));
    writeBytes(rel, pngBytes(img), !old.isNull() && samePixels(old, img));
}

void writeText(const QString& rel, const QByteArray& text)
{
    QFile f(QDir(g_root).filePath(rel));
    const bool same = f.open(QIODevice::ReadOnly) && f.readAll() == text;
    writeBytes(rel, text, same);
}

// A Windows .ico with one PNG entry per size (Vista+ format).
QByteArray icoBytes(const std::vector<QImage>& images)
{
    std::vector<QByteArray> pngs;
    for (const QImage& img : images) pngs.push_back(pngBytes(img));
    QByteArray out(6 + 16 * int(images.size()), '\0');
    qToLittleEndian<quint16>(0, out.data());
    qToLittleEndian<quint16>(1, out.data() + 2);
    qToLittleEndian<quint16>(quint16(images.size()), out.data() + 4);
    quint32 offset = quint32(out.size());
    for (size_t i = 0; i < images.size(); ++i) {
        char* e = out.data() + 6 + 16 * int(i);
        const int s = images[i].width();
        e[0] = char(s >= 256 ? 0 : s);
        e[1] = char(s >= 256 ? 0 : s);
        e[2] = 0;
        e[3] = 0;
        qToLittleEndian<quint16>(1, e + 4);  // planes
        qToLittleEndian<quint16>(32, e + 6); // bits per pixel
        qToLittleEndian<quint32>(quint32(pngs[i].size()), e + 8);
        qToLittleEndian<quint32>(offset, e + 12);
        offset += quint32(pngs[i].size());
    }
    for (const QByteArray& p : pngs) out += p;
    return out;
}

// The .ico gets the same tolerance as the PNGs: its entries are PNGs, and a byte compare failed on
// the Ubuntu 24.04 CI runner (Qt 6.4: a hair different rasterising and PNG compression) although
// every entry was the same picture. Same layout (count, sizes) and same pixels per entry.
bool sameIco(const QByteArray& old, const std::vector<QImage>& images)
{
    if (old.size() < 6) return false;
    const uchar* d = reinterpret_cast<const uchar*>(old.constData());
    if (qFromLittleEndian<quint16>(d) != 0 || qFromLittleEndian<quint16>(d + 2) != 1) return false;
    if (qFromLittleEndian<quint16>(d + 4) != images.size()) return false;
    if (old.size() < 6 + 16 * int(images.size())) return false;
    for (size_t i = 0; i < images.size(); ++i) {
        const uchar* e = d + 6 + 16 * int(i);
        const int s = images[i].width();
        if (e[0] != uchar(s >= 256 ? 0 : s) || e[1] != uchar(s >= 256 ? 0 : s)) return false;
        const quint32 len = qFromLittleEndian<quint32>(e + 8), at = qFromLittleEndian<quint32>(e + 12);
        if (quint64(at) + len > quint64(old.size())) return false;
        const QImage entry = QImage::fromData(old.mid(int(at), int(len)), "PNG");
        if (entry.isNull() || !samePixels(entry, images[i])) return false;
    }
    return true;
}

QByteArray strokeIcon(const QByteArray& d, const char* colour, double width)
{
    return QByteArray("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"24\" height=\"24\">"
                      "<path d=\"") + d + "\" fill=\"none\" stroke=\"" + colour + "\" stroke-width=\"" +
           QByteArray::number(width) + "\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>";
}

} // namespace

int main(int argc, char** argv)
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QGuiApplication app(argc, argv);
    if (argc < 2) {
        std::fprintf(stderr, "usage: icon_generator <downloadforge root> [--check]\n");
        return 2;
    }
    g_root = QString::fromLocal8Bit(argv[1]);
    g_check = argc > 2 && QByteArray(argv[2]) == "--check";
    if (!QImageReader::supportedImageFormats().contains("svg")) {
        std::fprintf(stderr, "Qt SVG image plugin not found (qt6-svg-plugins): skipped\n");
        return 77;
    }

    // The master, and the variants derived from it.
    QByteArray master = readFile(QDir(g_root).filePath("design/canvas/logo.svg"));
    {
        QString s = QString::fromUtf8(master);
        s.remove(QRegularExpression("<metadata>.*</metadata>", QRegularExpression::DotMatchesEverythingOption));
        s.remove(QStringLiteral(" xmlns:c2pa=\"http://c2pa.org/manifest\""));
        master = s.toUtf8();
    }
    const QString masterText = QString::fromUtf8(master);
    // Without the letters (<= 24 px and the tray): drop the "DF" group.
    QString glyphText = masterText;
    glyphText.remove(QRegularExpression("<g transform=\"translate\\(112 112\\)[^>]*>.*?</g>",
                                        QRegularExpression::DotMatchesEverythingOption));
    const QByteArray glyph = glyphText.toUtf8();
    if (glyph == master) {
        std::fprintf(stderr, "logo.svg changed shape: the DF group was not found\n");
        return 2;
    }
    // Android adaptive icon: the tile (full bleed) and the mark inside the 66 % safe zone.
    const int tileStart = masterText.indexOf(QStringLiteral("<rect"));
    const int tileEnd = masterText.indexOf(QStringLiteral("/>"), tileStart) + 2;
    const int svgOpenEnd = masterText.indexOf(QLatin1Char('>'), masterText.indexOf(QStringLiteral("<svg"))) + 1;
    const QString head = masterText.left(svgOpenEnd);
    const QString defs = masterText.mid(svgOpenEnd, tileStart - svgOpenEnd);
    const QString mark = masterText.mid(tileEnd, masterText.lastIndexOf(QStringLiteral("</svg>")) - tileEnd);
    const QByteArray background = (head + defs + QStringLiteral("<rect width=\"256\" height=\"256\" fill=\"url(#bgx)\"/></svg>")).toUtf8();
    const QByteArray foreground = (head + defs + QStringLiteral("<g transform=\"translate(128 128) scale(0.72) translate(-136 -136)\">") +
                                   mark + QStringLiteral("</g></svg>")).toUtf8();

    const auto logoAt = [&](int size) { return render(size <= 24 ? glyph : master, size); };

    // App icon sizes, the master PNG, the scalable copy for the Linux package.
    writePng("assets/branding/app-logo.png", render(master, 1024));
    writeText("assets/branding/app-logo.svg", master);
    for (int s : {16, 24, 32, 48, 64, 128, 256, 512}) {
        writePng(QStringLiteral("assets/branding/hicolor/%1x%1/downloadforge.png").arg(s), logoAt(s));
    }
    // Windows .ico (installer, shortcuts).
    {
        std::vector<QImage> sizes;
        for (int s : {16, 24, 32, 48, 64, 128, 256}) sizes.push_back(logoAt(s));
        const QByteArray ico = icoBytes(sizes);
        QFile old(QDir(g_root).filePath("assets/branding/app-logo.ico"));
        writeBytes("assets/branding/app-logo.ico", ico, old.open(QIODevice::ReadOnly) && sameIco(old.readAll(), sizes));
    }
    // Browser extension (manifest names) and the source pack.
    for (int s : {16, 32, 48, 128}) {
        writePng(QStringLiteral("extension/icons/icon%1.png").arg(s), logoAt(s));
        writePng(QStringLiteral("assets/extension-icons/icon-%1.png").arg(s), logoAt(s));
    }
    // Android launcher: legacy icons and the adaptive layers per density.
    const struct { const char* dir; int legacy; int layer; } densities[] = {
        {"mdpi", 48, 108}, {"hdpi", 72, 162}, {"xhdpi", 96, 216}, {"xxhdpi", 144, 324}, {"xxxhdpi", 192, 432},
    };
    for (const auto& d : densities) {
        const QString dir = QStringLiteral("android/app/src/main/res/mipmap-%1/").arg(QLatin1String(d.dir));
        writePng(dir + "ic_launcher.png", render(master, d.legacy));
        writePng(dir + "ic_launcher_foreground.png", render(foreground, d.layer));
        writePng(dir + "ic_launcher_background.png", render(background, d.layer));
    }
    // The logo inside the app (headers of boards "MobDownloads", "MobShare", "MobWidget").
    writePng("android/app/src/main/res/drawable-nodpi/df_logo.png", render(master, 144));
    writeText("android/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml",
              "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
              "<!-- GENERATED by desktop/tools/icon_generator from design/canvas/logo.svg. Do not edit. -->\n"
              "<adaptive-icon xmlns:android=\"http://schemas.android.com/apk/res/android\">\n"
              "    <background android:drawable=\"@mipmap/ic_launcher_background\" />\n"
              "    <foreground android:drawable=\"@mipmap/ic_launcher_foreground\" />\n"
              "    <monochrome android:drawable=\"@mipmap/ic_launcher_foreground\" />\n"
              "</adaptive-icon>\n");

    // Tray states (board "BrandIcons"): idle grey arrow, downloading accent arrow, paused amber bars.
    const QByteArray arrow = "M12 4v11M7 11l5 5 5-5M5 20h14";
    writePng("assets/branding/tray-idle.png", render(strokeIcon(arrow, ThemeTokens::kDark.muted, 2.4), 64));
    writePng("assets/branding/tray-downloading.png", render(strokeIcon(arrow, ThemeTokens::kDark.active, 2.4), 64));
    writePng("assets/branding/tray-paused.png", render(strokeIcon("M8 5v14M16 5v14", ThemeTokens::kDark.warningText, 2.4), 64));

    // UI icon masks (white, tinted at run time).
    const QDir icons(QDir(g_root).filePath("design/icons"));
    for (const QString& name : icons.entryList({QStringLiteral("*.svg")}, QDir::Files, QDir::Name)) {
        writePng(QStringLiteral("assets/icons/%1.png").arg(QFileInfo(name).completeBaseName()),
                 render(readFile(icons.filePath(name)), 48));
    }

    for (const QString& f : g_changed) std::printf("%s %s\n", g_check ? "differs:" : "wrote:", qPrintable(f));
    if (g_check && !g_changed.isEmpty()) {
        std::fprintf(stderr, "%lld file(s) differ from the masters: run icon_generator\n", qint64(g_changed.size()));
        return 1;
    }
    std::printf("%s\n", g_changed.isEmpty() ? "all icons up to date" : "icons written");
    return 0;
}

#include "AppTheme.h"
#include "ThemeTokens.h"

#include <QApplication>
#include <QColor>
#include <QFont>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QPalette>
#include <QStyleFactory>
#include <QStyleHints>
#include <QFileInfo>
#include <QHash>
#include <QImage>
#include <QPixmap>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QStyle>
#include <QTemporaryDir>
#include <QWidget>
#include <utility>

// Qt::ColorScheme and QStyleHints::colorSchemeChanged arrived in Qt 6.5; Ubuntu 24.04 (the CI
// runner and the .deb's target) has Qt 6.4.
#define DF_HAS_COLOR_SCHEME (QT_VERSION >= QT_VERSION_CHECK(6, 5, 0))

namespace {

Appearance g_appearance = Appearance::Dark;
#if DF_HAS_COLOR_SCHEME
bool g_followingOs = false;
#endif
const ThemeTokens::Colours* g_colours = &ThemeTokens::kDark;
#if DF_HAS_COLOR_SCHEME
// The OS scheme from the last colorSchemeChanged signal (Unknown until one arrives).
Qt::ColorScheme g_osScheme = Qt::ColorScheme::Unknown;
#else
// Qt < 6.5 has no colour-scheme API (Ubuntu 24.04 ships Qt 6.4): the platform palette, read once
// before the token palette replaces it, decides System. -1 = not read yet, 0 = light, 1 = dark.
int g_osDarkFromPalette = -1;
#endif
QStringList g_bundledFonts;

QPalette paletteFor(const ThemeTokens::Colours& c)
{
    QPalette p;
    p.setColor(QPalette::Window, QColor(c.background));
    p.setColor(QPalette::WindowText, QColor(c.text));
    p.setColor(QPalette::Base, QColor(c.surface));
    p.setColor(QPalette::AlternateBase, QColor(c.raised));
    p.setColor(QPalette::ToolTipBase, QColor(c.raised));
    p.setColor(QPalette::ToolTipText, QColor(c.text));
    p.setColor(QPalette::PlaceholderText, QColor(c.muted));
    p.setColor(QPalette::Text, QColor(c.text));
    p.setColor(QPalette::Button, QColor(c.raised));
    p.setColor(QPalette::ButtonText, QColor(c.text));
    p.setColor(QPalette::BrightText, QColor(c.dangerText));
    p.setColor(QPalette::Link, QColor(c.active));
    p.setColor(QPalette::Highlight, QColor(c.primary));
    p.setColor(QPalette::HighlightedText, QColor(c.onPrimary));
    p.setColor(QPalette::Mid, QColor(c.border));
    for (auto role : {QPalette::Text, QPalette::WindowText, QPalette::ButtonText})
        p.setColor(QPalette::Disabled, role, QColor(c.muted));
    return p;
}

// The app style sheet. `@name` is a token colour, `@radius` the control radius. Dialogs get
// their look from here (dialog = surface, fields = background, secondary buttons = raised, the
// accent button = primary), so an open dialog follows a theme switch. Widgets opt in through
// dynamic properties: `accent` (the dialog's main button), `dfRole` (status text colour) and
// `dfChip` (checkable filter chips).
const char* const kStyleTemplate = R"QSS(
QToolBar { background-color: transparent; border: none; padding: 0px; spacing: 4px; }
QToolButton { color: @muted; font-size: 12px; padding: 4px 8px; border: 1px solid transparent; border-radius: @radiuspx; }
QToolButton:hover { background-color: @raised; color: @text; }
QToolButton[dfChip="true"] { background-color: @raised; color: @text; border: 1px solid @border; border-radius: 10px; padding: 2px 10px; font-size: 11px; }
QToolButton[dfChip="true"]:hover { border-color: @active; }
QToolButton[dfChip="true"]:checked { background-color: @selection; border-color: @primary; color: @text; font-weight: bold; }
QTreeWidget { background-color: @background; border: 1px solid @border; font-size: 13px; }
QTreeWidget::item:selected { background-color: @selection; color: @text; }
QTreeWidget#categoryTree { background-color: transparent; border: none; outline: none; color: @muted; }
QTreeWidget#categoryTree::item { min-height: 36px; border-radius: 10px; padding-left: 4px; }
QTreeWidget#categoryTree::item:selected { background-color: @selection; color: @text; }
QTreeWidget#categoryTree::item:hover:!selected { background-color: @raised; color: @text; }
QTreeWidget#categoryTree::branch { background: transparent; image: none; border: none; }
QTableView { background-color: @background; alternate-background-color: @surface; gridline-color: @border; border: 1px solid @border; color: @text; }
QTableView::item:selected { background-color: @selection; color: @text; }
QHeaderView::section { background-color: @background; color: @muted; border: none; border-bottom: 1px solid @border; padding: 10px 8px; font-family: "@fontMono", monospace; font-size: 11px; font-weight: 500; }
QStatusBar { background-color: @backgroundDeep; color: @muted; border-top: 1px solid @border; padding: 4px 16px; }
QStatusBar::item { border: none; }
QStatusBar QLabel { padding: 0px 8px; }
QProgressBar { background-color: @raised; border: 1px solid @border; border-radius: @radiuspx; text-align: center; color: @text; font-weight: bold; }
QProgressBar::chunk { background-color: @primary; border-radius: @radiuspx; }
QScrollBar:vertical { background: transparent; width: 10px; margin: 2px; }
QScrollBar:horizontal { background: transparent; height: 10px; margin: 2px; }
QScrollBar::handle:vertical { background-color: @muted; border-radius: 3px; min-height: 24px; }
QScrollBar::handle:horizontal { background-color: @muted; border-radius: 3px; min-width: 24px; }
QScrollBar::handle:hover { background-color: @text; }
QScrollBar::add-line, QScrollBar::sub-line { width: 0px; height: 0px; border: none; background: none; }
QScrollBar::add-page, QScrollBar::sub-page { background: none; }
QToolTip { background-color: @raised; color: @text; border: 1px solid @border; padding: 4px; }
QMenu { background-color: @surface; color: @text; border: 1px solid @border; border-radius: @radiuspx; padding: 4px; }
QMenu::item { padding: 6px 22px; border-radius: 8px; }
QMenu::item:selected { background-color: @selection; color: @text; }
QMenu::item:disabled { color: @muted; }
QMenu::separator { height: 1px; background-color: @border; margin: 4px 8px; }

QDialog, QWizard { background-color: @surface; color: @text; font-size: 13px; }
QGroupBox { color: @active; font-weight: bold; border: 1px solid @border; border-radius: @radiuspx; margin-top: 12px; padding-top: 10px; }
QGroupBox::title { subcontrol-origin: margin; left: 12px; padding: 0 4px; }
QLineEdit, QSpinBox, QDoubleSpinBox, QTimeEdit, QDateTimeEdit, QTextEdit, QPlainTextEdit {
    background-color: @background; color: @text; border: 1px solid @border; border-radius: @radiuspx;
    padding: 5px 8px; selection-background-color: @primary; selection-color: @onPrimary; }
QComboBox { background-color: @raised; color: @text; border: 1px solid @border; border-radius: @radiuspx; padding: 5px 10px; }
QComboBox::drop-down { subcontrol-origin: padding; subcontrol-position: center right; width: 22px; border: none; background: transparent; }
QSpinBox::up-button, QSpinBox::down-button, QDoubleSpinBox::up-button, QDoubleSpinBox::down-button,
QTimeEdit::up-button, QTimeEdit::down-button, QDateTimeEdit::up-button, QDateTimeEdit::down-button {
    subcontrol-origin: border; width: 20px; border: none; background: transparent; }
QSpinBox::up-button, QDoubleSpinBox::up-button, QTimeEdit::up-button, QDateTimeEdit::up-button { subcontrol-position: top right; margin-top: 2px; }
QSpinBox::down-button, QDoubleSpinBox::down-button, QTimeEdit::down-button, QDateTimeEdit::down-button { subcontrol-position: bottom right; margin-bottom: 2px; }
QComboBox::down-arrow, QSpinBox::down-arrow, QDoubleSpinBox::down-arrow, QTimeEdit::down-arrow, QDateTimeEdit::down-arrow { image: url(@arrowDown); width: 10px; height: 6px; }
QSpinBox::up-arrow, QDoubleSpinBox::up-arrow, QTimeEdit::up-arrow, QDateTimeEdit::up-arrow { image: url(@arrowUp); width: 10px; height: 6px; }
QComboBox::down-arrow:disabled, QSpinBox::down-arrow:disabled, QTimeEdit::down-arrow:disabled { image: url(@arrowDownOff); }
QSpinBox::up-arrow:disabled, QTimeEdit::up-arrow:disabled { image: url(@arrowUpOff); }
QComboBox QAbstractItemView { background-color: @surface; color: @text; border: 1px solid @border; selection-background-color: @selection; selection-color: @text; }
QLineEdit:focus, QSpinBox:focus, QDoubleSpinBox:focus, QTimeEdit:focus, QDateTimeEdit:focus, QTextEdit:focus, QPlainTextEdit:focus, QComboBox:focus { border: 1px solid @primary; }
QLineEdit:disabled, QSpinBox:disabled, QComboBox:disabled, QTimeEdit:disabled { background-color: @backgroundDeep; color: @muted; }
QListWidget, QListView, QTableWidget, QTreeView { background-color: @background; color: @text; border: 1px solid @border; border-radius: @radiuspx; }
QListWidget::item:selected, QListView::item:selected { background-color: @selection; color: @text; }
QCheckBox, QRadioButton { color: @text; spacing: 8px; }
QCheckBox:disabled, QRadioButton:disabled { color: @muted; }
QCheckBox::indicator, QAbstractItemView::indicator { width: 16px; height: 16px; border: 1px solid @muted; border-radius: 4px; background-color: @background; }
QCheckBox::indicator:checked, QAbstractItemView::indicator:checked { background-color: @primary; border-color: @primary; image: url(@tick); }
QCheckBox::indicator:disabled, QAbstractItemView::indicator:disabled { background-color: @backgroundDeep; border-color: @border; }
QTabWidget::pane { border: 1px solid @border; background-color: @surface; border-radius: @radiuspx; top: -1px; }
QTabBar::tab { background-color: @raised; color: @muted; border: 1px solid @border; border-bottom: none; border-top-left-radius: 8px; border-top-right-radius: 8px; padding: 6px 14px; margin-right: 2px; }
QTabBar::tab:selected { background-color: @surface; color: @active; font-weight: bold; border-bottom: 2px solid @primary; }
QTabBar::tab:hover:!selected { color: @text; }
QPushButton { background-color: @raised; color: @text; border: 1px solid @border; border-radius: @radiuspx; padding: 6px 16px; font-weight: 500; }
QPushButton:hover { border-color: @active; }
QPushButton:pressed { background-color: @selection; }
QPushButton[accent="true"] { background-color: @primary; color: @onPrimary; border: 1px solid @primary; font-weight: bold; }
QPushButton[accent="true"]:hover { border-color: @secondary; }
QPushButton[accent="true"]:pressed { border-color: @active; }
QPushButton[danger="true"] { background-color: transparent; color: @dangerText; border: 1px solid @dangerText; }
QPushButton[danger="true"]:hover { background-color: @raised; }
QPushButton[dangerFill="true"] { background-color: @dangerText; color: @background; border: 1px solid @dangerText; font-weight: bold; }
QPushButton[dangerFill="true"]:hover { border-color: @text; }
QPushButton:disabled, QPushButton[accent="true"]:disabled, QPushButton[danger="true"]:disabled, QPushButton[dangerFill="true"]:disabled { background-color: @backgroundDeep; color: @muted; border: 1px solid @border; }


QFrame[dfHeader="true"] { border: none; border-bottom: 1px solid @border; }
QFrame[dfFooter="true"] { border: none; border-top: 1px solid @border; }
QFrame[dfCard="true"] { background-color: @background; border: 1px solid @border; border-radius: @radiuspx; }
QLabel[dfCaps="true"] { color: @muted; font-family: "@fontMono", monospace; font-size: 11px; font-weight: 500; }
QLabel[dfValue="true"] { font-family: "@fontMono", monospace; font-size: 15px; font-weight: 600; }
QLabel[dfTitle="true"] { font-size: 18px; font-weight: bold; }
QLabel[dfHero="true"] { font-size: 56px; font-weight: bold; }
QLabel[dfHeroUnit="true"] { color: @muted; font-size: 28px; font-weight: bold; }
QLabel[dfPill="success"] { background-color: @successBg; color: @successText; border-radius: 12px; font-weight: bold; }
QLabel[dfPill="danger"] { background-color: @raised; color: @dangerText; border-radius: 12px; font-weight: bold; }
QLabel[dfDoneIcon="true"] { background-color: @successBg; color: @successText; border-radius: 20px; font-size: 28px; font-weight: bold; }
QFrame[dfDoneBar="true"] { background-color: @primary; border: none; border-radius: 3px; }
QListWidget#optionsNav { background-color: @backgroundDeep; border: none; border-right: 1px solid @border; border-radius: 0px; padding: 12px; outline: none; }
QListWidget#optionsNav::item { color: @text; min-height: 44px; padding: 0px 14px; border-radius: @radiuspx; margin-bottom: 2px; }
QListWidget#optionsNav::item:selected { background-color: @selection; color: @text; }
QListWidget#optionsNav::item:hover:!selected { background-color: @raised; }
QPushButton[dfThemeCard="true"] { background-color: @background; border: 2px solid @border; border-radius: @radiuspx; padding: 0px; }
QPushButton[dfThemeCard="true"]:checked { border-color: @primary; }
QPushButton[dfThemeCard="true"]:hover { border-color: @active; }
QLabel[dfTitle="true"]#lblPageTitle { font-size: 18px; }
QFrame[dfSide="true"] { background-color: @backgroundDeep; border: none; border-right: 1px solid @border; }
QListWidget[dfSideList="true"] { background-color: transparent; border: none; border-radius: 0px; padding: 0px; outline: none; }
QPushButton[dfDashed="true"] { background-color: transparent; color: @active; border: 1px dashed @border; }
QPushButton[dfDashed="true"]:hover { border-color: @active; }
QPushButton[dfDashed="true"]:disabled { background-color: @backgroundDeep; color: @muted; border: 1px dashed @border; }
QToolButton[dfDay="true"] { min-width: 40px; max-width: 40px; min-height: 40px; max-height: 40px; padding: 0px; border-radius: 14px; background-color: @raised; color: @text; border: 1px solid @border; font-weight: 600; }
QToolButton[dfDay="true"]:checked { background-color: @primary; color: @onPrimary; border-color: @primary; }
QToolButton[dfDay="true"]:hover { border-color: @active; }
QToolButton[dfFilter="true"] { min-height: 30px; max-height: 30px; padding: 0px 14px; border-radius: 15px; background-color: @raised; color: @text; border: 1px solid @raised; font-weight: 600; }
QToolButton[dfFilter="true"]:checked { background-color: @primary; color: @onPrimary; border-color: @primary; }
QToolButton[dfFilter="true"]:hover:!checked { border-color: @active; }
QFrame[dfRule="true"] { background-color: @border; border: none; min-height: 1px; max-height: 1px; }
QLabel[dfNote="success"] { background-color: @successBg; color: @successText; border-radius: @radiuspx; padding: 10px 14px; }
QLabel[dfNote="muted"] { background-color: @raised; color: @muted; border-radius: @radiuspx; padding: 10px 14px; }
QLabel[dfNote="warning"] { background-color: @warningBg; color: @warningText; border-radius: @radiuspx; padding: 10px 14px; }
QLabel[dfMono="true"] { font-family: "@fontMono", monospace; font-size: 12px; }
QFrame[dfStep="on"] { background-color: @primary; border: none; border-radius: 3px; }
QFrame[dfStep="off"] { background-color: @border; border: none; border-radius: 3px; }
QFrame[dfHeroPanel="true"] { border: none; background: qlineargradient(x1: 0, y1: 0, x2: 1, y2: 1, stop: 0 @hero, stop: 1 @background); }
QLabel[dfStepNumber="true"] { background-color: @raised; color: @text; border-radius: 16px; font-weight: bold; }
QPushButton[dfThemeChoice="true"]:checked { border: 2px solid @primary; }
QFrame[dfPill="true"] { background-color: @surface; border: 1px solid @border; border-radius: 18px; }
QFrame[dfPill="true"] QLineEdit { background: transparent; border: none; padding: 0px; font-size: 14px; }
QPushButton[dfRound="true"] { border-radius: 16px; padding: 0px; }
QLineEdit#searchPill { background-color: @surface; border-radius: 16px; padding: 8px 12px; margin: 4px 8px; min-width: 260px; }
QFrame[dfDiskCard="true"] { background-color: @surface; border: 1px solid @border; border-radius: 16px; }
QPushButton[dfPillButton="true"] { background-color: @primary; color: @onPrimary; border: 1px solid @primary; border-radius: 16px; font-weight: 600; }
QMenuBar { background-color: @background; color: @muted; padding: 4px 12px; }
QMenuBar::item { padding: 6px 10px; border-radius: 8px; background: transparent; }
QMenuBar::item:selected { background-color: @raised; color: @text; }
QLabel[dfBadge="true"] { background-color: @raised; color: @warningText; border-radius: @radiuspx; font-family: "@fontMono", monospace; font-size: 13px; font-weight: 600; }

*[dfRole="muted"] { color: @muted; }
*[dfRole="success"] { color: @successText; }
*[dfRole="warning"] { color: @warningText; }
*[dfRole="danger"] { color: @dangerText; }
*[dfRole="accent"] { color: @active; }
QLabel[dfBanner="danger"] { background-color: @raised; color: @dangerText; font-weight: bold; padding: 8px; border-bottom: 2px solid @dangerText; }
QLabel[dfDrop="idle"] { background-color: @surface; color: @active; border: 2px dashed @active; border-radius: @radiuspx; font-weight: bold; font-size: 11px; }
QLabel[dfDrop="over"] { background-color: @selection; color: @text; border: 2px solid @primary; border-radius: @radiuspx; font-weight: bold; font-size: 11px; }
)QSS";

// A small arrow for combo and spin boxes in `colour`. Style sheets cannot tint an image, so the
// arrows are painted from the token colour and kept in a folder that lives as long as the app.
QString arrowImage(const char* colour, bool up)
{
    static QTemporaryDir dir;
    const QString path = dir.filePath(QStringLiteral("arrow-%1-%2.png")
                                          .arg(up ? QLatin1String("up") : QLatin1String("down"),
                                               QLatin1String(colour + 1)));
    if (!QFileInfo::exists(path)) {
        QImage img(20, 12, QImage::Format_ARGB32_Premultiplied); // 2x for sharp high-DPI arrows
        img.fill(Qt::transparent);
        QPainter p(&img);
        p.setRenderHint(QPainter::Antialiasing, true);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(colour));
        const QPolygonF down{{1, 1}, {19, 1}, {10, 11}};
        const QPolygonF upward{{1, 11}, {19, 11}, {10, 1}};
        p.drawPolygon(up ? upward : down);
        p.end();
        img.save(path);
    }
    return path;
}

// The tick of a checked box, in `colour` (drawn on `primary`), cached like the arrows.
QString tickImage(const char* colour)
{
    static QTemporaryDir dir;
    const QString path = dir.filePath(QStringLiteral("tick-%1.png").arg(QLatin1String(colour + 1)));
    if (!QFileInfo::exists(path)) {
        QImage img(32, 32, QImage::Format_ARGB32_Premultiplied); // 2x of the 16 px indicator
        img.fill(Qt::transparent);
        QPainter p(&img);
        p.setRenderHint(QPainter::Antialiasing, true);
        p.setPen(QPen(QColor(colour), 4.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        p.drawPolyline(QPolygonF{{7, 16.5}, {13.5, 23}, {25, 9.5}});
        p.end();
        img.save(path);
    }
    return path;
}

QString styleSheetFor(const ThemeTokens::Colours& c)
{
    const std::pair<const char*, const char*> tokens[] = {
        {"backgroundDeep", c.backgroundDeep}, {"background", c.background}, {"surface", c.surface},
        {"raised", c.raised}, {"border", c.border}, {"selection", c.selection}, {"text", c.text},
        {"muted", c.muted}, {"active", c.active}, {"warningText", c.warningText},
        {"successText", c.successText}, {"dangerText", c.dangerText}, {"successBg", c.successBg},
        {"warningBg", c.warningBg}, {"hero", c.hero}, {"primary", c.primary},
        {"secondary", c.secondary}, {"onPrimary", c.onPrimary},
    };
    QString sheet = QString::fromLatin1(kStyleTemplate);
    sheet.replace(QLatin1String("@tick"), tickImage(c.onPrimary));
    sheet.replace(QLatin1String("@arrowDownOff"), arrowImage(c.border, false));
    sheet.replace(QLatin1String("@arrowUpOff"), arrowImage(c.border, true));
    sheet.replace(QLatin1String("@arrowDown"), arrowImage(c.muted, false));
    sheet.replace(QLatin1String("@arrowUp"), arrowImage(c.muted, true));
    sheet.replace(QLatin1String("@radius"), QString::number(ThemeTokens::kRadiusControl));
    sheet.replace(QLatin1String("@fontMono"), QLatin1String(ThemeTokens::kFontMono));
    // Longest names first, so `@background` never eats the start of `@backgroundDeep`.
    for (const auto& [name, value] : tokens)
        sheet.replace(QLatin1Char('@') + QLatin1String(name), QLatin1String(value));
    return sheet;
}

} // namespace

Appearance appearanceFromSetting(const QString& value)
{
    const QString v = value.trimmed().toLower();
    if (v == QLatin1String("light")) return Appearance::Light;
    if (v == QLatin1String("system")) return Appearance::System;
    return Appearance::Dark;
}

namespace {

bool osPrefersDark()
{
#if DF_HAS_COLOR_SCHEME
    // An OS without a preference (Unknown) gets the brand default, Dark.
    const Qt::ColorScheme os = g_osScheme != Qt::ColorScheme::Unknown ? g_osScheme
                                                                     : QGuiApplication::styleHints()->colorScheme();
    return os != Qt::ColorScheme::Light;
#else
    if (g_osDarkFromPalette < 0) {
        const QColor window = QGuiApplication::palette().color(QPalette::Window);
        g_osDarkFromPalette = window.lightness() < 128 ? 1 : 0;
    }
    return g_osDarkFromPalette == 1;
#endif
}

} // namespace

bool appearanceIsDark(Appearance appearance)
{
    switch (appearance) {
    case Appearance::Dark: return true;
    case Appearance::Light: return false;
    case Appearance::System: break;
    }
    return osPrefersDark();
}

void applyAppTheme(QApplication& app, Appearance appearance)
{
    // Bundled fonts (SIL OFL, assets/fonts): loaded once, then the text font is the app font.
    static const bool fontsLoaded = []() {
        for (const char* path : {":/fonts/GoogleSansFlex.ttf", ":/fonts/SourceCodePro.ttf"}) {
            const int id = QFontDatabase::addApplicationFont(QString::fromLatin1(path));
            if (id >= 0) g_bundledFonts << QFontDatabase::applicationFontFamilies(id);
        }
        return true;
    }();
    Q_UNUSED(fontsLoaded);
    QFont font = app.font();
    font.setFamilies({QString::fromLatin1(ThemeTokens::kFontText), QStringLiteral("sans-serif")});
    app.setFont(font);

    g_appearance = appearance;
    // Read the OS preference before the token palette below replaces the platform's (Qt < 6.5).
    const bool osDark = osPrefersDark();
    Q_UNUSED(osDark);
    app.setStyle(QStyleFactory::create("Fusion"));
    const ThemeTokens::Colours& c = appearanceIsDark(appearance) ? ThemeTokens::kDark : ThemeTokens::kLight;
    g_colours = &c;
    app.setPalette(paletteFor(c));
    app.setStyleSheet(styleSheetFor(c));

    emit ThemeNotifier::instance()->changed();

#if DF_HAS_COLOR_SCHEME
    // Following a later OS change needs Qt 6.5; on older Qt, System is decided at start.
    if (!g_followingOs) {
        g_followingOs = true;
        QObject::connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, &app, [&app](Qt::ColorScheme scheme) {
            g_osScheme = scheme;
            if (g_appearance == Appearance::System) applyAppTheme(app, Appearance::System);
        });
    }
#endif
}

QIcon themedIcon(const QString& name)
{
    const ThemeTokens::Colours& c = currentThemeColours();
    static QHash<QString, QIcon> cache;
    const QString key = name + QLatin1Char('|') + QLatin1String(c.muted) + QLatin1String(c.text) + QLatin1String(c.border);
    if (const auto it = cache.constFind(key); it != cache.constEnd()) return *it;
    const QImage mask(QStringLiteral(":/icons/%1.png").arg(name));
    QIcon icon;
    if (mask.isNull()) return icon;
    const auto tinted = [&mask](const char* colour) {
        QImage out(mask.size(), QImage::Format_ARGB32_Premultiplied);
        out.fill(QColor(colour));
        QPainter p(&out);
        p.setCompositionMode(QPainter::CompositionMode_DestinationIn);
        p.drawImage(0, 0, mask);
        p.end();
        return QPixmap::fromImage(out);
    };
    icon.addPixmap(tinted(c.muted), QIcon::Normal);
    icon.addPixmap(tinted(c.text), QIcon::Active);
    icon.addPixmap(tinted(c.text), QIcon::Selected);
    icon.addPixmap(tinted(c.border), QIcon::Disabled);
    cache.insert(key, icon);
    return icon;
}

QIcon tintedIcon(const QString& name, const char* token)
{
    const ThemeTokens::Colours& c = currentThemeColours();
    const std::pair<const char*, const char*> table[] = {
        {"onPrimary", c.onPrimary}, {"active", c.active}, {"primary", c.primary}, {"text", c.text},
        {"muted", c.muted}, {"warningText", c.warningText}, {"dangerText", c.dangerText}, {"successText", c.successText},
    };
    const char* colour = c.text;
    for (const auto& [key, value] : table) if (qstrcmp(key, token) == 0) colour = value;
    const QImage mask(QStringLiteral(":/icons/%1.png").arg(name));
    if (mask.isNull()) return {};
    QImage out(mask.size(), QImage::Format_ARGB32_Premultiplied);
    out.fill(QColor(colour));
    QPainter p(&out);
    p.setCompositionMode(QPainter::CompositionMode_DestinationIn);
    p.drawImage(0, 0, mask);
    p.end();
    return QIcon(QPixmap::fromImage(out));
}

ThemeNotifier* ThemeNotifier::instance()
{
    static ThemeNotifier notifier;
    return &notifier;
}

QStringList bundledFontFamilies()
{
    return g_bundledFonts;
}

Appearance currentAppearance()
{
    return g_appearance;
}

const ThemeTokens::Colours& currentThemeColours()
{
    return *g_colours;
}

void setThemeRole(QWidget* w, const char* role)
{
    w->setProperty("dfRole", QString::fromLatin1(role));
    // A dynamic-property selector is only re-evaluated on a new polish.
    w->style()->unpolish(w);
    w->style()->polish(w);
    w->update();
}

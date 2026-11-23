#include "AppTheme.h"
#include "ThemeTokens.h"

#include <QApplication>
#include <QColor>
#include <QGuiApplication>
#include <QPalette>
#include <QStyleFactory>
#include <QStyleHints>

namespace {

Appearance g_appearance = Appearance::Dark;
bool g_followingOs = false;
// The OS scheme from the last colorSchemeChanged signal (Unknown until one arrives).
Qt::ColorScheme g_osScheme = Qt::ColorScheme::Unknown;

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

QString styleSheetFor(const ThemeTokens::Colours& c)
{
    const int r = ThemeTokens::kRadiusControl;
    return QStringLiteral(
        "QToolBar { background-color: %1; border-bottom: 1px solid %2; padding: 4px; spacing: 6px; }\n"
        "QToolButton { color: %3; font-weight: 500; padding: 4px 8px; border-radius: %9px; }\n"
        "QToolButton:hover { background-color: %4; border: 1px solid %5; }\n"
        "QTreeWidget { background-color: %6; border: 1px solid %2; font-size: 13px; }\n"
        "QTreeWidget::item:selected { background-color: %7; color: %3; }\n"
        "QTableView { background-color: %6; alternate-background-color: %1; gridline-color: %2; border: 1px solid %2; color: %3; }\n"
        "QTableView::item:selected { background-color: %7; color: %3; }\n"
        "QHeaderView::section { background-color: %1; color: %8; border: 1px solid %2; padding: 4px; font-weight: bold; }\n"
        "QStatusBar { background-color: %1; color: %8; border-top: 1px solid %2; }\n"
        "QProgressBar { background-color: %4; border: 1px solid %2; border-radius: %9px; text-align: center; color: %3; }\n"
        "QProgressBar::chunk { background-color: %10; border-radius: %9px; }\n")
        .arg(QLatin1String(c.surface), QLatin1String(c.border), QLatin1String(c.text),
             QLatin1String(c.raised), QLatin1String(c.active), QLatin1String(c.background),
             QLatin1String(c.selection), QLatin1String(c.muted))
        .arg(r)
        .arg(QLatin1String(c.primary));
}

} // namespace

Appearance appearanceFromSetting(const QString& value)
{
    const QString v = value.trimmed().toLower();
    if (v == QLatin1String("light")) return Appearance::Light;
    if (v == QLatin1String("system")) return Appearance::System;
    return Appearance::Dark;
}

bool appearanceIsDark(Appearance appearance)
{
    switch (appearance) {
    case Appearance::Dark: return true;
    case Appearance::Light: return false;
    case Appearance::System: break;
    }
    // An OS without a preference (Unknown) gets the brand default, Dark.
    const Qt::ColorScheme os = g_osScheme != Qt::ColorScheme::Unknown ? g_osScheme
                                                                     : QGuiApplication::styleHints()->colorScheme();
    return os != Qt::ColorScheme::Light;
}

void applyAppTheme(QApplication& app, Appearance appearance)
{
    g_appearance = appearance;
    app.setStyle(QStyleFactory::create("Fusion"));
    const ThemeTokens::Colours& c = appearanceIsDark(appearance) ? ThemeTokens::kDark : ThemeTokens::kLight;
    app.setPalette(paletteFor(c));
    app.setStyleSheet(styleSheetFor(c));

    if (!g_followingOs) {
        g_followingOs = true;
        QObject::connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, &app, [&app](Qt::ColorScheme scheme) {
            g_osScheme = scheme;
            if (g_appearance == Appearance::System) applyAppTheme(app, Appearance::System);
        });
    }
}

Appearance currentAppearance()
{
    return g_appearance;
}

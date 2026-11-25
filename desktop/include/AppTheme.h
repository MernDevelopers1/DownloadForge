#ifndef APPTHEME_H
#define APPTHEME_H

#include <QIcon>
#include <QObject>
#include <QString>
#include <QStringList>

#include "ThemeTokens.h"

class QApplication;
class QWidget;

// Phase 13 (P13-0): the app's look comes from design/tokens.json (generated ThemeTokens.h).
enum class Appearance { Dark, Light, System };

// "dark" | "light" | "system" (the `appearance.theme` setting); anything else is Dark.
Appearance appearanceFromSetting(const QString& value);

// True when `appearance` shows the dark colours (System asks the OS colour scheme).
bool appearanceIsDark(Appearance appearance);

// Applies the Fusion style, the token palette and the global style sheet. With System, the app
// follows later OS colour-scheme changes too.
void applyAppTheme(QApplication& app, Appearance appearance = Appearance::Dark);

// The font families loaded from the app's resources (Google Sans Flex, Source Code Pro; loaded
// once, by the first applyAppTheme). Empty until then.
QStringList bundledFontFamilies();

// A UI icon from assets/icons (a white mask generated from design/icons/<name>.svg), tinted from
// the current tokens: normal = muted, active/selected = text, disabled = border.
QIcon themedIcon(const QString& name);

// The same mask in one token colour ("onPrimary", "active", ...), for icons on coloured surfaces.
QIcon tintedIcon(const QString& name, const char* token);

// Emits changed() after every applyAppTheme, so widgets can re-tint their icons.
class ThemeNotifier : public QObject {
    Q_OBJECT
public:
    static ThemeNotifier* instance();
signals:
    void changed();
};

// The appearance last passed to applyAppTheme.
Appearance currentAppearance();

// The token colours on screen now (Dark until applyAppTheme runs). Painters and models read
// this at paint time, so they follow a theme switch.
const ThemeTokens::Colours& currentThemeColours();

// Gives `w` a text role from the app style sheet ("muted", "success", "warning", "danger",
// "accent"; empty clears it) and re-polishes it so the change shows at once.
void setThemeRole(QWidget* w, const char* role);

#endif // APPTHEME_H

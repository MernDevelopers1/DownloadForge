#ifndef APPTHEME_H
#define APPTHEME_H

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

// The appearance last passed to applyAppTheme.
Appearance currentAppearance();

// The token colours on screen now (Dark until applyAppTheme runs). Painters and models read
// this at paint time, so they follow a theme switch.
const ThemeTokens::Colours& currentThemeColours();

// Gives `w` a text role from the app style sheet ("muted", "success", "warning", "danger",
// "accent"; empty clears it) and re-polishes it so the change shows at once.
void setThemeRole(QWidget* w, const char* role);

#endif // APPTHEME_H

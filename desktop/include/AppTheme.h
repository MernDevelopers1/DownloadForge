#ifndef APPTHEME_H
#define APPTHEME_H

#include <QString>

class QApplication;

// Phase 13 (P13-0): the app's look comes from design/tokens.json (generated ThemeTokens.h).
enum class Appearance { Dark, Light, System };

// "dark" | "light" | "system" (the `appearance.theme` setting); anything else is Dark.
Appearance appearanceFromSetting(const QString& value);

// True when `appearance` shows the dark colours (System asks the OS colour scheme).
bool appearanceIsDark(Appearance appearance);

// Applies the Fusion style, the token palette and the global style sheet. With System, the app
// follows later OS colour-scheme changes too.
void applyAppTheme(QApplication& app, Appearance appearance = Appearance::Dark);

// The appearance last passed to applyAppTheme.
Appearance currentAppearance();

#endif // APPTHEME_H

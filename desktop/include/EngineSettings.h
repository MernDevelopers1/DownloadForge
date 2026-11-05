#ifndef ENGINESETTINGS_H
#define ENGINESETTINGS_H

#include <QString>
#include <downloadforge.h>

// Thin helpers over df_setting_get / df_setting_set (contract A5.17: every option lives in the
// engine's settings SCHEMA; nothing in SCHEMA is kept in QSettings).
namespace EngineSettings {

// Reads a setting, growing the buffer for long values (e.g. categories.custom).
// Returns `fallback` when there is no engine or the key is unknown.
QString get(df_engine_handle_t engine, const char* key, const QString& fallback = QString());
bool getBool(df_engine_handle_t engine, const char* key, bool fallback);
// Returns the df_setting_set code (DF_OK, DF_ERR_ENGINE for an invalid value, DF_ERR_NOT_FOUND).
int set(df_engine_handle_t engine, const char* key, const QString& value);

// "downloads.default_directory", or the OS Downloads folder when it is empty.
QString defaultDirectory(df_engine_handle_t engine);
// The folder configured for a category: a user-defined category's own folder, or
// "paths.category.<name>" for a built-in one. Empty when none is set.
QString folderForCategory(df_engine_handle_t engine, const QString& category);
// folderForCategory(), falling back to defaultDirectory().
QString destinationFor(df_engine_handle_t engine, const QString& category);
// Stores `dir` as the category's folder (built-in: its paths.category key; user-defined: the
// category entry inside categories.custom). Returns false for "Other" or on a write error.
bool rememberFolderForCategory(df_engine_handle_t engine, const QString& category, const QString& dir);

} // namespace EngineSettings

#endif // ENGINESETTINGS_H

#include "EngineSettings.h"

#include "AppPaths.h"
#include "Categories.h"

#include <QByteArray>
#include <QDir>
#include <QStringList>

namespace EngineSettings {

namespace {
const QStringList kBuiltInCategories = {"Compressed", "Documents", "Music", "Programs", "Video"};

QString builtInKey(const QString& category)
{
    for (const QString& c : kBuiltInCategories) {
        if (c.compare(category, Qt::CaseInsensitive) == 0) {
            return QStringLiteral("paths.category.") + c.toLower();
        }
    }
    return QString();
}
} // namespace

QString get(df_engine_handle_t engine, const char* key, const QString& fallback)
{
    if (!engine || !key) return fallback;
    // df_setting_get fails (DF_ERR_ENGINE) rather than truncating when the buffer is too small.
    for (int size : {1024, 64 * 1024, 4 * 1024 * 1024}) {
        QByteArray buf(size, '\0');
        const int rc = df_setting_get(engine, key, buf.data(), static_cast<uint32_t>(buf.size()));
        if (rc == DF_OK) return QString::fromUtf8(buf.constData());
        if (rc != DF_ERR_ENGINE) return fallback;
    }
    return fallback;
}

bool getBool(df_engine_handle_t engine, const char* key, bool fallback)
{
    const QString v = get(engine, key, fallback ? "true" : "false").trimmed().toLower();
    if (v == "true") return true;
    if (v == "false") return false;
    return fallback;
}

int set(df_engine_handle_t engine, const char* key, const QString& value)
{
    if (!engine || !key) return DF_ERR_NULL_PTR;
    return df_setting_set(engine, key, value.toUtf8().constData());
}

QString defaultDirectory(df_engine_handle_t engine)
{
    const QString dir = get(engine, "downloads.default_directory").trimmed();
    return dir.isEmpty() ? AppPaths::downloadsDir() : dir;
}

QString folderForCategory(df_engine_handle_t engine, const QString& category)
{
    if (category.isEmpty()) return QString();
    const QString custom = CategoryManager::instance().defaultFolderForCategory(category).trimmed();
    if (!custom.isEmpty()) return custom;
    const QString key = builtInKey(category);
    // Like IDM (user request 2026-11-15): with no folder set, each type has its own folder under
    // the download folder (Video, Music, Documents, Compressed, Programs); the rest go to General.
    if (key.isEmpty()) return QDir(defaultDirectory(engine)).filePath(QStringLiteral("General"));
    const QString set = get(engine, key.toUtf8().constData()).trimmed();
    if (!set.isEmpty()) return set;
    for (const QString& c : kBuiltInCategories) {
        if (c.compare(category, Qt::CaseInsensitive) == 0) return QDir(defaultDirectory(engine)).filePath(c);
    }
    return QString();
}

QString destinationFor(df_engine_handle_t engine, const QString& category)
{
    const QString dir = folderForCategory(engine, category);
    return dir.isEmpty() ? defaultDirectory(engine) : dir;
}

bool rememberFolderForCategory(df_engine_handle_t engine, const QString& category, const QString& dir)
{
    if (category.isEmpty() || dir.trimmed().isEmpty()) return false;
    const QString key = builtInKey(category);
    if (!key.isEmpty()) {
        return set(engine, key.toUtf8().constData(), dir.trimmed()) == DF_OK;
    }
    auto& mgr = CategoryManager::instance();
    const auto& cats = mgr.customCategories();
    for (size_t i = 0; i < cats.size(); ++i) {
        if (cats[i].name.compare(category, Qt::CaseInsensitive) == 0) {
            CustomCategory updated = cats[i];
            updated.folder = dir.trimmed();
            mgr.updateCategory(static_cast<int>(i), updated);
            return set(engine, "categories.custom", mgr.saveToJson()) == DF_OK;
        }
    }
    return false; // "Other" or an unknown name
}

} // namespace EngineSettings

#include "Categories.h"

#include <QFileInfo>
#include <QHash>
#include <QStringList>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <algorithm>

CategoryManager& CategoryManager::instance()
{
    static CategoryManager mgr;
    return mgr;
}

void CategoryManager::loadFromJson(const QString& jsonStr)
{
    m_customCategories.clear();
    if (jsonStr.trimmed().isEmpty()) return;

    QJsonParseError err;
    QJsonDocument doc = QJsonDocument::fromJson(jsonStr.toUtf8(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isArray()) return;

    QJsonArray arr = doc.array();
    for (const auto& val : arr) {
        if (!val.isObject()) continue;
        QJsonObject obj = val.toObject();
        CustomCategory cat;
        cat.name = obj.value("name").toString().trimmed();
        cat.folder = obj.value("folder").toString().trimmed();

        QJsonArray extArr = obj.value("extensions").toArray();
        for (const auto& e : extArr) {
            QString ext = e.toString().trimmed().toLower();
            if (ext.startsWith('.')) ext = ext.mid(1);
            if (!ext.isEmpty() && !cat.extensions.contains(ext)) {
                cat.extensions.append(ext);
            }
        }
        if (!cat.name.isEmpty()) {
            m_customCategories.push_back(cat);
        }
    }
}

QString CategoryManager::saveToJson() const
{
    QJsonArray arr;
    for (const auto& cat : m_customCategories) {
        QJsonObject obj;
        obj["name"] = cat.name;
        obj["folder"] = cat.folder;
        QJsonArray extArr;
        for (const auto& ext : cat.extensions) {
            extArr.append(ext);
        }
        obj["extensions"] = extArr;
        arr.append(obj);
    }
    return QString::fromUtf8(QJsonDocument(arr).toJson(QJsonDocument::Compact));
}

void CategoryManager::addCategory(const CustomCategory& cat)
{
    auto it = std::find_if(m_customCategories.begin(), m_customCategories.end(), [&](const CustomCategory& c) {
        return c.name.compare(cat.name, Qt::CaseInsensitive) == 0;
    });
    if (it != m_customCategories.end()) {
        *it = cat;
    } else {
        m_customCategories.push_back(cat);
    }
}

bool CategoryManager::updateCategory(int index, const CustomCategory& cat)
{
    if (index < 0 || index >= static_cast<int>(m_customCategories.size())) return false;
    m_customCategories[index] = cat;
    return true;
}

bool CategoryManager::removeCategory(int index)
{
    if (index < 0 || index >= static_cast<int>(m_customCategories.size())) return false;
    m_customCategories.erase(m_customCategories.begin() + index);
    return true;
}

bool CategoryManager::removeCategoryByName(const QString& name)
{
    auto it = std::find_if(m_customCategories.begin(), m_customCategories.end(), [&](const CustomCategory& c) {
        return c.name.compare(name, Qt::CaseInsensitive) == 0;
    });
    if (it == m_customCategories.end()) return false;
    m_customCategories.erase(it);
    return true;
}

void CategoryManager::clear()
{
    m_customCategories.clear();
}

QString CategoryManager::defaultFolderForCategory(const QString& category) const
{
    for (const auto& cat : m_customCategories) {
        if (cat.name.compare(category, Qt::CaseInsensitive) == 0) {
            return cat.folder;
        }
    }
    return QString();
}

QString CategoryManager::categoryForFilename(const QString& filename) const
{
    const QString ext = QFileInfo(filename).suffix().toLower();
    if (!ext.isEmpty()) {
        for (const auto& cat : m_customCategories) {
            for (const auto& catExt : cat.extensions) {
                if (catExt.compare(ext, Qt::CaseInsensitive) == 0) {
                    return cat.name;
                }
            }
        }
    }

    static const QHash<QString, QString> byExtension = [] {
        QHash<QString, QString> map;
        const auto add = [&map](const QString& category, const QStringList& extensions) {
            for (const QString& e : extensions) map.insert(e, category);
        };
        add("Compressed", {"zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "iso", "cab", "arj", "lzh"});
        add("Documents", {"pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "txt", "rtf", "epub", "csv"});
        add("Music", {"mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aif", "aiff"});
        add("Programs", {"exe", "msi", "deb", "rpm", "appimage", "apk", "dmg", "pkg", "run", "bin", "sh", "flatpakref"});
        add("Video", {"mp4", "mkv", "webm", "avi", "mov", "m4v", "flv", "wmv", "mpg", "mpeg", "ts", "m3u8", "3gp", "ogv"});
        return map;
    }();

    return byExtension.value(ext, QStringLiteral("Other"));
}

QString categoryForFilename(const QString& filename)
{
    return CategoryManager::instance().categoryForFilename(filename);
}

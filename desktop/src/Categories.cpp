#include "Categories.h"

#include <QFileInfo>
#include <QHash>
#include <QStringList>

QString categoryForFilename(const QString& filename)
{
    static const QHash<QString, QString> byExtension = [] {
        QHash<QString, QString> map;
        const auto add = [&map](const QString& category, const QStringList& extensions) {
            for (const QString& ext : extensions) map.insert(ext, category);
        };
        add("Compressed", {"zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "iso", "cab", "arj", "lzh"});
        add("Documents", {"pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "txt", "rtf", "epub", "csv"});
        add("Music", {"mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aif", "aiff"});
        add("Programs", {"exe", "msi", "deb", "rpm", "appimage", "apk", "dmg", "pkg", "run", "bin", "sh", "flatpakref"});
        add("Video", {"mp4", "mkv", "webm", "avi", "mov", "m4v", "flv", "wmv", "mpg", "mpeg", "ts", "m3u8", "3gp", "ogv"});
        return map;
    }();

    const QString ext = QFileInfo(filename).suffix().toLower();
    return byExtension.value(ext, QStringLiteral("Other"));
}

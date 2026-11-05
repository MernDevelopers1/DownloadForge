#include "AppPaths.h"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QSettings>
#include <QStandardPaths>

namespace {

QString s_overrideDownloadsDir;

QString ensureDir(const QString& path)
{
    QDir().mkpath(path);
    return QDir::cleanPath(path);
}

QString userName()
{
    QString user = qEnvironmentVariable("USER");
    if (user.isEmpty()) user = qEnvironmentVariable("USERNAME");
    if (user.isEmpty()) user = "user";
    return user;
}

} // namespace

namespace AppPaths {

QString dataDir()
{
    // GenericDataLocation avoids Qt's "<org>/<app>" nesting so the Rust bridge can derive the same path.
    return ensureDir(QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation) + "/DownloadForge");
}

QString partsDir()
{
    return ensureDir(dataDir() + "/parts");
}

QString downloadsDir()
{
    if (!s_overrideDownloadsDir.isEmpty()) {
        return ensureDir(s_overrideDownloadsDir);
    }
    QSettings settings;
    QString dir = settings.value("paths/downloads").toString();
    if (dir.isEmpty()) {
        dir = QStandardPaths::writableLocation(QStandardPaths::DownloadLocation);
    }
    if (dir.isEmpty()) {
        dir = QDir::homePath() + "/Downloads";
    }
    return ensureDir(dir);
}

void setDownloadsDir(const QString& dir)
{
    s_overrideDownloadsDir = dir;
    QSettings settings;
    settings.setValue("paths/downloads", dir);
    settings.sync();
}

QString ipcSocket()
{
#if defined(Q_OS_WIN)
    return QString("downloadforge-%1").arg(userName());
#else
    QString runtime = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
    if (runtime.isEmpty()) {
        runtime = dataDir();
    }
    const QString path = ensureDir(runtime + "/downloadforge") + "/ipc.sock";
    // sockaddr_un limits paths to ~108 bytes. Beyond that, fall back to a per-user name that Qt
    // places in the temp dir; access is still restricted to this user (UserAccessOption) + token.
    if (path.toLocal8Bit().size() > 100) {
        return QString("downloadforge-%1").arg(userName());
    }
    return path;
#endif
}

QString ipcInfoFile()
{
    return dataDir() + "/ipc.json";
}

QString assetFile(const QString& relativePath)
{
    const QString appDir = QCoreApplication::applicationDirPath();
    const QStringList roots = {
        appDir + "/../../assets",                  // build tree: downloadforge/desktop/build/<exe>
        appDir + "/../share/downloadforge/assets", // installed: <prefix>/bin/<exe>
        appDir + "/assets",                        // portable bundle
    };
    for (const QString& root : roots) {
        const QString candidate = QDir::cleanPath(root + "/" + relativePath);
        if (QFileInfo::exists(candidate)) {
            return candidate;
        }
    }
    return QString();
}

} // namespace AppPaths

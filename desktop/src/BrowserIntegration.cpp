#include "BrowserIntegration.h"
#include "AppPaths.h"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QStandardPaths>

namespace BrowserIntegration {

namespace {

QStringList loadAllowedIds(const QString& key)
{
    const QStringList paths = {
        QStringLiteral(":/extension/allowed-ids.json"),
        QCoreApplication::applicationDirPath() + QStringLiteral("/extension/allowed-ids.json"),
        QCoreApplication::applicationDirPath() + QStringLiteral("/../extension/allowed-ids.json"),
        QCoreApplication::applicationDirPath() + QStringLiteral("/../../extension/allowed-ids.json")
    };
    for (const QString& p : paths) {
        QFile f(p);
        if (f.open(QIODevice::ReadOnly)) {
            const QJsonDocument doc = QJsonDocument::fromJson(f.readAll());
            if (doc.isObject()) {
                const QJsonArray arr = doc.object()[key].toArray();
                if (!arr.isEmpty()) {
                    QStringList ids;
                    for (const auto& v : arr) {
                        if (v.isString()) ids.append(v.toString());
                    }
                    return ids;
                }
            }
        }
    }
    if (key == QStringLiteral("chromium")) {
        return {
            QStringLiteral("knldjmfmopnpolahpmmgbagdohdnhkik"),
            QStringLiteral("enfndmailbgoackchcchkpnemhakhoci"),
            QStringLiteral("dbnjkkbpijeedjeobakkomeninodanfi")
        };
    }
    return {
        QStringLiteral("downloadforge@native.local"),
        QStringLiteral("awesome-downloader@morluto.local")
    };
}

QByteArray createManifestJson(const QString& bridgePath, bool isFirefox)
{
    QJsonObject root;
    root["name"] = QString::fromLatin1(hostName());
    root["description"] = QStringLiteral("DownloadForge Native Host Bridge");
    root["path"] = QDir::toNativeSeparators(bridgePath);
    root["type"] = QStringLiteral("stdio");

    if (isFirefox) {
        QJsonArray extArr;
        for (const QString& id : allowedFirefoxIds()) {
            extArr.append(id);
        }
        root["allowed_extensions"] = extArr;
    } else {
        QJsonArray origArr;
        for (const QString& id : allowedChromiumIds()) {
            origArr.append(QString("chrome-extension://%1/").arg(id));
        }
        root["allowed_origins"] = origArr;
    }

    return QJsonDocument(root).toJson(QJsonDocument::Indented);
}

// Keeps the extension IDs an existing manifest already allows (an unpacked extension's ID,
// found by bridge/register-linux-hosts.sh, is in no fixed list): a repair must never cut off a
// browser that works.
QByteArray mergeAllowedIds(const QString& filePath, const QByteArray& data)
{
    QFile existing(filePath);
    if (!existing.open(QIODevice::ReadOnly)) return data;
    const QJsonObject old = QJsonDocument::fromJson(existing.readAll()).object();
    QJsonObject fresh = QJsonDocument::fromJson(data).object();
    for (const char* key : {"allowed_origins", "allowed_extensions"}) {
        if (!fresh.contains(key)) continue;
        QJsonArray merged = fresh[key].toArray();
        for (const QJsonValue& v : old[key].toArray()) {
            if (v.isString() && !merged.contains(v)) merged.append(v);
        }
        fresh[key] = merged;
    }
    return QJsonDocument(fresh).toJson(QJsonDocument::Indented);
}

bool writeManifestFile(const QString& filePath, const QByteArray& freshData)
{
    const QByteArray data = mergeAllowedIds(filePath, freshData);
    QDir().mkpath(QFileInfo(filePath).absolutePath());
    QFile f(filePath);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        return false;
    }
    f.write(data);
    f.close();
    return true;
}

} // namespace

QStringList allowedChromiumIds()
{
    return loadAllowedIds(QStringLiteral("chromium"));
}

QStringList allowedFirefoxIds()
{
    return loadAllowedIds(QStringLiteral("firefox"));
}

QString resolveBridgePath(const QString& customPath)
{
    if (!customPath.isEmpty() && QFile::exists(customPath)) {
        return QDir::cleanPath(customPath);
    }

#if defined(Q_OS_WIN)
    const QString binName = QStringLiteral("downloadforge-bridge.exe");
#else
    const QString binName = QStringLiteral("downloadforge-bridge");
#endif

    const QString appDir = QCoreApplication::applicationDirPath();
    const QStringList candidates = {
        appDir + "/" + binName,
        appDir + "/../../target/release/" + binName,
        appDir + "/../../target/debug/" + binName,
        appDir + "/../bin/" + binName
    };

    for (const QString& c : candidates) {
        if (QFile::exists(c)) {
            return QDir::cleanPath(c);
        }
    }

    const QString inPath = QStandardPaths::findExecutable(binName);
    if (!inPath.isEmpty()) {
        return inPath;
    }

    return appDir + "/" + binName;
}

bool repair(const QString& customBridgePath)
{
    const QString bridgePath = resolveBridgePath(customBridgePath);
    // Never register a host that is not there: the browser would fail every request.
    if (!customBridgePath.isEmpty() && bridgePath != QDir::cleanPath(customBridgePath)) {
        return false;
    }
    if (!QFileInfo(bridgePath).isFile()) {
        return false;
    }
    const QByteArray crData = createManifestJson(bridgePath, false);
    const QByteArray ffData = createManifestJson(bridgePath, true);

    const QString installDir = AppPaths::dataDir() + "/NativeMessaging";
    const QString crManifestPath = installDir + "/com.downloadforge.nativehost.json";
    const QString ffManifestPath = installDir + "/com.downloadforge.nativehost.firefox.json";

    if (!writeManifestFile(crManifestPath, crData) || !writeManifestFile(ffManifestPath, ffData)) {
        return false;
    }

#if defined(Q_OS_WIN)
    const QString nativeCr = QDir::toNativeSeparators(crManifestPath);
    const QString nativeFf = QDir::toNativeSeparators(ffManifestPath);

    const QStringList crKeys = {
        QStringLiteral("HKEY_CURRENT_USER\\Software\\Google\\Chrome\\NativeMessagingHosts\\com.downloadforge.nativehost"),
        QStringLiteral("HKEY_CURRENT_USER\\Software\\Chromium\\NativeMessagingHosts\\com.downloadforge.nativehost"),
        QStringLiteral("HKEY_CURRENT_USER\\Software\\Microsoft\\Edge\\NativeMessagingHosts\\com.downloadforge.nativehost"),
        QStringLiteral("HKEY_CURRENT_USER\\Software\\BraveSoftware\\Brave-Browser\\NativeMessagingHosts\\com.downloadforge.nativehost")
    };

    for (const QString& keyPath : crKeys) {
        QSettings reg(keyPath, QSettings::NativeFormat);
        reg.setValue(QStringLiteral("."), nativeCr);
        reg.sync();
    }

    QSettings regFf(QStringLiteral("HKEY_CURRENT_USER\\Software\\Mozilla\\NativeMessagingHosts\\com.downloadforge.nativehost"), QSettings::NativeFormat);
    regFf.setValue(QStringLiteral("."), nativeFf);
    regFf.sync();

    return true;
#else
    // Only browsers that are installed (their profile folder exists) get a manifest.
    const QString home = QDir::homePath();
    const QList<QPair<QString, const QByteArray*>> browsers = {
        {home + "/.config/google-chrome", &crData},
        {home + "/.config/chromium", &crData},
        {home + "/.config/BraveSoftware/Brave-Browser", &crData},
        {home + "/.config/microsoft-edge", &crData},
        {home + "/.mozilla", &ffData},
        {home + "/.librewolf", &ffData},
    };

    bool ok = true;
    for (const auto& b : browsers) {
        if (!QDir(b.first).exists()) continue;
        const QString hostsDir = b.first + (b.second == &ffData ? "/native-messaging-hosts"
                                                                : "/NativeMessagingHosts");
        ok = writeManifestFile(hostsDir + "/com.downloadforge.nativehost.json", *b.second) && ok;
    }
    return ok;
#endif
}

bool isRegistered()
{
#if defined(Q_OS_WIN)
    QSettings reg(QStringLiteral("HKEY_CURRENT_USER\\Software\\Google\\Chrome\\NativeMessagingHosts\\com.downloadforge.nativehost"), QSettings::NativeFormat);
    return reg.contains(QStringLiteral("."));
#else
    const QString home = QDir::homePath();
    // The .deb registers system-wide (postinst); the app and the dev script per user.
    return QFile::exists(QStringLiteral("/etc/opt/chrome/native-messaging-hosts/com.downloadforge.nativehost.json")) ||
           QFile::exists(QStringLiteral("/usr/lib/mozilla/native-messaging-hosts/com.downloadforge.nativehost.json")) ||
           QFile::exists(home + "/.config/google-chrome/NativeMessagingHosts/com.downloadforge.nativehost.json") ||
           QFile::exists(home + "/.mozilla/native-messaging-hosts/com.downloadforge.nativehost.json") ||
           QFile::exists(AppPaths::dataDir() + "/NativeMessaging/com.downloadforge.nativehost.json");
#endif
}

namespace {

// SHA-256 over every file's relative path and contents (the extension is ~300 KB).
QByteArray treeHash(const QString& root)
{
    QCryptographicHash hash(QCryptographicHash::Sha256);
    QStringList files;
    QDirIterator it(root, QDir::Files | QDir::Hidden, QDirIterator::Subdirectories);
    while (it.hasNext()) files.append(QDir(root).relativeFilePath(it.next()));
    files.sort();
    for (const QString& rel : files) {
        QFile f(root + "/" + rel);
        if (!f.open(QIODevice::ReadOnly)) return {};
        hash.addData(rel.toUtf8());
        hash.addData(QByteArrayView("\0", 1));
        hash.addData(f.readAll());
    }
    return files.isEmpty() ? QByteArray() : hash.result();
}

bool copyTree(const QString& from, const QString& to)
{
    if (!QDir().mkpath(to)) return false;
    const QDir src(from);
    for (const QFileInfo& fi : src.entryInfoList(QDir::Files | QDir::Dirs | QDir::NoDotAndDotDot | QDir::Hidden)) {
        const QString target = to + "/" + fi.fileName();
        if (fi.isDir()) {
            if (!copyTree(fi.absoluteFilePath(), target)) return false;
        } else if (!QFile::copy(fi.absoluteFilePath(), target)) {
            return false;
        } else {
            // Files from a read-only mount (AppImage) keep their read-only mode; the next refresh
            // must be able to replace them.
            QFile::setPermissions(target, QFile::permissions(target) | QFileDevice::WriteOwner);
        }
    }
    return true;
}

} // namespace

QString findExtensionDir(const QString& appDir)
{
    const QStringList candidates = {
        appDir + "/extension",
        appDir + "/../share/downloadforge/extension",
        appDir + "/../../extension/dist",
    };
    for (const QString& c : candidates) {
        if (QFileInfo(c + "/chrome/manifest.json").isFile()) {
            return QDir::cleanPath(QFileInfo(c).absoluteFilePath());
        }
    }
    return {};
}

QString syncExtensionCopy(const QString& bundled, const QString& stable)
{
    const QByteArray mine = treeHash(stable);
    if (!mine.isEmpty() && mine == treeHash(bundled)) return QDir::cleanPath(stable);
    QDir(stable).removeRecursively();
    if (!copyTree(bundled, stable)) return {};
    return QDir::cleanPath(stable);
}

QString extensionDir()
{
    const QString bundled = findExtensionDir(QCoreApplication::applicationDirPath());
    if (bundled.isEmpty()) return {};
    // $APPIMAGE is set by the AppImage runtime; its mount point changes on every start.
    if (qEnvironmentVariableIsSet("APPIMAGE")) {
        return syncExtensionCopy(bundled, AppPaths::dataDir() + "/browser-extension");
    }
    return bundled;
}

} // namespace BrowserIntegration


#include "Autostart.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSaveFile>
#include <QSettings>
#include <QStandardPaths>

namespace Autostart {

QString entryPath()
{
#if defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)
    const QString config = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
    return config.isEmpty() ? QString() : config + "/autostart/downloadforge.desktop";
#else
    return QString();
#endif
}

QString quoteExecArg(const QString& arg)
{
    QString escaped;
    for (const QChar c : arg) {
        if (c == '"' || c == '`' || c == '$' || c == '\\') escaped += '\\';
        escaped += c;
    }
    return '"' + escaped + '"';
}

bool apply(bool enabled, const QString& executable)
{
#if defined(Q_OS_WIN)
    QSettings run("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", QSettings::NativeFormat);
    if (enabled) {
        run.setValue("DownloadForge", '"' + QDir::toNativeSeparators(executable) + '"');
    } else {
        run.remove("DownloadForge");
    }
    run.sync();
    return run.status() == QSettings::NoError;
#elif defined(Q_OS_LINUX) || defined(Q_OS_FREEBSD)
    const QString path = entryPath();
    if (path.isEmpty()) return false;
    if (!enabled) {
        return !QFile::exists(path) || QFile::remove(path);
    }
    if (executable.isEmpty() || !QDir().mkpath(QFileInfo(path).absolutePath())) return false;
    QSaveFile f(path);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Text)) return false;
    const QByteArray entry = QStringLiteral(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Name=DownloadForge\n"
        "Comment=Download manager\n"
        "Exec=%1\n"
        "Terminal=false\n"
        "X-GNOME-Autostart-enabled=true\n").arg(quoteExecArg(executable)).toUtf8();
    f.write(entry);
    return f.commit();
#else
    Q_UNUSED(enabled);
    Q_UNUSED(executable);
    return false;
#endif
}

bool isEnabled()
{
#if defined(Q_OS_WIN)
    QSettings run("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", QSettings::NativeFormat);
    return run.contains("DownloadForge");
#else
    const QString path = entryPath();
    return !path.isEmpty() && QFile::exists(path);
#endif
}

} // namespace Autostart

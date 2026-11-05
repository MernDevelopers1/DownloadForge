#include <QApplication>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalSocket>
#include <QLockFile>
#include "AppPaths.h"
#include "MainWindow.h"
#include "AppTheme.h"
#include "downloadforge.h"

// Asks the already-running instance to show its window. Returns true if it answered.
static bool activateRunningInstance()
{
    QFile infoFile(AppPaths::ipcInfoFile());
    if (!infoFile.open(QIODevice::ReadOnly)) return false;
    const QJsonObject info = QJsonDocument::fromJson(infoFile.readAll()).object();
    QLocalSocket socket;
    socket.connectToServer(info.value("socket").toString());
    if (!socket.waitForConnected(1000)) return false;
    const QJsonObject msg{{"action", "show_window"}, {"token", info.value("token").toString()}};
    socket.write(QJsonDocument(msg).toJson(QJsonDocument::Compact) + "\n");
    return socket.waitForBytesWritten(1000);
}

int main(int argc, char *argv[])
{
    QApplication app(argc, argv);
    app.setQuitOnLastWindowClosed(false);

    app.setApplicationName("DownloadForge");
    app.setApplicationVersion(df_version());
    app.setOrganizationName("DownloadForge");

    // Single instance: a second launch hands over to the running one instead of stealing its socket.
    QLockFile instanceLock(AppPaths::dataDir() + "/instance.lock");
    instanceLock.setStaleLockTime(0); // a crashed instance's lock is detected via its PID
    if (!instanceLock.tryLock(200)) {
        activateRunningInstance();
        return 0;
    }

    applyAppTheme(app);

    MainWindow window;
    window.show();

    return app.exec();
}

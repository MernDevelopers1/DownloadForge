#include <QApplication>
#include <QCommandLineParser>
#include <QCommandLineOption>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalSocket>
#include <QLockFile>
#include "AppPaths.h"
#include "MainWindow.h"
#include "AppTheme.h"
#include "downloadforge.h"

// Sends a message to the running instance over authenticated IPC. Returns true if delivered.
static bool sendIpcCommand(const QJsonObject& payload)
{
    QFile infoFile(AppPaths::ipcInfoFile());
    if (!infoFile.open(QIODevice::ReadOnly)) return false;
    const QJsonObject info = QJsonDocument::fromJson(infoFile.readAll()).object();
    QLocalSocket socket;
    socket.connectToServer(info.value("socket").toString());
    if (!socket.waitForConnected(1000)) return false;
    QJsonObject msg = payload;
    msg["token"] = info.value("token").toString();
    socket.write(QJsonDocument(msg).toJson(QJsonDocument::Compact) + "\n");
    return socket.waitForBytesWritten(1000);
}

// Asks the already-running instance to show its window. Returns true if it answered.
static bool activateRunningInstance()
{
    return sendIpcCommand({{"action", "show_window"}});
}

int main(int argc, char *argv[])
{
    QApplication app(argc, argv);
    app.setQuitOnLastWindowClosed(false);

    app.setApplicationName("DownloadForge");
    app.setApplicationVersion(df_version());
    app.setOrganizationName("DownloadForge");

    QCommandLineParser parser;
    parser.setApplicationDescription("DownloadForge Native Download Manager");
    parser.addHelpOption();
    parser.addVersionOption();

    QCommandLineOption addOption("add", "Download target URL (P8-6 CLI)", "URL");
    QCommandLineOption dirOption("dir", "Target destination directory", "path");
    QCommandLineOption nameOption("name", "Custom target file name", "filename");
    QCommandLineOption queueOption("queue", "Target queue name", "queue");
    QCommandLineOption startOption("start", "Start download immediately");
    QCommandLineOption silentOption("silent", "Add without showing UI dialogs");

    parser.addOption(addOption);
    parser.addOption(dirOption);
    parser.addOption(nameOption);
    parser.addOption(queueOption);
    parser.addOption(startOption);
    parser.addOption(silentOption);

    parser.process(app);

    const bool hasAdd = parser.isSet(addOption);
    const QString addUrl = parser.value(addOption);

    // If --add was specified on the CLI:
    if (hasAdd && !addUrl.isEmpty()) {
        QJsonObject cliCmd{
            {"action", "cli_add"},
            {"url", addUrl},
            {"dir", parser.value(dirOption)},
            {"name", parser.value(nameOption)},
            {"queue", parser.value(queueOption)},
            {"start", parser.isSet(startOption)},
            {"silent", parser.isSet(silentOption)}
        };

        // Try forwarding to running instance first
        if (sendIpcCommand(cliCmd)) {
            return 0; // successfully handed off to background process
        }
    }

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

    // If --add was supplied and no existing instance was running:
    if (hasAdd && !addUrl.isEmpty()) {
        QJsonObject cliCmd{
            {"action", "cli_add"},
            {"url", addUrl},
            {"dir", parser.value(dirOption)},
            {"name", parser.value(nameOption)},
            {"queue", parser.value(queueOption)},
            {"start", parser.isSet(startOption)},
            {"silent", parser.isSet(silentOption)}
        };
        // Process directly through MainWindow IPC handler
        QByteArray line = QJsonDocument(cliCmd).toJson(QJsonDocument::Compact);
        QMetaObject::invokeMethod(&window, [&window, line]() {
            window.handleIpcMessage(line);
        }, Qt::QueuedConnection);
    }

    return app.exec();
}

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


    QJsonObject cliCmd;
    if (parser.isSet(addOption) && !parser.value(addOption).trimmed().isEmpty()) {
        cliCmd = QJsonObject{
            {"action", "cli_add"},
            {"url", parser.value(addOption).trimmed()},
            {"dir", parser.value(dirOption)},
            {"name", parser.value(nameOption)},
            {"queue", parser.value(queueOption)},
            {"start", parser.isSet(startOption)},
            {"silent", parser.isSet(silentOption)}
        };
        // A running instance takes the download over the authenticated IPC.
        if (sendIpcCommand(cliCmd)) return 0;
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
    QMetaObject::invokeMethod(&window, [&window]() { window.showFirstRunIfPending(); }, Qt::QueuedConnection);

    // This launch started the app: hand the download to the window directly (the IPC path
    // needs the token, which only the running window knows).
    if (!cliCmd.isEmpty()) {
        QMetaObject::invokeMethod(&window, [&window, cliCmd]() { window.handleCliAdd(cliCmd); },
                                  Qt::QueuedConnection);
    }

    return app.exec();
}

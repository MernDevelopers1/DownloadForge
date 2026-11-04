#include <QApplication>
#include <QStyleFactory>
#include <QPalette>
#include <QColor>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalSocket>
#include <QLockFile>
#include "AppPaths.h"
#include "MainWindow.h"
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

    // Apply native Cyber-Industrial dark theme palette
    app.setStyle(QStyleFactory::create("Fusion"));

    QPalette darkPalette;
    darkPalette.setColor(QPalette::Window, QColor(13, 17, 23));          // Obsidian #0D1117
    darkPalette.setColor(QPalette::WindowText, QColor(240, 246, 252));   // Metallic Frost #F0F6FC
    darkPalette.setColor(QPalette::Base, QColor(22, 27, 34));            // Matrix Slate #161B22
    darkPalette.setColor(QPalette::AlternateBase, QColor(33, 38, 45));   // #21262D
    darkPalette.setColor(QPalette::ToolTipBase, QColor(240, 246, 252));
    darkPalette.setColor(QPalette::ToolTipText, QColor(13, 17, 23));
    darkPalette.setColor(QPalette::Text, QColor(240, 246, 252));
    darkPalette.setColor(QPalette::Button, QColor(33, 38, 45));
    darkPalette.setColor(QPalette::ButtonText, QColor(240, 246, 252));
    darkPalette.setColor(QPalette::BrightText, QColor(255, 61, 0));      // Molten Amber #FF3D00
    darkPalette.setColor(QPalette::Link, QColor(0, 229, 255));           // Electric Cyan #00E5FF
    darkPalette.setColor(QPalette::Highlight, QColor(0, 136, 255));      // Plasma Blue #0088FF
    darkPalette.setColor(QPalette::HighlightedText, QColor(255, 255, 255));

    app.setPalette(darkPalette);

    // Apply crisp native widget styling
    app.setStyleSheet(
        "QToolBar { background-color: #161b22; border-bottom: 1px solid #30363d; padding: 4px; spacing: 6px; }\n"
        "QToolButton { color: #f0f6fc; font-weight: 500; padding: 4px 8px; border-radius: 4px; }\n"
        "QToolButton:hover { background-color: #21262d; border: 1px solid #388bfd; }\n"
        "QTreeWidget { background-color: #0d1117; border: 1px solid #30363d; font-size: 13px; }\n"
        "QTreeWidget::item:selected { background-color: #1f6feb; color: #ffffff; }\n"
        "QTableWidget { background-color: #0d1117; gridline-color: #21262d; border: 1px solid #30363d; }\n"
        "QTableWidget::item:selected { background-color: #1f6feb; color: #ffffff; }\n"
        "QHeaderView::section { background-color: #161b22; color: #8b949e; border: 1px solid #21262d; padding: 4px; font-weight: bold; }\n"
        "QStatusBar { background-color: #161b22; color: #8b949e; border-top: 1px solid #30363d; }\n"
        "QProgressBar { background-color: #161b22; border: 1px solid #30363d; border-radius: 4px; text-align: center; color: #ffffff; }\n"
        "QProgressBar::chunk { background-color: #00e5ff; border-radius: 3px; }\n"
    );

    MainWindow window;
    window.show();

    return app.exec();
}

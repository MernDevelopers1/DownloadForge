#ifndef EXTENSIONSETUPDIALOG_H
#define EXTENSIONSETUPDIALOG_H

// "Install browser extension": how to add the extension that ships with the app, without a web
// store. Chrome, Edge and Brave load the unpacked folder (it stays installed); Firefox loads it as
// a temporary add-on until a Mozilla-signed build exists. The paths are copyable, the folder opens
// in the file manager and, when a Chromium browser is found, its extensions page opens directly.

#include <QDialog>

class ExtensionSetupDialog : public QDialog {
    Q_OBJECT

public:
    // `extensionDir`: BrowserIntegration::extensionDir() (empty: the app ships no extension).
    // `connected`: the native messaging host is registered, so the extension can reach the app.
    ExtensionSetupDialog(const QString& extensionDir, bool connected, QWidget* parent = nullptr);

    // The first Chromium browser on PATH (google-chrome, chromium, brave, edge), or empty.
    static QString findChromiumBrowser();
};

#endif // EXTENSIONSETUPDIALOG_H

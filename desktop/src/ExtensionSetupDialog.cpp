#include "ExtensionSetupDialog.h"
#include "AppTheme.h"
#include "BrowserIntegration.h"
#include "DialogParts.h"
#include "ThemeTokens.h"

#include <QClipboard>
#include <QDesktopServices>
#include <QDir>
#include <QFrame>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QProcess>
#include <QPushButton>
#include <QStandardPaths>
#include <QTimer>
#include <QUrl>
#include <QVBoxLayout>

namespace {

QLabel* paragraph(const QString& text, QWidget* parent, const char* role = "muted")
{
    auto* label = new QLabel(text, parent);
    label->setWordWrap(true);
    label->setTextFormat(Qt::RichText);
    label->setTextInteractionFlags(Qt::TextSelectableByMouse);
    if (role) setThemeRole(label, role);
    return label;
}

// A read-only mono path with a Copy button (the button says "Copied" for a moment).
QLineEdit* pathRow(QVBoxLayout* into, const QString& path, const QString& name, QWidget* parent,
                   QPushButton* extra = nullptr)
{
    auto* row = new QHBoxLayout();
    row->setSpacing(8);
    auto* edit = new QLineEdit(QDir::toNativeSeparators(path), parent);
    edit->setObjectName(QStringLiteral("edt") + name);
    edit->setReadOnly(true);
    edit->setCursorPosition(0);
    edit->setStyleSheet(QStringLiteral("font-family: \"%1\", monospace; font-size: 12px;")
                            .arg(QLatin1String(ThemeTokens::kFontMono)));
    auto* copy = new QPushButton(QObject::tr("Copy path"), parent);
    copy->setObjectName(QStringLiteral("btnCopy") + name);
    QObject::connect(copy, &QPushButton::clicked, copy, [edit, copy]() {
        QGuiApplication::clipboard()->setText(edit->text());
        copy->setText(QObject::tr("Copied"));
        QTimer::singleShot(1500, copy, [copy]() { copy->setText(QObject::tr("Copy path")); });
    });
    row->addWidget(edit, 1);
    row->addWidget(copy);
    if (extra) row->addWidget(extra);
    into->addLayout(row);
    return edit;
}

} // namespace

QString ExtensionSetupDialog::findChromiumBrowser()
{
    for (const char* name : {"google-chrome", "google-chrome-stable", "chromium", "chromium-browser",
                             "brave-browser", "brave", "microsoft-edge", "microsoft-edge-stable"}) {
        const QString exe = QStandardPaths::findExecutable(QString::fromLatin1(name));
        if (!exe.isEmpty()) return exe;
    }
    return {};
}

ExtensionSetupDialog::ExtensionSetupDialog(const QString& extensionDir, bool connected, QWidget* parent)
    : QDialog(parent)
{
    setWindowTitle(tr("Install browser extension"));
    setObjectName(QStringLiteral("extensionSetupDialog"));
    auto* outer = new QVBoxLayout(this);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(0);
    outer->addWidget(DialogParts::header(this, tr("Add the browser extension")));

    auto* body = new QVBoxLayout();
    body->setContentsMargins(24, 16, 24, 16);
    body->setSpacing(10);
    outer->addLayout(body);

    auto* status = new QLabel(this);
    status->setObjectName(QStringLiteral("lblConnection"));
    status->setWordWrap(true);
    if (connected) {
        status->setText(tr("DownloadForge is connected to your browsers. Add the extension once and it stays installed."));
        status->setProperty("dfNote", QStringLiteral("success"));
    } else {
        status->setText(tr("The browser connection is not registered yet. Reinstall DownloadForge, "
                           "or run bridge/register-linux-hosts.sh from the source folder."));
        status->setProperty("dfNote", QStringLiteral("warning"));
    }
    body->addWidget(status);

    if (extensionDir.isEmpty()) {
        auto* missing = new QLabel(tr("The extension files are not installed next to DownloadForge. Reinstall "
                                      "the package, or build them in the source folder with "
                                      "<code>node extension/build.mjs</code>."), this);
        missing->setObjectName(QStringLiteral("lblMissing"));
        missing->setWordWrap(true);
        missing->setProperty("dfNote", QStringLiteral("warning"));
        body->addWidget(missing);
    } else {
        const QString chromeDir = extensionDir + QStringLiteral("/chrome");
        const QString firefoxManifest = extensionDir + QStringLiteral("/firefox/manifest.json");

        // Chrome, Edge, Brave: "Load unpacked" keeps the extension across restarts.
        body->addSpacing(4);
        body->addWidget(DialogParts::caps(tr("Chrome, Edge or Brave"), nullptr, this));
        // One label per step: a rich-text <ol> in a single label reported a height too small for
        // its wrapped items, and the last step was cut off.
        const QStringList steps = {
            tr("Open <b>chrome://extensions</b> (Edge: edge://extensions, Brave: brave://extensions)."),
            tr("Turn on <b>Developer mode</b>."),
            tr("Click <b>Load unpacked</b> and choose the folder below. In the folder picker, press "
               "<b>Ctrl+L</b> and paste the path."),
            tr("The extension ID should be <code>%1</code>. Pin it to the toolbar; its popup says "
               "\"Connected to DownloadForge\".")
                .arg(QLatin1String(BrowserIntegration::unpackedChromeId())),
        };
        for (int i = 0; i < steps.size(); ++i) {
            auto* step = paragraph(QStringLiteral("%1.&nbsp;&nbsp;%2").arg(i + 1).arg(steps[i]), this, nullptr);
            step->setObjectName(QStringLiteral("lblStep%1").arg(i + 1));
            body->addWidget(step);
        }
        auto* openFolder = new QPushButton(tr("Open folder"), this);
        openFolder->setObjectName(QStringLiteral("btnOpenFolder"));
        connect(openFolder, &QPushButton::clicked, this, [extensionDir]() {
            QDesktopServices::openUrl(QUrl::fromLocalFile(extensionDir));
        });
        pathRow(body, chromeDir, QStringLiteral("ChromeFolder"), this, openFolder);

        const QString browser = findChromiumBrowser();
        if (!browser.isEmpty()) {
            auto* openPage = new QPushButton(tr("Open the extensions page"), this);
            openPage->setObjectName(QStringLiteral("btnOpenExtensionsPage"));
            openPage->setProperty("accent", true);
            // chrome:// is not a URL the desktop can open; the browser takes it as an argument
            // (Edge and Brave map it to their own page).
            connect(openPage, &QPushButton::clicked, this, [browser]() {
                QProcess::startDetached(browser, {QStringLiteral("chrome://extensions")});
            });
            auto* row = new QHBoxLayout();
            row->addWidget(openPage);
            row->addStretch(1);
            body->addLayout(row);
        }
        body->addWidget(paragraph(tr("Keep this folder where it is: the browser loads the extension from it "
                                     "every time it starts. Updates to DownloadForge update it too."),
                                  this));

        // Firefox: unsigned add-ons only load for the current session in release Firefox.
        body->addSpacing(8);
        body->addWidget(DialogParts::caps(tr("Firefox"), nullptr, this));
        body->addWidget(paragraph(
            tr("Release Firefox keeps only add-ons signed by Mozilla. Until the signed add-on is available, "
               "open <b>about:debugging#/runtime/this-firefox</b>, click <b>Load Temporary Add-on</b> and "
               "choose this file. Firefox removes it when it closes."),
            this, nullptr));
        pathRow(body, firefoxManifest, QStringLiteral("FirefoxManifest"), this);
    }

    outer->addStretch(1);
    QHBoxLayout* buttons = nullptr;
    outer->addWidget(DialogParts::footer(this, &buttons));
    buttons->setContentsMargins(24, 16, 24, 16);
    buttons->addStretch(1);
    auto* close = new QPushButton(tr("Close"), this);
    close->setObjectName(QStringLiteral("btnClose"));
    close->setDefault(true);
    connect(close, &QPushButton::clicked, this, &QDialog::accept);
    buttons->addWidget(close);

    // A dialog's size hint ignores the extra height its wrapped labels need at the real width;
    // size it from heightForWidth with the style sheet applied (fonts, note padding).
    ensurePolished();
    for (QWidget* w : findChildren<QWidget*>()) w->ensurePolished();
    constexpr int kWidth = 640;
    const int height = qMax(sizeHint().height(), outer->totalHeightForWidth(kWidth));
    setMinimumSize(kWidth, height);
    resize(kWidth, height);
}

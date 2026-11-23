#include "DownloadCompleteDialog.h"
#include "DialogStyle.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QGroupBox>
#include <QFileInfo>
#include <QDesktopServices>
#include <QUrl>
#include <QProcess>
#include <QDir>
#include <QFileDialog>
#include <QTimer>
#include <QApplication>
#include <QFile>
#if defined(HAVE_QT_DBUS)
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusUnixFileDescriptor>
#include <fcntl.h>
#include <unistd.h>
#endif

DownloadCompleteDialog::DownloadCompleteDialog(
    df_engine_handle_t engineHandle,
    const QString& filePath,
    const QString& filename,
    quint64 totalBytes,
    QWidget *parent
)
    : QDialog(parent),
      m_engineHandle(engineHandle),
      m_filePath(filePath),
      m_filename(filename.isEmpty() ? QFileInfo(filePath).fileName() : filename),
      m_totalBytes(totalBytes)
{
    setupUi();
}

void DownloadCompleteDialog::setupUi()
{
    setWindowTitle(tr("Download Complete - DownloadForge"));
    resize(520, 240);

    setStyleSheet(
        "QDialog { background-color: #0D1117; color: #E6EDF3; font-size: 13px; }"
        "QGroupBox { color: #00E5FF; font-weight: bold; border: 1px solid #30363D; border-radius: 6px; margin-top: 10px; padding-top: 10px; }"
        "QCheckBox { color: #8B949E; spacing: 8px; }"
        "QCheckBox::indicator { width: 16px; height: 16px; border: 1px solid #30363D; border-radius: 3px; background-color: #161B22; }"
        "QCheckBox::indicator:checked { background-color: #00E5FF; border-color: #00E5FF; }"
        "QPushButton { background-color: #21262D; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 6px 14px; font-weight: bold; }"
        "QPushButton:hover { background-color: #30363D; border-color: #00E5FF; }"
        "QPushButton:pressed { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnOpen { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnOpen:hover { background-color: #33EBFF; }"
        + DialogStyle::disabledButtons({"btnOpen"})
    );

    auto *mainLayout = new QVBoxLayout(this);

    auto *group = new QGroupBox(tr("File Details"), this);
    auto *grid = new QGridLayout(group);

    grid->addWidget(new QLabel(tr("File name:"), group), 0, 0);
    m_lblFileName = new QLabel(m_filename, group);
    m_lblFileName->setStyleSheet("font-weight: bold; color: #00E5FF;");
    grid->addWidget(m_lblFileName, 0, 1);

    grid->addWidget(new QLabel(tr("Saved to:"), group), 1, 0);
    m_lblFilePath = new QLabel(m_filePath, group);
    m_lblFilePath->setWordWrap(true);
    m_lblFilePath->setStyleSheet("color: #8B949E;");
    grid->addWidget(m_lblFilePath, 1, 1);

    grid->addWidget(new QLabel(tr("Size:"), group), 2, 0);
    m_lblFileSize = new QLabel(formatBytes(m_totalBytes), group);
    m_lblFileSize->setStyleSheet("font-weight: bold; color: #3FB950;");
    grid->addWidget(m_lblFileSize, 2, 1);

    mainLayout->addWidget(group);

    m_chkDontShowAgain = new QCheckBox(tr("Don't show this dialog again for finished downloads"), this);
    mainLayout->addWidget(m_chkDontShowAgain);
    mainLayout->addSpacing(8);

    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch(1);

    m_btnOpen = new QPushButton(tr("Open"), this);
    m_btnOpen->setObjectName("btnOpen");
    m_btnOpen->setDefault(true);
    connect(m_btnOpen, &QPushButton::clicked, this, &DownloadCompleteDialog::onOpenClicked);
    btnLayout->addWidget(m_btnOpen);

    m_btnOpenWith = new QPushButton(tr("Open with..."), this);
    connect(m_btnOpenWith, &QPushButton::clicked, this, &DownloadCompleteDialog::onOpenWithClicked);
    btnLayout->addWidget(m_btnOpenWith);

    m_btnOpenFolder = new QPushButton(tr("Open folder"), this);
    connect(m_btnOpenFolder, &QPushButton::clicked, this, &DownloadCompleteDialog::onOpenFolderClicked);
    btnLayout->addWidget(m_btnOpenFolder);

    m_btnClose = new QPushButton(tr("Close"), this);
    connect(m_btnClose, &QPushButton::clicked, this, &DownloadCompleteDialog::onCloseClicked);
    btnLayout->addWidget(m_btnClose);

    mainLayout->addLayout(btnLayout);
}

namespace {
// Opens `url` once this dialog has closed. On Wayland Qt first asks the compositor for an
// activation token for the focused window and only then launches the program; opening while
// this dialog closes lost the token, so nothing opened (user report 2026-11-15). The main
// window (the parent) is focused again by the time this runs.
void openAfterClosing(QWidget* dialog, const QUrl& url)
{
    QObject* context = dialog->parentWidget() ? static_cast<QObject*>(dialog->parentWidget()) : qApp;
    QTimer::singleShot(200, context, [url]() { QDesktopServices::openUrl(url); });
}
}

bool DownloadCompleteDialog::openWithPortal(const QString& path)
{
#if defined(HAVE_QT_DBUS)
    // org.freedesktop.portal.OpenURI.OpenFile with ask=true shows the system's application
    // chooser. The file goes as a descriptor (the portal's API for local files).
    const int fd = ::open(QFile::encodeName(path).constData(), O_RDONLY | O_CLOEXEC);
    if (fd < 0) return false;
    QDBusMessage msg = QDBusMessage::createMethodCall(
        QStringLiteral("org.freedesktop.portal.Desktop"), QStringLiteral("/org/freedesktop/portal/desktop"),
        QStringLiteral("org.freedesktop.portal.OpenURI"), QStringLiteral("OpenFile"));
    msg << QString() << QVariant::fromValue(QDBusUnixFileDescriptor(fd))
        << QVariantMap{{QStringLiteral("ask"), true}};
    ::close(fd); // QDBusUnixFileDescriptor holds its own copy
    const QDBusMessage reply = QDBusConnection::sessionBus().call(msg, QDBus::Block, 3000);
    return reply.type() == QDBusMessage::ReplyMessage;
#else
    Q_UNUSED(path);
    return false;
#endif
}

void DownloadCompleteDialog::onOpenClicked()
{
    const QString path = m_filePath;
    onCloseClicked();
    if (!path.isEmpty()) openAfterClosing(this, QUrl::fromLocalFile(path));
}

void DownloadCompleteDialog::onOpenWithClicked()
{
    if (!m_filePath.isEmpty()) {
#if defined(Q_OS_WIN)
        // The system "Open with" chooser; arguments are passed as a list, never through a shell.
        QProcess::startDetached("rundll32.exe", {"shell32.dll,OpenAs_RunDLL", QDir::toNativeSeparators(m_filePath)});
#else
        // GNOME/KDE's own "Open with" chooser (xdg-desktop-portal), like Files' "Open With".
        if (openWithPortal(m_filePath)) {
            onCloseClicked();
            return;
        }
        // No portal: let the user pick the program.
        const QString app = QFileDialog::getOpenFileName(this, tr("Open with..."),
            QStringLiteral("/usr/bin"));
        if (app.isEmpty()) return; // keep the dialog open
        QProcess::startDetached(app, {m_filePath});
#endif
    }
    onCloseClicked();
}

void DownloadCompleteDialog::onOpenFolderClicked()
{
    const QString path = m_filePath;
    onCloseClicked();
    if (!path.isEmpty()) openAfterClosing(this, QUrl::fromLocalFile(QFileInfo(path).absolutePath()));
}

void DownloadCompleteDialog::onCloseClicked()
{
    if (m_chkDontShowAgain && m_chkDontShowAgain->isChecked() && m_engineHandle) {
        df_setting_set(m_engineHandle, "downloads.show_complete_dialog", "false");
    }
    accept();
}

bool DownloadCompleteDialog::dontShowAgain() const
{
    return m_chkDontShowAgain && m_chkDontShowAgain->isChecked();
}

QString DownloadCompleteDialog::formatBytes(quint64 bytes) const
{
    if (bytes == 0) return "0 B";
    const double k = 1024.0;
    const double m = k * 1024.0;
    const double g = m * 1024.0;

    if (bytes >= g) return QString("%1 GB").arg(bytes / g, 0, 'f', 2);
    if (bytes >= m) return QString("%1 MB").arg(bytes / m, 0, 'f', 2);
    if (bytes >= k) return QString("%1 KB").arg(bytes / k, 0, 'f', 2);
    return QString("%1 B").arg(bytes);
}


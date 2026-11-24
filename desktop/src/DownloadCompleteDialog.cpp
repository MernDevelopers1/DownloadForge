#include "DownloadCompleteDialog.h"
#include "AppTheme.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QFrame>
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
    resize(500, 340);

    auto *outer = new QVBoxLayout(this);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(0);

    // Done icon | "Download complete" over the summary.
    auto *head = new QWidget(this);
    auto *headRow = new QHBoxLayout(head);
    headRow->setContentsMargins(24, 26, 24, 18);
    headRow->setSpacing(16);
    auto *icon = new QLabel(QStringLiteral("✓"), head);
    icon->setObjectName("lblDoneIcon");
    icon->setProperty("dfDoneIcon", true);
    icon->setAlignment(Qt::AlignCenter);
    icon->setFixedSize(56, 56);
    icon->setAccessibleName(tr("Finished"));
    headRow->addWidget(icon);
    auto *titles = new QVBoxLayout();
    titles->setSpacing(4);
    auto *title = new QLabel(tr("Download complete"), head);
    title->setObjectName("lblTitle");
    title->setProperty("dfTitle", true);
    title->setStyleSheet(QStringLiteral("font-size: 22px;"));
    titles->addWidget(title);
    m_lblFileSize = new QLabel(head);
    m_lblFileSize->setObjectName("lblSummary");
    m_lblFileSize->setProperty("dfCaps", true);
    m_lblFileSize->setStyleSheet(QStringLiteral("font-size: 13px;"));
    titles->addWidget(m_lblFileSize);
    headRow->addLayout(titles, 1);
    outer->addWidget(head);

    // The file card: name, path, a full bar.
    auto *body = new QWidget(this);
    auto *bodyCol = new QVBoxLayout(body);
    bodyCol->setContentsMargins(24, 0, 24, 12);
    bodyCol->setSpacing(12);
    auto *card = new QFrame(body);
    card->setProperty("dfCard", true);
    auto *cardCol = new QVBoxLayout(card);
    cardCol->setContentsMargins(14, 14, 14, 14);
    cardCol->setSpacing(6);
    m_lblFileName = new QLabel(m_filename, card);
    m_lblFileName->setObjectName("lblFileName");
    m_lblFileName->setStyleSheet(QStringLiteral("font-size: 14px; font-weight: 500;"));
    m_lblFileName->setWordWrap(true);
    cardCol->addWidget(m_lblFileName);
    m_lblFilePath = new QLabel(m_filePath, card);
    m_lblFilePath->setObjectName("lblFilePath");
    m_lblFilePath->setProperty("dfCaps", true);
    m_lblFilePath->setWordWrap(true);
    m_lblFilePath->setTextInteractionFlags(Qt::TextSelectableByMouse);
    cardCol->addWidget(m_lblFilePath);
    auto *bar = new QFrame(card);
    bar->setProperty("dfDoneBar", true);
    bar->setFixedHeight(6);
    cardCol->addWidget(bar);
    bodyCol->addWidget(card);

    m_chkDontShowAgain = new QCheckBox(tr("Don't show this dialog for finished downloads"), body);
    m_chkDontShowAgain->setObjectName("chkDontShowAgain");
    setThemeRole(m_chkDontShowAgain, "muted");
    bodyCol->addWidget(m_chkDontShowAgain);
    bodyCol->addStretch(1);
    outer->addWidget(body, 1);

    // Footer: Open folder | Open with... | Close | Open file (accent, wide).
    auto *footer = new QFrame(this);
    footer->setProperty("dfFooter", true);
    auto *btnLayout = new QHBoxLayout(footer);
    btnLayout->setContentsMargins(24, 16, 24, 16);
    btnLayout->setSpacing(10);

    m_btnOpenFolder = new QPushButton(tr("Open folder"), footer);
    connect(m_btnOpenFolder, &QPushButton::clicked, this, &DownloadCompleteDialog::onOpenFolderClicked);
    btnLayout->addWidget(m_btnOpenFolder);

    m_btnOpenWith = new QPushButton(tr("Open with..."), footer);
    connect(m_btnOpenWith, &QPushButton::clicked, this, &DownloadCompleteDialog::onOpenWithClicked);
    btnLayout->addWidget(m_btnOpenWith);

    m_btnClose = new QPushButton(tr("Close"), footer);
    connect(m_btnClose, &QPushButton::clicked, this, &DownloadCompleteDialog::onCloseClicked);
    btnLayout->addWidget(m_btnClose);

    m_btnOpen = new QPushButton(tr("Open file"), footer);
    m_btnOpen->setProperty("accent", true); // the dialog's main action (P13-3)
    m_btnOpen->setObjectName("btnOpen");
    m_btnOpen->setDefault(true);
    connect(m_btnOpen, &QPushButton::clicked, this, &DownloadCompleteDialog::onOpenClicked);
    btnLayout->addWidget(m_btnOpen, 1);
    outer->addWidget(footer);

    setTransferTime(-1);
}

void DownloadCompleteDialog::setTransferTime(qint64 msecs)
{
    QString text = formatBytes(m_totalBytes);
    if (msecs >= 0 && msecs < 1000) {
        text += tr(" in less than 1 s");
    } else if (msecs >= 1000) {
        const qint64 secs = msecs / 1000;
        QString took;
        if (secs >= 3600) took = tr("%1 h %2 min").arg(secs / 3600).arg((secs % 3600) / 60);
        else if (secs >= 60) took = tr("%1 min %2 s").arg(secs / 60).arg(secs % 60);
        else took = tr("%1 s").arg(secs);
        const double perSec = static_cast<double>(m_totalBytes) * 1000.0 / static_cast<double>(msecs);
        text += tr(" in %1 · avg %2/s").arg(took, formatBytes(static_cast<quint64>(perSec)));
    }
    m_lblFileSize->setText(text);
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



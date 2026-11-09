#include "ClipboardMonitor.h"
#include <QApplication>
#include <QUrl>

ClipboardMonitor::ClipboardMonitor(QObject* parent)
    : QObject(parent)
{
    m_extensions = {
        "zip", "rar", "7z", "tar", "gz", "iso", "exe", "msi",
        "mp4", "mkv", "avi", "mov", "mp3", "flac", "wav", "pdf"
    };

    QClipboard* clipboard = QApplication::clipboard();
    if (clipboard) {
        connect(clipboard, &QClipboard::dataChanged, this, &ClipboardMonitor::onClipboardChanged);
    }
}

void ClipboardMonitor::setEnabled(bool enabled) {
    m_enabled = enabled;
}

bool ClipboardMonitor::isEnabled() const {
    return m_enabled;
}

void ClipboardMonitor::setMonitoredExtensions(const QStringList& exts) {
    m_extensions = exts;
}

QStringList ClipboardMonitor::monitoredExtensions() const {
    return m_extensions;
}

void ClipboardMonitor::onClipboardChanged() {
    if (!m_enabled) {
        return;
    }

    QClipboard* clipboard = QApplication::clipboard();
    if (!clipboard) {
        return;
    }

    QString text = clipboard->text().trimmed();
    if (text.isEmpty() || text == m_lastText) {
        return;
    }
    m_lastText = text;

    QUrl u(text);
    if (!u.isValid() || u.scheme().isEmpty()) {
        return;
    }

    QString scheme = u.scheme().toLower();
    if (scheme != "http" && scheme != "https" && scheme != "ftp" && scheme != "ftps") {
        return;
    }

    QString path = u.path();
    bool matches = false;

    // Check extension
    for (const QString& ext : m_extensions) {
        if (path.endsWith("." + ext, Qt::CaseInsensitive)) {
            matches = true;
            break;
        }
    }

    // Phase 6/8 gap: links without an extension (/download?id=...) are also captured if valid URL
    if (!matches) {
        int lastSlash = path.lastIndexOf('/');
        QString filePart = (lastSlash >= 0) ? path.mid(lastSlash + 1) : path;
        if (!filePart.contains('.') && (u.hasQuery() || filePart.isEmpty() || filePart.contains("download", Qt::CaseInsensitive))) {
            matches = true;
        }
    }

    if (matches) {
        emit urlDetected(text);
    }
}

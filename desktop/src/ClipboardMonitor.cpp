#include "ClipboardMonitor.h"
#include <QApplication>
#include <QUrl>
#include <QRegularExpression>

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

    if (matches(text)) {
        emit urlDetected(text);
    }
}

bool ClipboardMonitor::matches(const QString& text) const {
    if (text.isEmpty() || text.contains(QRegularExpression("\\s"))) return false;
    const QUrl u(text, QUrl::StrictMode);
    if (!u.isValid() || u.host().isEmpty()) return false;
    const QString scheme = u.scheme().toLower();
    if (scheme != "http" && scheme != "https" && scheme != "ftp" && scheme != "ftps") return false;

    // Only links that name a file of a monitored type. A link without an extension (a search
    // page, "/download?id=5") is not enough: copying ordinary links must not pop up dialogs.
    const QString name = u.fileName();
    const int dot = name.lastIndexOf('.');
    if (dot <= 0 || dot == name.size() - 1) return false;
    const QString ext = name.mid(dot + 1);
    for (const QString& pattern : m_extensions) {
        const QString p = pattern.trimmed();
        if (p.isEmpty()) continue;
        const QRegularExpression re(QRegularExpression::wildcardToRegularExpression(p),
                                    QRegularExpression::CaseInsensitiveOption);
        if (re.match(ext).hasMatch()) return true;
    }
    return false;
}

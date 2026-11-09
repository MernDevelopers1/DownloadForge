#pragma once

#include <QObject>
#include <QClipboard>
#include <QStringList>

class ClipboardMonitor : public QObject {
    Q_OBJECT

public:
    explicit ClipboardMonitor(QObject* parent = nullptr);

    void setEnabled(bool enabled);
    bool isEnabled() const;

    void setMonitoredExtensions(const QStringList& exts);
    QStringList monitoredExtensions() const;

    // True when `text` is one http(s)/ftp(s) URL whose file name has a monitored extension
    // (the same list as browser capture; globs such as "R0*" allowed).
    bool matches(const QString& text) const;

signals:
    void urlDetected(const QString& url);

private slots:
    void onClipboardChanged();

private:
    // Off until MainWindow applies the "general.monitor_clipboard" setting.
    bool m_enabled = false;
    QString m_lastText;
    QStringList m_extensions;
};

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

signals:
    void urlDetected(const QString& url);

private slots:
    void onClipboardChanged();

private:
    bool m_enabled = true;
    QString m_lastText;
    QStringList m_extensions;
};

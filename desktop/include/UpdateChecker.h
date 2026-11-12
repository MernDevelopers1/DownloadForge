#pragma once

#include <QObject>
#include <QString>
#include <QUrl>
#include <QVersionNumber>

class QNetworkAccessManager;
class QNetworkReply;

/// Phase 12: Auto-update checker
/// Checks signed release feed (e.g. GitHub Releases API).
/// Enforces: always ask user confirmation, never restart while downloads are active.
class UpdateChecker : public QObject {
    Q_OBJECT

public:
    explicit UpdateChecker(QObject *parent = nullptr);
    ~UpdateChecker() override;

    void checkForUpdates(bool silentIfLatest = false);

    // Static version comparison utility
    static bool isNewerVersion(const QString &latestVersion, const QString &currentVersion);

signals:
    void updateAvailable(const QString &latestVersion, const QString &releaseNotes, const QString &downloadUrl);
    void alreadyLatest(const QString &currentVersion);
    void checkFailed(const QString &error);

private slots:
    void onReplyFinished(QNetworkReply *reply);

private:
    QNetworkAccessManager *m_nam;
    bool m_silentIfLatest;
};


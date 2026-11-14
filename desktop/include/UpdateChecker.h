#pragma once

#include <QObject>
#include <QString>
#include <QUrl>
#include <QVersionNumber>

class QNetworkAccessManager;
class QNetworkReply;

/// Phase 12: update checker. Reads the GitHub Releases API over HTTPS (the feed is NOT signed:
/// signature verification is Phase 12F). It never installs or restarts anything: it only offers
/// to open the release page, and only a page of this project's own GitHub releases.
class UpdateChecker : public QObject {
    Q_OBJECT

public:
    explicit UpdateChecker(QObject *parent = nullptr);
    ~UpdateChecker() override;

    void checkForUpdates(bool silentIfLatest = false);

    /// The GitHub repository whose releases are the feed ("owner/name").
    static QString repository();

    /// A release feed after validation. `ok` is false (with `error`) for anything that is not a
    /// well-formed release of `repo`: bad JSON, a tag that is not a version, a draft or
    /// pre-release, or a page that is not https://github.com/<repo>/releases/...
    struct Feed {
        bool ok = false;
        QString error;
        QString tag;
        QString notes;
        QUrl page;
    };
    static Feed parseFeed(const QByteArray &json, const QString &repo);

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


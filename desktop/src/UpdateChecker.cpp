#include "UpdateChecker.h"

#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <downloadforge.h>

namespace {
constexpr const char *DEFAULT_FEED_URL = "https://api.github.com/repos/downloadforge/downloadforge/releases/latest";
}

UpdateChecker::UpdateChecker(QObject *parent)
    : QObject(parent)
    , m_nam(new QNetworkAccessManager(this))
    , m_silentIfLatest(false)
{
    connect(m_nam, &QNetworkAccessManager::finished, this, &UpdateChecker::onReplyFinished);
}

UpdateChecker::~UpdateChecker() = default;

bool UpdateChecker::isNewerVersion(const QString &latestVersion, const QString &currentVersion)
{
    QString cleanLatest = latestVersion;
    if (cleanLatest.startsWith('v') || cleanLatest.startsWith('V')) {
        cleanLatest.remove(0, 1);
    }
    QString cleanCurrent = currentVersion;
    if (cleanCurrent.startsWith('v') || cleanCurrent.startsWith('V')) {
        cleanCurrent.remove(0, 1);
    }

    QVersionNumber vLatest = QVersionNumber::fromString(cleanLatest);
    QVersionNumber vCurrent = QVersionNumber::fromString(cleanCurrent);

    return QVersionNumber::compare(vLatest, vCurrent) > 0;
}

void UpdateChecker::checkForUpdates(bool silentIfLatest)
{
    m_silentIfLatest = silentIfLatest;

    QNetworkRequest request(QUrl(QString::fromUtf8(DEFAULT_FEED_URL)));
    request.setHeader(QNetworkRequest::UserAgentHeader, QString("DownloadForge/%1 UpdateChecker").arg(df_version()));
    request.setRawHeader("Accept", "application/vnd.github.v3+json");

    m_nam->get(request);
}

void UpdateChecker::onReplyFinished(QNetworkReply *reply)
{
    reply->deleteLater();

    if (reply->error() != QNetworkReply::NoError) {
        if (!m_silentIfLatest) {
            emit checkFailed(reply->errorString());
        }
        return;
    }

    const QByteArray data = reply->readAll();
    QJsonParseError parseError{};
    const QJsonDocument doc = QJsonDocument::fromJson(data, &parseError);

    if (parseError.error != QJsonParseError::NoError || !doc.isObject()) {
        if (!m_silentIfLatest) {
            emit checkFailed(tr("Invalid update response format"));
        }
        return;
    }

    const QJsonObject obj = doc.object();
    const QString tagName = obj.value("tag_name").toString();
    const QString body = obj.value("body").toString();
    const QString htmlUrl = obj.value("html_url").toString();

    if (tagName.isEmpty()) {
        if (!m_silentIfLatest) {
            emit checkFailed(tr("Missing version tag in release feed"));
        }
        return;
    }

    const QString currentVer = QString::fromUtf8(df_version());
    if (isNewerVersion(tagName, currentVer)) {
        emit updateAvailable(tagName, body, htmlUrl);
    } else {
        if (!m_silentIfLatest) {
            emit alreadyLatest(currentVer);
        }
    }
}


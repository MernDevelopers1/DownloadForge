#include "UpdateChecker.h"

#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QRegularExpression>
#include <downloadforge.h>

UpdateChecker::UpdateChecker(QObject *parent)
    : QObject(parent)
    , m_nam(new QNetworkAccessManager(this))
    , m_silentIfLatest(false)
{
    connect(m_nam, &QNetworkAccessManager::finished, this, &UpdateChecker::onReplyFinished);
}

UpdateChecker::~UpdateChecker() = default;

QString UpdateChecker::repository()
{
    return QStringLiteral("MernDevelopers1/DownloadForge");
}

UpdateChecker::Feed UpdateChecker::parseFeed(const QByteArray &json, const QString &repo)
{
    Feed f;
    QJsonParseError parseError{};
    const QJsonDocument doc = QJsonDocument::fromJson(json, &parseError);
    if (parseError.error != QJsonParseError::NoError || !doc.isObject()) {
        f.error = tr("Invalid update response format");
        return f;
    }
    const QJsonObject obj = doc.object();
    if (obj.value("draft").toBool() || obj.value("prerelease").toBool()) {
        f.error = tr("The latest release is a draft or a pre-release");
        return f;
    }

    // A plain version: v1, 1.2, v1.2.3, 1.2.3.4 (no suffixes, no huge numbers).
    static const QRegularExpression tagRe(QStringLiteral(R"(^[vV]?\d{1,6}(\.\d{1,6}){0,3}$)"));
    const QString tag = obj.value("tag_name").toString();
    if (!tagRe.match(tag).hasMatch()) {
        f.error = tr("The release feed has no valid version tag");
        return f;
    }

    // Only a release page of this project on github.com, over HTTPS.
    const QUrl page(obj.value("html_url").toString(), QUrl::StrictMode);
    const QString path = page.path(QUrl::FullyDecoded);
    const QString prefix = QLatin1Char('/') + repo + QStringLiteral("/releases/");
    if (!page.isValid() || page.scheme() != QLatin1String("https")
        || page.host() != QLatin1String("github.com") || !page.userInfo().isEmpty()
        || (page.port() != -1 && page.port() != 443)
        || !path.startsWith(prefix, Qt::CaseInsensitive) || path.contains(QLatin1String(".."))) {
        f.error = tr("The release feed points to a page outside this project's GitHub releases");
        return f;
    }

    f.ok = true;
    f.tag = tag;
    f.notes = obj.value("body").toString().left(2000);
    f.page = page;
    return f;
}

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

    QNetworkRequest request(
        QUrl(QStringLiteral("https://api.github.com/repos/%1/releases/latest").arg(repository())));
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

    const Feed feed = parseFeed(reply->readAll(), repository());
    if (!feed.ok) {
        if (!m_silentIfLatest) {
            emit checkFailed(feed.error);
        }
        return;
    }

    const QString currentVer = QString::fromUtf8(df_version());
    if (isNewerVersion(feed.tag, currentVer)) {
        emit updateAvailable(feed.tag, feed.notes, feed.page.toString());
    } else {
        if (!m_silentIfLatest) {
            emit alreadyLatest(currentVer);
        }
    }
}


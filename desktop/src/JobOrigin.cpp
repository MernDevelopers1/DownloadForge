#include "JobOrigin.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QUrl>
#include <QUrlQuery>

JobOrigin jobOrigin(df_engine_handle_t handle, const QString& jobId)
{
    JobOrigin origin;
    if (!handle || jobId.isEmpty()) return origin;
    char* json = nullptr;
    if (df_download_export_all_json(handle, &json) != DF_OK || !json) return origin;
    const QJsonArray all = QJsonDocument::fromJson(QByteArray(json)).array();
    df_string_free(json);
    for (const QJsonValue& v : all) {
        const QJsonObject rec = v.toObject();
        if (rec.value(QStringLiteral("id")).toString() != jobId) continue;
        origin.found = true;
        origin.kind = rec.value(QStringLiteral("kind")).toString().toLower();
        origin.filename = rec.value(QStringLiteral("filename")).toString();
        const QJsonObject headers =
            QJsonDocument::fromJson(rec.value(QStringLiteral("safe_headers_json")).toString().toUtf8()).object();
        for (auto it = headers.begin(); it != headers.end(); ++it) {
            if (it.key().compare(QLatin1String("referer"), Qt::CaseInsensitive) == 0) {
                origin.pageUrl = it.value().toString();
            }
        }
        // A SABR job's address is its watch page.
        if (origin.pageUrl.isEmpty() && origin.kind == QLatin1String("sabr")) {
            origin.pageUrl = rec.value(QStringLiteral("url")).toString();
        }
        break;
    }
    return origin;
}

bool needsBrowserRefresh(const JobOrigin& origin)
{
    return origin.found && (origin.kind == QLatin1String("adaptive") || origin.kind == QLatin1String("sabr"));
}

bool isOpenablePage(const QString& url)
{
    const QUrl u(url);
    if (!u.isValid() || (u.scheme() != QLatin1String("https") && u.scheme() != QLatin1String("http"))) return false;
    const QString host = u.host().toLower();
    return !host.isEmpty() && !host.endsWith(QLatin1String("googlevideo.com"))
           && !host.endsWith(QLatin1String("fbcdn.net")) && !host.endsWith(QLatin1String("cdninstagram.com"));
}

bool samePage(const QString& a, const QString& b)
{
    const QUrl ua(a), ub(b);
    if (!ua.isValid() || !ub.isValid() || ua.host().isEmpty()) return false;
    const auto host = [](const QUrl& u) { QString h = u.host().toLower(); return h.startsWith("www.") ? h.mid(4) : h; };
    if (host(ua) != host(ub)) return false;
    const auto path = [](const QUrl& u) { QString p = u.path(); while (p.endsWith('/')) p.chop(1); return p; };
    if (path(ua) != path(ub)) return false;
    const QString va = QUrlQuery(ua).queryItemValue(QStringLiteral("v"));
    const QString vb = QUrlQuery(ub).queryItemValue(QStringLiteral("v"));
    return va == vb;
}

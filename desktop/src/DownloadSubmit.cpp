#include "DownloadSubmit.h"

#include "DownloadsTableView.h"

#include <QDateTime>

SubmitResult submitDownload(df_engine_handle_t engine, DownloadsTableView* table, const DownloadRequest& req)
{
    SubmitResult result;
    if (!engine || !table || req.url.trimmed().isEmpty()) {
        result.rc = DF_ERR_NULL_PTR;
        return result;
    }

    const QByteArray url = req.url.trimmed().toUtf8();
    const QByteArray name = req.filename.trimmed().toUtf8();
    const QByteArray dir = req.directory.toUtf8();
    char jobIdBuf[64] = {0};
    if (req.resolveWithYtdlp) {
        const QByteArray yFmt = req.ytdlpFormat.trimmed().toUtf8();
        result.rc = df_download_add_resolved_with_format(
            engine,
            url.constData(),
            name.isEmpty() ? nullptr : name.constData(),
            dir.constData(),
            req.connections == 0 ? 1 : req.connections,
            req.headersJson.isEmpty() ? nullptr : req.headersJson.constData(),
            yFmt.isEmpty() ? nullptr : yFmt.constData(),
            jobIdBuf,
            sizeof(jobIdBuf));
    } else {
        result.rc = df_download_add_with_headers(
            engine,
            url.constData(),
            name.isEmpty() ? nullptr : name.constData(),
            dir.constData(),
            req.connections == 0 ? 1 : req.connections,
            req.headersJson.isEmpty() ? nullptr : req.headersJson.constData(),
            jobIdBuf,
            sizeof(jobIdBuf));
    }
    if (result.rc != DF_OK) return result;
    result.jobId = QString::fromUtf8(jobIdBuf);

    // Same URL already running: the engine hands back that job's id (P3-4). Focus its row.
    if (table->focusJob(result.jobId)) {
        result.focusedExisting = true;
        return result;
    }

    if (!req.fileExistsOverride.isEmpty()) {
        df_download_set_file_exists_policy(engine, jobIdBuf, req.fileExistsOverride.toUtf8().constData());
    }

    if (!req.queueName.isEmpty()) {
        df_queue_add_job(engine, req.queueName.toUtf8().constData(), jobIdBuf);
    }

    TableDownloadEntry entry;
    entry.jobId = result.jobId;
    const QString shown = req.filename.trimmed().isEmpty() ? req.provisionalName : req.filename.trimmed();
    entry.filename = shown.isEmpty() ? QObject::tr("Detecting name...") : shown;
    entry.category = req.category;
    entry.status = 0; // DF_STATUS_QUEUED
    entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
    entry.description = req.url.trimmed();
    table->upsertDownload(entry);

    // Before the start, so even a tiny file cannot complete unconverted.
    if (!req.outputFormat.isEmpty()) {
        const QByteArray fmt = req.outputFormat.toUtf8();
        const QByteArray title = req.outputTitle.toUtf8();
        df_download_set_conversion(engine, jobIdBuf, fmt.constData(), 0,
                                   title.isEmpty() ? nullptr : title.constData());
    }
    if (req.start) {
        df_download_start(engine, jobIdBuf);
    }
    return result;
}

#ifndef DOWNLOADSUBMIT_H
#define DOWNLOADSUBMIT_H

#include <QByteArray>
#include <QString>
#include <downloadforge.h>

class DownloadsTableView;

// One plain download as the UI hands it to the engine (Add URL dialog, browser click, redownload).
struct DownloadRequest {
    QString url;
    // Empty unless the user typed a name or the browser supplied one: the engine then resolves
    // it from Content-Disposition, the final URL or the MIME type (P3-3).
    QString filename;
    // Shown in the table until the engine reports its resolved name.
    QString provisionalName;
    QString directory;
    QString category;
    uint32_t connections{8};
    // Browser-originated jobs pass their headers (possibly "{}") so the engine restricts them to
    // public destinations (A5.5). Empty means "added by the user" (NULL headers).
    QByteArray headersJson;
    // "overwrite" / "rename" when the user already answered the "ask" duplicate prompt.
    QString fileExistsOverride;
    QString queueName;
    bool start{true};
    // P7-6: `url` is a web page; yt-dlp resolves it to media URLs the engine downloads.
    bool resolveWithYtdlp{false};
    QString ytdlpFormat;
    // P7-7: convert on completion ("mp3", "m4a", "srt", "mkv"; empty = keep as downloaded).
    QString outputFormat;
    QString outputTitle;
};

struct SubmitResult {
    int rc{DF_ERR_ENGINE};
    QString jobId;
    // The engine returned the id of a download of the same URL that is already running; the
    // existing row was focused and nothing new was added or started.
    bool focusedExisting{false};
};

// Adds the download, then either focuses the row of the running duplicate or inserts the new
// row, applies the per-job override and starts it. Used by every UI path that adds a download.
SubmitResult submitDownload(df_engine_handle_t engine, DownloadsTableView* table, const DownloadRequest& req);

#endif // DOWNLOADSUBMIT_H

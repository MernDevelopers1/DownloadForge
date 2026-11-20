#ifndef JOBORIGIN_H
#define JOBORIGIN_H

#include <QString>
#include <downloadforge.h>

// Where a stored job came from: its kind ("plain", "adaptive", "sabr", "hls", "dash", "ftp") and
// the page it was taken from (the Referer the browser sent). Read from the engine's export.
struct JobOrigin {
    bool found = false;
    QString kind;
    QString pageUrl;
    QString filename;
};

JobOrigin jobOrigin(df_engine_handle_t handle, const QString& jobId);

// Separate video/audio (or SABR) streams expire: they are refreshed from the browser, not typed.
bool needsBrowserRefresh(const JobOrigin& origin);

// A web page the user can open (http/https, not a stream host such as googlevideo.com).
bool isOpenablePage(const QString& url);

// The same video page: same host and path; for YouTube watch pages the same `v`.
bool samePage(const QString& a, const QString& b);

#endif // JOBORIGIN_H

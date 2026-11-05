#ifndef DOWNLOADENTRYMAPPER_H
#define DOWNLOADENTRYMAPPER_H

#include "downloadforge.h"
#include <QString>
#include <cstdint>

struct TableDownloadEntry {
    QString jobId;
    QString filename;
    uint64_t totalBytes{0};
    uint64_t downloadedBytes{0};
    uint64_t speedBytesPerSec{0};
    double percent{0.0};
    int status{0};
    QString lastTryDate;
    QString description;
    QString category;
    QString errorMessage;
    QString finalPath;
};

inline TableDownloadEntry tableEntryFromJobInfo(const df_job_info_t& info) {
    TableDownloadEntry entry;
    entry.jobId = QString::fromUtf8(info.id ? info.id : "");
    entry.filename = QString::fromUtf8(info.filename ? info.filename : "");
    entry.description = QString::fromUtf8(info.url ? info.url : "");
    entry.totalBytes = info.total_bytes;
    entry.downloadedBytes = info.downloaded_bytes;
    entry.speedBytesPerSec = 0;
    if (info.total_bytes > 0) {
        entry.percent = (static_cast<double>(info.downloaded_bytes) / static_cast<double>(info.total_bytes)) * 100.0;
    } else {
        entry.percent = (info.status == 5 /* DF_STATUS_COMPLETE */) ? 100.0 : 0.0;
    }
    entry.status = info.status;
    entry.finalPath = QString::fromUtf8(info.final_path ? info.final_path : "");
    entry.category = QString::fromUtf8(info.category ? info.category : "");
    entry.errorMessage = QString::fromUtf8(info.error_message ? info.error_message : "");
    return entry;
}

#endif // DOWNLOADENTRYMAPPER_H


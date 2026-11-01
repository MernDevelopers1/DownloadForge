#include "DownloadsTableView.h"
#include <QHeaderView>
#include <QDateTime>
#include <algorithm>

DownloadsTableView::DownloadsTableView(QWidget *parent)
    : QTableWidget(parent)
{
    setupColumns();
    connect(this, &QTableWidget::cellDoubleClicked, this, &DownloadsTableView::onCellDoubleClicked);
}

void DownloadsTableView::setupColumns()
{
    setColumnCount(ColCount);
    QStringList headers;
    headers << "File Name" << "Size" << "Status" << "Time Left" << "Transfer Rate" << "Last Try Date" << "Description";
    setHorizontalHeaderLabels(headers);

    horizontalHeader()->setStretchLastSection(true);
    horizontalHeader()->setSectionResizeMode(ColFileName, QHeaderView::Interactive);
    horizontalHeader()->resizeSection(ColFileName, 220);
    horizontalHeader()->resizeSection(ColSize, 90);
    horizontalHeader()->resizeSection(ColStatus, 110);
    horizontalHeader()->resizeSection(ColTimeLeft, 90);
    horizontalHeader()->resizeSection(ColTransferRate, 100);
    horizontalHeader()->resizeSection(ColLastTryDate, 140);

    setSelectionBehavior(QAbstractItemView::SelectRows);
    setSelectionMode(QAbstractItemView::SingleSelection);
    setEditTriggers(QAbstractItemView::NoEditTriggers);
    verticalHeader()->setVisible(false);
    setShowGrid(true);
    setAlternatingRowColors(true);
}

void DownloadsTableView::upsertDownload(const TableDownloadEntry& entry)
{
    auto it = std::find_if(m_entries.begin(), m_entries.end(), [&](const TableDownloadEntry& e) {
        return e.jobId == entry.jobId;
    });

    if (it != m_entries.end()) {
        *it = entry;
    } else {
        m_entries.push_back(entry);
    }

    refreshTable();
}

void DownloadsTableView::removeDownload(const QString& jobId)
{
    m_entries.erase(
        std::remove_if(m_entries.begin(), m_entries.end(), [&](const TableDownloadEntry& e) {
            return e.jobId == jobId;
        }),
        m_entries.end()
    );
    refreshTable();
}

QString DownloadsTableView::selectedJobId() const
{
    int row = currentRow();
    if (row < 0 || row >= rowCount()) {
        return QString();
    }
    auto *item = this->item(row, ColFileName);
    return item ? item->data(Qt::UserRole).toString() : QString();
}

void DownloadsTableView::filterByCategory(const QString& category)
{
    m_activeFilter = category;
    refreshTable();
}

void DownloadsTableView::onCellDoubleClicked(int row, int column)
{
    Q_UNUSED(column);
    if (row >= 0 && row < rowCount()) {
        auto *item = this->item(row, ColFileName);
        if (item) {
            emit downloadDoubleClicked(item->data(Qt::UserRole).toString());
        }
    }
}

void DownloadsTableView::refreshTable()
{
    setRowCount(0);

    for (const auto& entry : m_entries) {
        // Filter evaluation
        if (m_activeFilter == "unfinished" && entry.status == 5 /* DF_STATUS_COMPLETE */) {
            continue;
        }
        if (m_activeFilter == "finished" && entry.status != 5) {
            continue;
        }
        if (m_activeFilter != "all" && m_activeFilter != "unfinished" && m_activeFilter != "finished" &&
            !m_activeFilter.startsWith("queue_") && m_activeFilter != "queues") {
            if (entry.category.toLower() != m_activeFilter.toLower()) {
                continue;
            }
        }

        int row = rowCount();
        insertRow(row);

        auto *itemFileName = new QTableWidgetItem(entry.filename);
        itemFileName->setData(Qt::UserRole, entry.jobId);
        setItem(row, ColFileName, itemFileName);

        setItem(row, ColSize, new QTableWidgetItem(formatBytes(entry.totalBytes)));
        setItem(row, ColStatus, new QTableWidgetItem(formatStatus(entry.status, entry.percent)));
        setItem(row, ColTimeLeft, new QTableWidgetItem(calculateTimeLeft(entry.totalBytes, entry.downloadedBytes, entry.speedBytesPerSec)));
        setItem(row, ColTransferRate, new QTableWidgetItem(formatSpeed(entry.speedBytesPerSec)));
        setItem(row, ColLastTryDate, new QTableWidgetItem(entry.lastTryDate));
        setItem(row, ColDescription, new QTableWidgetItem(entry.description));
    }
}

QString DownloadsTableView::formatBytes(uint64_t bytes) const
{
    if (bytes == 0) return "Unknown";
    const char* units[] = {"B", "KB", "MB", "GB", "TB"};
    int idx = 0;
    double d = static_cast<double>(bytes);
    while (d >= 1024.0 && idx < 4) {
        d /= 1024.0;
        idx++;
    }
    return QString::asprintf("%.2f %s", d, units[idx]);
}

QString DownloadsTableView::formatSpeed(uint64_t bytesPerSec) const
{
    if (bytesPerSec == 0) return "-";
    return formatBytes(bytesPerSec) + "/s";
}

QString DownloadsTableView::formatStatus(int status, double percent) const
{
    switch (status) {
        case 0: return "Queued";
        case 1: return "Connecting...";
        case 2: return QString::asprintf("Downloading (%.1f%%)", percent);
        case 3: return "Paused";
        case 4: return "Assembling...";
        case 5: return "Complete";
        case 6: return "Error";
        case 7: return "Cancelled";
        default: return "Unknown";
    }
}

QString DownloadsTableView::calculateTimeLeft(uint64_t total, uint64_t downloaded, uint64_t speed) const
{
    if (total == 0 || speed == 0 || downloaded >= total) {
        return "-";
    }
    uint64_t remainingBytes = total - downloaded;
    uint64_t seconds = remainingBytes / speed;
    if (seconds > 3600) {
        return QString::asprintf("%02llu:%02llu:%02llu", (unsigned long long)(seconds / 3600), (unsigned long long)((seconds % 3600) / 60), (unsigned long long)(seconds % 60));
    }
    return QString::asprintf("%02llu:%02llu", (unsigned long long)(seconds / 60), (unsigned long long)(seconds % 60));
}

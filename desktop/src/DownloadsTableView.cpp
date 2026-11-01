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
        // In React terms: get the data payload stored on this table row (like row.original.jobId)
        auto *item = this->item(row, ColFileName);
        if (item) {
            // In Node.js/React terms: emit an event just like EventEmitter.emit("downloadDoubleClicked", jobId)
            // or calling an onClick(jobId) prop!
            emit downloadDoubleClicked(item->data(Qt::UserRole).toString());
        }
    }
}

// In React terms: this function is like a React re-render!
// Whenever state changes (m_entries array), we clear and re-render the rows.
void DownloadsTableView::refreshTable()
{
    // Step 1: Clear all current HTML/table rows (reset row count to 0)
    setRowCount(0);

    // Step 2: Loop over every download entry (like `m_entries.forEach(entry => ...)` or `m_entries.map(...)`)
    for (const auto& entry : m_entries) {
        // Filter Logic: exactly like JavaScript `m_entries.filter(entry => ...)`
        // If the user selected "unfinished", skip any item whose status is complete (status == 5)
        if (m_activeFilter == "unfinished" && entry.status == 5 /* DF_STATUS_COMPLETE */) {
            continue;
        }
        // If the user selected "finished", skip any item that is not yet completed
        if (m_activeFilter == "finished" && entry.status != 5) {
            continue;
        }
        // If the user clicked a specific category (e.g. "Music", "Video"), filter out non-matching categories
        if (m_activeFilter != "all" && m_activeFilter != "unfinished" && m_activeFilter != "finished" &&
            !m_activeFilter.startsWith("queue_") && m_activeFilter != "queues") {
            if (entry.category.toLower() != m_activeFilter.toLower()) {
                continue;
            }
        }

        // Step 3: Add a new blank row at the bottom of the table (like adding a new <tr>)
        int row = rowCount();
        insertRow(row);

        // Step 4: Populate each column cell (like adding <td> items in React)
        // ColFileName: File Name cell
        auto *itemFileName = new QTableWidgetItem(entry.filename);
        // Store hidden metadata on this cell (like `data-job-id={entry.jobId}` in HTML/React)
        itemFileName->setData(Qt::UserRole, entry.jobId);
        setItem(row, ColFileName, itemFileName);

        // ColSize: Human readable file size (e.g. "45.2 MB")
        setItem(row, ColSize, new QTableWidgetItem(formatBytes(entry.totalBytes)));
        // ColStatus: Status string (e.g. "Downloading (42.5%)")
        setItem(row, ColStatus, new QTableWidgetItem(formatStatus(entry.status, entry.percent)));
        // ColTimeLeft: Remaining countdown (e.g. "02:15")
        setItem(row, ColTimeLeft, new QTableWidgetItem(calculateTimeLeft(entry.totalBytes, entry.downloadedBytes, entry.speedBytesPerSec)));
        // ColTransferRate: Download speed (e.g. "3.4 MB/s")
        setItem(row, ColTransferRate, new QTableWidgetItem(formatSpeed(entry.speedBytesPerSec)));
        // ColLastTryDate: Timestamp (e.g. "2026-11-01 13:00")
        setItem(row, ColLastTryDate, new QTableWidgetItem(entry.lastTryDate));
        // ColDescription: URL or user note
        setItem(row, ColDescription, new QTableWidgetItem(entry.description));
    }
}

// In JavaScript/MERN terms: Helper function to convert raw byte numbers into "KB", "MB", "GB"
// e.g. formatBytes(1048576) -> "1.00 MB"
QString DownloadsTableView::formatBytes(uint64_t bytes) const
{
    if (bytes == 0) return "Unknown";
    const char* units[] = {"B", "KB", "MB", "GB", "TB"};
    int idx = 0;
    double d = static_cast<double>(bytes);
    // While number is >= 1024, divide by 1024 and move to next unit (KB -> MB -> GB)
    while (d >= 1024.0 && idx < 4) {
        d /= 1024.0;
        idx++;
    }
    // Return formatted string with 2 decimal places (like `d.toFixed(2) + " " + units[idx]`)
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

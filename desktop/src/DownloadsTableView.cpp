#include "DownloadsTableView.h"
#include <QHeaderView>
#include <QDateTime>
#include <QMenu>
#include <QDesktopServices>
#include <QUrl>
#include <QFileInfo>
#include <QFile>
#include <algorithm>

DownloadsTableView::DownloadsTableView(QWidget *parent)
    : QTableWidget(parent)
{
    setupColumns();
    setContextMenuPolicy(Qt::CustomContextMenu);
    connect(this, &QTableWidget::cellDoubleClicked, this, &DownloadsTableView::onCellDoubleClicked);
    connect(this, &QTableWidget::customContextMenuRequested, this, &DownloadsTableView::onContextMenu);
}

void DownloadsTableView::setupColumns()
{
    setColumnCount(ColCount);
    QStringList headers;
    headers << "File Name" << "Size" << "Downloaded" << "Status" << "Time Left" << "Transfer Rate" << "Last Try Date" << "Description";
    setHorizontalHeaderLabels(headers);

    horizontalHeader()->setStretchLastSection(true);
    horizontalHeader()->setSectionResizeMode(ColFileName, QHeaderView::Interactive);
    horizontalHeader()->resizeSection(ColFileName, 220);
    horizontalHeader()->resizeSection(ColSize, 90);
    horizontalHeader()->resizeSection(ColDownloaded, 95);
    horizontalHeader()->resizeSection(ColStatus, 115);
    horizontalHeader()->resizeSection(ColTimeLeft, 90);
    horizontalHeader()->resizeSection(ColTransferRate, 105);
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
        if (!entry.filename.isEmpty()) it->filename = entry.filename;
        if (!entry.category.isEmpty()) it->category = entry.category;
        if (!entry.description.isEmpty()) it->description = entry.description;
        if (entry.status == 3 || entry.status == 7 || entry.status == 2 || entry.status == 5) {
            it->errorMessage = "";
        } else if (!entry.errorMessage.isEmpty()) {
            if (it->errorMessage.isEmpty() || !entry.errorMessage.startsWith("Download process terminated")) {
                it->errorMessage = entry.errorMessage;
            }
        }
        if (entry.totalBytes > 0) it->totalBytes = entry.totalBytes;
        if (entry.downloadedBytes > 0) {
            it->downloadedBytes = entry.downloadedBytes;
        } else if (entry.status == 5 && it->totalBytes > 0) {
            it->downloadedBytes = it->totalBytes;
        } else if (entry.status != 6 && entry.status != 7 && entry.status != 5 && entry.status != 4 && entry.status != 3) {
            it->downloadedBytes = entry.downloadedBytes;
        }
        // If download ended (error, complete, cancelled, paused), immediately zero the transfer rate
        if (entry.status == 6 || entry.status == 5 || entry.status == 7 || entry.status == 3) {
            it->speedBytesPerSec = 0;
        } else if (entry.speedBytesPerSec > 0 || entry.status != 2) {
            it->speedBytesPerSec = entry.speedBytesPerSec;
        }
        if (entry.percent > 0.0 || (entry.status != 6 && entry.status != 7)) {
            it->percent = entry.percent;
        }
        it->status = entry.status;
        if (!entry.lastTryDate.isEmpty()) it->lastTryDate = entry.lastTryDate;
        if (!entry.finalPath.isEmpty()) it->finalPath = entry.finalPath;

        updateRowInPlace(*it);
        return;
    } else {
        m_entries.push_back(entry);
    }

    refreshTable();
}

int DownloadsTableView::activeDownloadCount() const
{
    int count = 0;
    for (const auto& e : m_entries) {
        if (e.status == 1 || e.status == 2 || e.status == 4) {
            count++;
        }
    }
    return count;
}

QStringList DownloadsTableView::jobIdsWithStatus(int status) const
{
    QStringList ids;
    for (const auto& e : m_entries) {
        if (e.status == status) ids << e.jobId;
    }
    return ids;
}

const TableDownloadEntry* DownloadsTableView::findEntry(const QString& jobId) const
{
    auto it = std::find_if(m_entries.begin(), m_entries.end(), [&](const TableDownloadEntry& e) { return e.jobId == jobId; });
    return it == m_entries.end() ? nullptr : &*it;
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

void DownloadsTableView::selectRowByJobId(const QString& jobId)
{
    for (int r = 0; r < rowCount(); ++r) {
        auto *item = this->item(r, ColFileName);
        if (item && item->data(Qt::UserRole).toString() == jobId) {
            selectRow(r);
            scrollToItem(item);
            return;
        }
    }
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
        if (entry.status == 6 /* DF_STATUS_ERROR */ && !entry.errorMessage.isEmpty()) {
            itemFileName->setToolTip(QString("%1\nError: %2").arg(entry.filename, entry.errorMessage));
        }
        setItem(row, ColFileName, itemFileName);

        setItem(row, ColSize, new QTableWidgetItem(formatBytes(entry.totalBytes)));
        setItem(row, ColDownloaded, new QTableWidgetItem(formatDownloaded(entry.downloadedBytes)));

        auto *itemStatus = new QTableWidgetItem(formatStatus(entry.status, entry.percent));

        if (entry.status == 6) {
            itemStatus->setForeground(QBrush(QColor("#FF5252"))); // Red
            if (!entry.errorMessage.isEmpty()) {
                itemStatus->setToolTip(QString("Failure reason: %1").arg(entry.errorMessage));
            }
        } else if (entry.status == 5) {
            itemStatus->setForeground(QBrush(QColor("#4CAF50"))); // Green
        } else if (entry.status == 2) {
            itemStatus->setForeground(QBrush(QColor("#00E5FF"))); // Cyan
        } else if (entry.status == 3) {
            itemStatus->setForeground(QBrush(QColor("#FFB74D"))); // Amber/Orange
        } else if (entry.status == 7) {
            itemStatus->setForeground(QBrush(QColor("#EF5350"))); // Coral/Muted Red
        }
        setItem(row, ColStatus, itemStatus);

        setItem(row, ColTimeLeft, new QTableWidgetItem(calculateTimeLeft(entry.totalBytes, entry.downloadedBytes, entry.speedBytesPerSec, entry.status)));
        setItem(row, ColTransferRate, new QTableWidgetItem(formatSpeed(entry.speedBytesPerSec, entry.status)));
        setItem(row, ColLastTryDate, new QTableWidgetItem(entry.lastTryDate));

        QString descText = entry.description;
        if (entry.status == 6 && !entry.errorMessage.isEmpty()) {
            descText = QString("Error: %1").arg(entry.errorMessage);
        }
        auto *itemDescription = new QTableWidgetItem(descText);
        if (entry.status == 6) {
            itemDescription->setForeground(QBrush(QColor("#FF8A65")));
            if (!entry.errorMessage.isEmpty()) {
                itemDescription->setToolTip(entry.errorMessage);
            }
        }
        setItem(row, ColDescription, itemDescription);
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

QString DownloadsTableView::formatDownloaded(uint64_t bytes) const
{
    if (bytes == 0) return "0.00 B";
    return formatBytes(bytes);
}

QString DownloadsTableView::formatSpeed(uint64_t bytesPerSec, int status) const

{
    if (status == 2 /* Downloading */ || status == 1 /* Connecting */ || status == 4 /* Assembling */) {
        if (bytesPerSec == 0) return "0.00 KB/s";
        return formatBytes(bytesPerSec) + "/s";
    }
    if (bytesPerSec == 0) return "-";
    return formatBytes(bytesPerSec) + "/s";
}

QString DownloadsTableView::formatStatus(int status, double percent) const
{
    switch (status) {
        case 0: return "Queued";
        case 1: return "Connecting...";
        case 2: return QString::asprintf("Downloading (%.1f%%)", percent);
        case 3: return percent > 0.0 ? QString::asprintf("Paused (%.1f%%)", percent) : "Paused";
        case 4: return "Assembling...";
        case 5: return "Complete";
        case 6: return "Error";
        case 7: return percent > 0.0 ? QString::asprintf("Stopped (%.1f%%)", percent) : "Stopped";
        case 8: return "Retrying...";
        case 9: return "Verifying...";
        case 10: return "Created";
        case 11: return "Removed";
        default: return "Unknown";
    }
}

QString DownloadsTableView::calculateTimeLeft(uint64_t total, uint64_t downloaded, uint64_t speed, int status) const
{
    if (status == 5 /* complete */) {
        return "00:00";
    }
    if (status != 2 /* downloading */) {
        return "-";
    }
    if (total == 0 || downloaded >= total) {
        return "-";
    }
    if (speed == 0) {
        return "Calculating...";
    }
    uint64_t remainingBytes = total - downloaded;
    uint64_t seconds = remainingBytes / speed;
    if (seconds > 3600) {
        return QString::asprintf("%02llu:%02llu:%02llu", (unsigned long long)(seconds / 3600), (unsigned long long)((seconds % 3600) / 60), (unsigned long long)(seconds % 60));
    }
    return QString::asprintf("%02llu:%02llu", (unsigned long long)(seconds / 60), (unsigned long long)(seconds % 60));
}

void DownloadsTableView::updateRowInPlace(const TableDownloadEntry& entry)
{
    for (int r = 0; r < rowCount(); ++r) {
        auto *itemFile = item(r, ColFileName);
        if (itemFile && itemFile->data(Qt::UserRole).toString() == entry.jobId) {
            // ColSize
            auto *itemSize = item(r, ColSize);
            if (itemSize) {
                QString szStr = formatBytes(entry.totalBytes);
                if (itemSize->text() != szStr) itemSize->setText(szStr);
            }

            // ColDownloaded
            auto *itemDl = item(r, ColDownloaded);
            if (itemDl) {
                QString dlStr = formatDownloaded(entry.downloadedBytes);
                if (itemDl->text() != dlStr) itemDl->setText(dlStr);
            }

            // ColStatus

            auto *itemStatus = item(r, ColStatus);
            if (itemStatus) {
                QString stStr = formatStatus(entry.status, entry.percent);
                if (itemStatus->text() != stStr) itemStatus->setText(stStr);
                if (entry.status == 6) {
                    itemStatus->setForeground(QBrush(QColor("#FF5252")));
                } else if (entry.status == 5) {
                    itemStatus->setForeground(QBrush(QColor("#4CAF50")));
                } else if (entry.status == 2) {
                    itemStatus->setForeground(QBrush(QColor("#00E5FF")));
                } else if (entry.status == 3) {
                    itemStatus->setForeground(QBrush(QColor("#FFB74D")));
                } else if (entry.status == 7) {
                    itemStatus->setForeground(QBrush(QColor("#EF5350")));
                }
            }

            // ColTimeLeft
            auto *itemTime = item(r, ColTimeLeft);
            if (itemTime) {
                QString tlStr = calculateTimeLeft(entry.totalBytes, entry.downloadedBytes, entry.speedBytesPerSec, entry.status);
                if (itemTime->text() != tlStr) itemTime->setText(tlStr);
            }

            // ColTransferRate
            auto *itemSpeed = item(r, ColTransferRate);
            if (itemSpeed) {
                QString spStr = formatSpeed(entry.speedBytesPerSec, entry.status);
                if (itemSpeed->text() != spStr) itemSpeed->setText(spStr);
            }

            // ColLastTryDate
            auto *itemDate = item(r, ColLastTryDate);
            if (itemDate && !entry.lastTryDate.isEmpty() && itemDate->text() != entry.lastTryDate) {
                itemDate->setText(entry.lastTryDate);
            }

            // ColDescription
            auto *itemDesc = item(r, ColDescription);
            if (itemDesc) {
                QString descText = entry.description;
                if (entry.status == 6 && !entry.errorMessage.isEmpty()) {
                    descText = QString("Error: %1").arg(entry.errorMessage);
                }
                if (!descText.isEmpty() && itemDesc->text() != descText) {
                    itemDesc->setText(descText);
                }
            }
            return;
        }
    }

    // Fallback: row not currently visible in filtered table, trigger refresh
    refreshTable();
}

void DownloadsTableView::onContextMenu(const QPoint& pos)
{
    int row = rowAt(pos.y());
    if (row < 0 || row >= rowCount()) return;

    QString jobId = selectedJobId();
    const TableDownloadEntry* entry = findEntry(jobId);
    if (!entry) return;

    QMenu menu(this);
    QAction* openAction = menu.addAction("Open");
    QAction* openFolderAction = menu.addAction("Open containing folder");

    bool hasFinalPath = !entry->finalPath.isEmpty();
    bool fileExists = hasFinalPath && QFile::exists(entry->finalPath);
    openAction->setEnabled(entry->status == 5 && fileExists);
    openFolderAction->setEnabled(entry->status == 5 && hasFinalPath);

    QAction* selected = menu.exec(viewport()->mapToGlobal(pos));
    if (selected == openAction && fileExists) {
        QDesktopServices::openUrl(QUrl::fromLocalFile(entry->finalPath));
    } else if (selected == openFolderAction && hasFinalPath) {
        QFileInfo fi(entry->finalPath);
        QDesktopServices::openUrl(QUrl::fromLocalFile(fi.absolutePath()));
    }
}


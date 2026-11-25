#include "DownloadsTableModel.h"
#include "AppTheme.h"
#include "Categories.h"
#include <QColor>
#include <QBrush>
#include <QIcon>
#include <QFileInfo>
#include <QHash>
#include <algorithm>

#if defined(Q_OS_WIN)
#include <windows.h>
#include <shellapi.h>
#endif

namespace {

QIcon iconForFile(const QString& filename)
{
    static QHash<QString, QIcon> s_cache;
    const QString ext = QFileInfo(filename).suffix().toLower();
    if (!ext.isEmpty() && s_cache.contains(ext)) {
        return s_cache.value(ext);
    }

#if defined(Q_OS_WIN)
    SHFILEINFOW shfi;
    ZeroMemory(&shfi, sizeof(shfi));
    const QString dummyPath = ext.isEmpty() ? QStringLiteral("file") : QStringLiteral("file.") + ext;
    const std::wstring wPath = dummyPath.toStdWString();
    if (SHGetFileInfoW(wPath.c_str(), FILE_ATTRIBUTE_NORMAL, &shfi, sizeof(shfi),
                       SHGFI_USEFILEATTRIBUTES | SHGFI_ICON | SHGFI_SMALLICON) && shfi.hIcon) {
        QPixmap pix = QPixmap::fromImage(QImage::fromHICON(shfi.hIcon));
        DestroyIcon(shfi.hIcon);
        if (!pix.isNull()) {
            QIcon ic(pix);
            if (!ext.isEmpty()) s_cache.insert(ext, ic);
            return ic;
        }
    }
#endif

    // The category icon (design/icons), tinted from the current theme; not cached here, so a
    // theme switch re-tints it (themedIcon keeps its own cache per colour).
    const QString cat = categoryForFilename(filename);
    if (cat == "Compressed") return themedIcon(QStringLiteral("compressed"));
    if (cat == "Documents") return themedIcon(QStringLiteral("documents"));
    if (cat == "Music") return themedIcon(QStringLiteral("music"));
    if (cat == "Programs") return themedIcon(QStringLiteral("programs"));
    if (cat == "Video") return themedIcon(QStringLiteral("video"));
    return themedIcon(QStringLiteral("file"));
}

} // namespace

DownloadsTableModel::DownloadsTableModel(QObject *parent)
    : QAbstractTableModel(parent)
{
}

int DownloadsTableModel::rowCount(const QModelIndex &parent) const
{
    if (parent.isValid()) return 0;
    return static_cast<int>(m_entries.size());
}

int DownloadsTableModel::columnCount(const QModelIndex &parent) const
{
    if (parent.isValid()) return 0;
    return ColCount;
}

QVariant DownloadsTableModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= static_cast<int>(m_entries.size())) {
        return QVariant();
    }

    const auto& entry = m_entries[index.row()];

    if (role == JobIdRole) {
        return entry.jobId;
    }

    if (role == SortRawRole) {
        switch (index.column()) {
            case ColFileName: return entry.filename.toLower();
            case ColSize: return static_cast<qulonglong>(entry.totalBytes);
            case ColDownloaded: return static_cast<qulonglong>(entry.downloadedBytes);
            case ColStatus: return entry.status;
            case ColTimeLeft: {
                if (entry.status == 5) return 0; // complete
                if (entry.status != 2 || entry.speedBytesPerSec == 0 || entry.totalBytes <= entry.downloadedBytes) {
                    return static_cast<qulonglong>(UINT64_MAX);
                }
                return static_cast<qulonglong>((entry.totalBytes - entry.downloadedBytes) / entry.speedBytesPerSec);
            }
            case ColTransferRate: return static_cast<qulonglong>(entry.speedBytesPerSec);
            case ColLastTryDate: return entry.lastTryDate;
            case ColDescription: return entry.description.toLower();
            default: return QVariant();
        }
    }

    if (role == Qt::DisplayRole) {
        switch (index.column()) {
            case ColFileName:
                return entry.filename.isEmpty() ? entry.jobId : entry.filename;
            case ColSize:
                return formatBytes(entry.totalBytes);
            case ColDownloaded:
                return formatDownloaded(entry.downloadedBytes);
            case ColStatus:
                return formatStatus(entry.status, entry.percent);
            case ColTimeLeft:
                return calculateTimeLeft(entry.totalBytes, entry.downloadedBytes, entry.speedBytesPerSec, entry.status);
            case ColTransferRate:
                return formatSpeed(entry.speedBytesPerSec, entry.status);
            case ColLastTryDate:
                return entry.lastTryDate;
            case ColDescription:
                if (entry.status == 6 /* Error */ && !entry.errorMessage.isEmpty()) {
                    return QString("Error: %1").arg(entry.errorMessage);
                }
                return entry.description;
            default:
                return QVariant();
        }
    }

    if (role == Qt::DecorationRole) {
        if (index.column() == ColFileName) {
            return iconForFile(entry.filename);
        }
        return QVariant();
    }

    if (role == PercentRole) return entry.percent;
    if (role == StatusRole) return entry.status;
    if (role == Qt::ForegroundRole) {
        if (index.column() == ColStatus) {
            // The current theme's tokens, read at paint time so a theme switch shows at once.
            const ThemeTokens::Colours& c = currentThemeColours();
            switch (entry.status) {
                case 6: return QBrush(QColor(c.dangerText));  // Error
                case 5: return QBrush(QColor(c.successText)); // Complete
                case 2: return QBrush(QColor(c.active));      // Downloading
                case 3: return QBrush(QColor(c.warningText)); // Paused
                case 7: return QBrush(QColor(c.dangerText));  // Stopped
                default: break;
            }
        } else if (index.column() == ColDescription && entry.status == 6) {
            return QBrush(QColor(currentThemeColours().dangerText));
        }
    }

    if (role == Qt::ToolTipRole) {
        if (entry.status == 6 && !entry.errorMessage.isEmpty()) {
            if (index.column() == ColFileName) {
                return QString("%1\nError: %2").arg(entry.filename, entry.errorMessage);
            } else if (index.column() == ColStatus) {
                return QString("Failure reason: %1").arg(entry.errorMessage);
            } else if (index.column() == ColDescription) {
                return entry.errorMessage;
            }
        }
        if (index.column() == ColDescription) {
            return entry.description;
        }
    }

    return QVariant();
}

QVariant DownloadsTableModel::headerData(int section, Qt::Orientation orientation, int role) const
{
    if (orientation == Qt::Horizontal && role == Qt::DisplayRole) {
        switch (section) {
            case ColFileName: return tr("File Name");
            case ColSize: return tr("Size");
            case ColDownloaded: return tr("Downloaded");
            case ColStatus: return tr("Status");
            case ColTimeLeft: return tr("Time Left");
            case ColTransferRate: return tr("Transfer Rate");
            case ColLastTryDate: return tr("Last Try Date");
            case ColDescription: return tr("Description");
            default: return QVariant();
        }
    }
    return QVariant();
}

void DownloadsTableModel::upsertDownload(const TableDownloadEntry& entry)
{
    auto it = std::find_if(m_entries.begin(), m_entries.end(), [&](const TableDownloadEntry& e) {
        return e.jobId == entry.jobId;
    });

    if (it != m_entries.end()) {
        int row = static_cast<int>(std::distance(m_entries.begin(), it));
        if (!entry.filename.isEmpty()) it->filename = entry.filename;
        if (!entry.category.isEmpty()) it->category = entry.category;
        if (!entry.description.isEmpty()) it->description = entry.description;
        if (entry.status == 3 || entry.status == 7 || entry.status == 2 || entry.status == 5) {
            it->errorMessage.clear();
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

        emit dataChanged(index(row, 0), index(row, ColCount - 1));
    } else {
        int newRow = static_cast<int>(m_entries.size());
        beginInsertRows(QModelIndex(), newRow, newRow);
        m_entries.push_back(entry);
        endInsertRows();
    }
}

bool DownloadsTableModel::removeDownload(const QString& jobId)
{
    auto it = std::find_if(m_entries.begin(), m_entries.end(), [&](const TableDownloadEntry& e) {
        return e.jobId == jobId;
    });
    if (it == m_entries.end()) {
        return false;
    }
    int row = static_cast<int>(std::distance(m_entries.begin(), it));
    beginRemoveRows(QModelIndex(), row, row);
    m_entries.erase(it);
    endRemoveRows();
    return true;
}

void DownloadsTableModel::clear()
{
    if (m_entries.empty()) return;
    beginResetModel();
    m_entries.clear();
    endResetModel();
}

const TableDownloadEntry* DownloadsTableModel::findEntry(const QString& jobId) const
{
    auto it = std::find_if(m_entries.begin(), m_entries.end(), [&](const TableDownloadEntry& e) {
        return e.jobId == jobId;
    });
    return it == m_entries.end() ? nullptr : &*it;
}

const TableDownloadEntry* DownloadsTableModel::entryAt(int row) const
{
    if (row < 0 || row >= static_cast<int>(m_entries.size())) return nullptr;
    return &m_entries[row];
}

int DownloadsTableModel::findRow(const QString& jobId) const
{
    for (size_t i = 0; i < m_entries.size(); ++i) {
        if (m_entries[i].jobId == jobId) {
            return static_cast<int>(i);
        }
    }
    return -1;
}

int DownloadsTableModel::activeDownloadCount() const
{
    int count = 0;
    for (const auto& e : m_entries) {
        if (e.status == 1 || e.status == 2 || e.status == 4) {
            count++;
        }
    }
    return count;
}

uint64_t DownloadsTableModel::totalSpeedBytesPerSec() const
{
    uint64_t total = 0;
    for (const auto& e : m_entries) {
        if (e.status == 1 || e.status == 2 || e.status == 4) {
            total += e.speedBytesPerSec;
        }
    }
    return total;
}

QStringList DownloadsTableModel::jobIdsWithStatus(int status) const
{
    QStringList ids;
    for (const auto& e : m_entries) {
        if (e.status == status) ids << e.jobId;
    }
    return ids;
}

QString DownloadsTableModel::formatBytes(uint64_t bytes)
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

QString DownloadsTableModel::formatDownloaded(uint64_t bytes)
{
    if (bytes == 0) return "0.00 B";
    return formatBytes(bytes);
}

QString DownloadsTableModel::formatSpeed(uint64_t bytesPerSec, int status)
{
    if (status == 2 /* Downloading */ || status == 1 /* Connecting */ || status == 4 /* Assembling */) {
        if (bytesPerSec == 0) return "0.00 KB/s";
        return formatBytes(bytesPerSec) + "/s";
    }
    if (bytesPerSec == 0) return "-";
    return formatBytes(bytesPerSec) + "/s";
}

QString DownloadsTableModel::formatStatus(int status, double percent)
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

QString DownloadsTableModel::calculateTimeLeft(uint64_t total, uint64_t downloaded, uint64_t speed, int status)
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
        return QString::asprintf("%02llu:%02llu:%02llu",
            (unsigned long long)(seconds / 3600),
            (unsigned long long)((seconds % 3600) / 60),
            (unsigned long long)(seconds % 60));
    }
    return QString::asprintf("%02llu:%02llu",
        (unsigned long long)(seconds / 60),
        (unsigned long long)(seconds % 60));
}

// --- DownloadsFilterProxyModel ---

DownloadsFilterProxyModel::DownloadsFilterProxyModel(QObject *parent)
    : QSortFilterProxyModel(parent)
{
    setSortCaseSensitivity(Qt::CaseInsensitive);
}

void DownloadsFilterProxyModel::setCategoryFilter(const QString& category)
{
    m_categoryFilter = category;
    invalidate();
}

void DownloadsFilterProxyModel::setSearchFilter(const QString& text)
{
    m_searchFilter = text.trimmed();
    invalidate();
}

bool DownloadsFilterProxyModel::filterAcceptsRow(int sourceRow, const QModelIndex &sourceParent) const
{
    auto *source = qobject_cast<DownloadsTableModel*>(sourceModel());
    if (!source) return true;

    const TableDownloadEntry* entry = source->entryAt(sourceRow);
    if (!entry) return false;

    // 1. Category check
    if (m_categoryFilter == "unfinished") {
        if (entry->status == 5 /* Complete */) return false;
    } else if (m_categoryFilter == "finished") {
        if (entry->status != 5 /* Complete */) return false;
    } else if (m_categoryFilter != "all" && !m_categoryFilter.startsWith("queue_") && m_categoryFilter != "queues") {
        if (entry->category.compare(m_categoryFilter, Qt::CaseInsensitive) != 0) {
            return false;
        }
    }

    // 2. Search query check
    if (!m_searchFilter.isEmpty()) {
        bool matches = entry->filename.contains(m_searchFilter, Qt::CaseInsensitive) ||
                       entry->description.contains(m_searchFilter, Qt::CaseInsensitive) ||
                       entry->jobId.contains(m_searchFilter, Qt::CaseInsensitive);
        if (!matches) return false;
    }

    return true;
}

QVariant DownloadsFilterProxyModel::headerData(int section, Qt::Orientation orientation, int role) const
{
    // Board "Desktop": caps column titles (the model keeps the plain names).
    const QVariant v = QSortFilterProxyModel::headerData(section, orientation, role);
    if (role == Qt::DisplayRole && orientation == Qt::Horizontal) return v.toString().toUpper();
    return v;
}

bool DownloadsFilterProxyModel::lessThan(const QModelIndex &sourceLeft, const QModelIndex &sourceRight) const
{
    QVariant leftVal = sourceModel()->data(sourceLeft, DownloadsTableModel::SortRawRole);
    QVariant rightVal = sourceModel()->data(sourceRight, DownloadsTableModel::SortRawRole);

    if (leftVal.userType() == QMetaType::ULongLong || leftVal.userType() == QMetaType::Int) {
        return leftVal.toULongLong() < rightVal.toULongLong();
    }

    return QString::compare(leftVal.toString(), rightVal.toString(), Qt::CaseInsensitive) < 0;
}


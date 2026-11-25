#ifndef DOWNLOADSTABLEMODEL_H
#define DOWNLOADSTABLEMODEL_H

#include <QAbstractTableModel>
#include <QSortFilterProxyModel>
#include <QString>
#include <vector>
#include "DownloadEntryMapper.h"

class DownloadsTableModel : public QAbstractTableModel {
    Q_OBJECT

public:
    enum Column {
        ColFileName = 0,
        ColSize,
        ColDownloaded,
        ColStatus,
        ColTimeLeft,
        ColTransferRate,
        ColLastTryDate,
        ColDescription,
        ColCount
    };

    enum CustomRoles {
        JobIdRole = Qt::UserRole,
        SortRawRole = Qt::UserRole + 1,
        PercentRole = Qt::UserRole + 2, // 0..100, for the row's mini segment bar (P13-2)
        StatusRole = Qt::UserRole + 3   // DF_STATUS_*
    };

    explicit DownloadsTableModel(QObject *parent = nullptr);
    ~DownloadsTableModel() override = default;

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    int columnCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QVariant headerData(int section, Qt::Orientation orientation, int role = Qt::DisplayRole) const override;

    // Mutators
    void upsertDownload(const TableDownloadEntry& entry);
    bool removeDownload(const QString& jobId);
    void clear();

    // Query helpers
    const TableDownloadEntry* findEntry(const QString& jobId) const;
    const TableDownloadEntry* entryAt(int row) const;
    int findRow(const QString& jobId) const;
    int activeDownloadCount() const;
    uint64_t totalSpeedBytesPerSec() const;
    QStringList jobIdsWithStatus(int status) const;
    const std::vector<TableDownloadEntry>& entries() const { return m_entries; }

    static QString formatBytes(uint64_t bytes);
    static QString formatDownloaded(uint64_t bytes);
    static QString formatSpeed(uint64_t bytesPerSec, int status = 2);
    static QString formatStatus(int status, double percent);
    static QString calculateTimeLeft(uint64_t total, uint64_t downloaded, uint64_t speed, int status = 2);

private:
    std::vector<TableDownloadEntry> m_entries;
};

class DownloadsFilterProxyModel : public QSortFilterProxyModel {
    Q_OBJECT

public:
    explicit DownloadsFilterProxyModel(QObject *parent = nullptr);

    void setCategoryFilter(const QString& category);
    QString categoryFilter() const { return m_categoryFilter; }

    void setSearchFilter(const QString& text);
    QString searchFilter() const { return m_searchFilter; }
    QVariant headerData(int section, Qt::Orientation orientation, int role = Qt::DisplayRole) const override;

protected:
    bool filterAcceptsRow(int sourceRow, const QModelIndex &sourceParent) const override;
    bool lessThan(const QModelIndex &sourceLeft, const QModelIndex &sourceRight) const override;

private:
    QString m_categoryFilter{"all"};
    QString m_searchFilter;
};

#endif // DOWNLOADSTABLEMODEL_H


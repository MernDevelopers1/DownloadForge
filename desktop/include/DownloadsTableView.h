#ifndef DOWNLOADSTABLEVIEW_H
#define DOWNLOADSTABLEVIEW_H

#include <QTableWidget>
#include <QString>
#include <cstdint>
#include <vector>
#include "DownloadEntryMapper.h"

class DownloadsTableView : public QTableWidget {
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

    explicit DownloadsTableView(QWidget *parent = nullptr);
    ~DownloadsTableView() override = default;

    void upsertDownload(const TableDownloadEntry& entry);
    void removeDownload(const QString& jobId);
    QString selectedJobId() const;
    void selectRowByJobId(const QString& jobId);
    void filterByCategory(const QString& category);
    int activeDownloadCount() const;
    QStringList jobIdsWithStatus(int status) const;
    const TableDownloadEntry* findEntry(const QString& jobId) const;

signals:
    void downloadDoubleClicked(const QString& jobId);

private slots:
    void onCellDoubleClicked(int row, int column);
    void onContextMenu(const QPoint& pos);

private:
    void setupColumns();
    QString formatBytes(uint64_t bytes) const;
    QString formatDownloaded(uint64_t bytes) const;
    QString formatSpeed(uint64_t bytesPerSec, int status = 2) const;
    QString formatStatus(int status, double percent) const;
    QString calculateTimeLeft(uint64_t total, uint64_t downloaded, uint64_t speed, int status = 2) const;

    void updateRowInPlace(const TableDownloadEntry& entry);

    std::vector<TableDownloadEntry> m_entries;
    QString m_activeFilter{"all"};
    void refreshTable();
};


#endif // DOWNLOADSTABLEVIEW_H

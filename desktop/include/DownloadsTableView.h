#ifndef DOWNLOADSTABLEVIEW_H
#define DOWNLOADSTABLEVIEW_H

#include <QTableView>
#include <QString>
#include <QStringList>
#include "DownloadsTableModel.h"
#include <downloadforge.h>

class DownloadsTableView : public QTableView {
    Q_OBJECT

public:
    using Column = DownloadsTableModel::Column;

    explicit DownloadsTableView(QWidget *parent = nullptr);
    ~DownloadsTableView() override = default;

    void setEngineHandle(df_engine_handle_t handle) { m_engineHandle = handle; }

    void upsertDownload(const TableDownloadEntry& entry);
    void removeDownload(const QString& jobId);
    QString selectedJobId() const;
    QStringList selectedJobIds() const;
    void selectRowByJobId(const QString& jobId);
    // Selects, scrolls to and focuses the row of `jobId`. Returns false when it is not listed.
    bool focusJob(const QString& jobId);
    void filterByCategory(const QString& category);
    void setSearchFilter(const QString& text);

    int activeDownloadCount() const;
    // Every listed download, whatever the filters (the empty state, P13-2).
    int entryCount() const;
    uint64_t totalSpeedBytesPerSec() const;
    QStringList jobIdsWithStatus(int status) const;
    const TableDownloadEntry* findEntry(const QString& jobId) const;

    DownloadsTableModel* sourceModel() const { return m_sourceModel; }
    DownloadsFilterProxyModel* proxyModel() const { return m_proxyModel; }

    void saveLayoutState();
    void restoreLayoutState();

signals:
    void downloadDoubleClicked(const QString& jobId);
    void deleteRequested(const QStringList& jobIds);
    void redownloadRequested(const QString& jobId);
    void pauseRequested(const QString& jobId);
    void resumeRequested(const QString& jobId);
    void moveToQueueRequested(const QString& jobId, const QString& queueName);
    void searchShortcutTriggered();
    // An expired adaptive/SABR job: its page was opened; the next handoff from it refreshes the job.
    void browserRefreshRequested(const QString& jobId);
    // focusJob() cleared the search/category filter to show a row.
    void filtersReset();
    // A download was added to or removed from the list.
    void entryCountChanged(int count);

protected:
    void keyPressEvent(QKeyEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;

private slots:
    void onDoubleClicked(const QModelIndex &index);
    void onContextMenu(const QPoint& pos);
    void onRefreshAddress(const QString& jobId);
    void onHeaderContextMenu(const QPoint& pos);

private:
    void setupColumns();

    DownloadsTableModel *m_sourceModel{nullptr};
    DownloadsFilterProxyModel *m_proxyModel{nullptr};
    df_engine_handle_t m_engineHandle{nullptr};
};

#endif // DOWNLOADSTABLEVIEW_H

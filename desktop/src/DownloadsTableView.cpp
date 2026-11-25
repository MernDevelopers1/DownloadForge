#include "DownloadsTableView.h"
#include "NoticeDialog.h"
#include "DownloadRowDelegate.h"
#include <QMouseEvent>
#include <QLineEdit>
#include <QHeaderView>
#include <QMenu>
#include <QDesktopServices>
#include <QUrl>
#include <QFileInfo>
#include <QFile>
#include <QGuiApplication>
#include <QClipboard>
#include <QMessageBox>
#include <QPushButton>
#include "JobOrigin.h"
#include <QKeyEvent>
#include <QSettings>

DownloadsTableView::DownloadsTableView(QWidget *parent)
    : QTableView(parent)
    , m_sourceModel(new DownloadsTableModel(this))
    , m_proxyModel(new DownloadsFilterProxyModel(this))
{
    m_proxyModel->setSourceModel(m_sourceModel);
    setModel(m_proxyModel);

    setupColumns();
    setContextMenuPolicy(Qt::CustomContextMenu);

    connect(this, &QTableView::doubleClicked, this, &DownloadsTableView::onDoubleClicked);
    connect(this, &QTableView::customContextMenuRequested, this, &DownloadsTableView::onContextMenu);
    for (auto signal : {&QAbstractItemModel::rowsInserted, &QAbstractItemModel::rowsRemoved})
        connect(m_sourceModel, signal, this, [this]() { emit entryCountChanged(m_sourceModel->rowCount()); });
    connect(m_sourceModel, &QAbstractItemModel::modelReset, this, [this]() { emit entryCountChanged(m_sourceModel->rowCount()); });
}

int DownloadsTableView::entryCount() const
{
    return m_sourceModel->rowCount();
}

void DownloadsTableView::mousePressEvent(QMouseEvent* event)
{
    // The checkbox at the start of a row (board "Desktop") toggles that row only.
    const QModelIndex idx = indexAt(event->position().toPoint());
    if (idx.isValid() && event->button() == Qt::LeftButton && idx.column() == Column::ColFileName) {
        const QRect cell = visualRect(idx);
        if (event->position().x() < cell.left() + 8 + DownloadRowDelegate::kCheckboxWidth) {
            selectionModel()->select(idx, QItemSelectionModel::Toggle | QItemSelectionModel::Rows);
            selectionModel()->setCurrentIndex(idx, QItemSelectionModel::NoUpdate);
            event->accept();
            return;
        }
    }
    QTableView::mousePressEvent(event);
}

void DownloadsTableView::setupColumns()
{
    horizontalHeader()->setStretchLastSection(true);
    // Columns can be reordered by dragging and hidden from the header's context menu; both are
    // part of the header state saved in saveLayoutState() (UI layout, not a SCHEMA setting).
    horizontalHeader()->setSectionsMovable(true);
    horizontalHeader()->setContextMenuPolicy(Qt::CustomContextMenu);
    connect(horizontalHeader(), &QHeaderView::customContextMenuRequested, this, &DownloadsTableView::onHeaderContextMenu);
    horizontalHeader()->setSectionResizeMode(Column::ColFileName, QHeaderView::Interactive);
    horizontalHeader()->resizeSection(Column::ColFileName, 220);
    horizontalHeader()->resizeSection(Column::ColSize, 90);
    horizontalHeader()->resizeSection(Column::ColDownloaded, 95);
    horizontalHeader()->resizeSection(Column::ColStatus, 150);
    horizontalHeader()->resizeSection(Column::ColTimeLeft, 90);
    horizontalHeader()->resizeSection(Column::ColTransferRate, 105);
    horizontalHeader()->resizeSection(Column::ColLastTryDate, 140);

    setSelectionBehavior(QAbstractItemView::SelectRows);
    setSelectionMode(QAbstractItemView::ExtendedSelection);
    setEditTriggers(QAbstractItemView::NoEditTriggers);
    verticalHeader()->setVisible(false);
    // Board "Desktop": one painter for the rows, tall rows, no grid.
    setItemDelegate(new DownloadRowDelegate(this));
    verticalHeader()->setDefaultSectionSize(DownloadRowDelegate::kRowHeight);
    verticalHeader()->setSectionResizeMode(QHeaderView::Fixed);
    setShowGrid(false);
    setAlternatingRowColors(false);
    setMouseTracking(true);
    setFrameShape(QFrame::NoFrame);
    setSortingEnabled(true);
    sortByColumn(Column::ColLastTryDate, Qt::DescendingOrder);

    restoreLayoutState();
}

void DownloadsTableView::saveLayoutState()
{
    QSettings settings;
    settings.setValue("ui/table_header_state", horizontalHeader()->saveState());
}

void DownloadsTableView::restoreLayoutState()
{
    QSettings settings;
    QByteArray state = settings.value("ui/table_header_state").toByteArray();
    if (!state.isEmpty()) {
        horizontalHeader()->restoreState(state);
    }
}

void DownloadsTableView::upsertDownload(const TableDownloadEntry& entry)
{
    m_sourceModel->upsertDownload(entry);
}

void DownloadsTableView::removeDownload(const QString& jobId)
{
    m_sourceModel->removeDownload(jobId);
}

int DownloadsTableView::activeDownloadCount() const
{
    return m_sourceModel->activeDownloadCount();
}

uint64_t DownloadsTableView::totalSpeedBytesPerSec() const
{
    return m_sourceModel->totalSpeedBytesPerSec();
}

QStringList DownloadsTableView::jobIdsWithStatus(int status) const
{
    return m_sourceModel->jobIdsWithStatus(status);
}

const TableDownloadEntry* DownloadsTableView::findEntry(const QString& jobId) const
{
    return m_sourceModel->findEntry(jobId);
}

QString DownloadsTableView::selectedJobId() const
{
    QModelIndex current = currentIndex();
    if (!current.isValid()) {
        QModelIndexList selected = selectionModel()->selectedRows();
        if (!selected.isEmpty()) {
            current = selected.first();
        }
    }
    if (!current.isValid()) return QString();

    QModelIndex sourceIdx = m_proxyModel->mapToSource(current);
    return m_sourceModel->data(sourceIdx, DownloadsTableModel::JobIdRole).toString();
}

QStringList DownloadsTableView::selectedJobIds() const
{
    QStringList ids;
    QModelIndexList selectedRows = selectionModel()->selectedRows();
    for (const auto& proxyIdx : selectedRows) {
        QModelIndex sourceIdx = m_proxyModel->mapToSource(proxyIdx);
        QString id = m_sourceModel->data(sourceIdx, DownloadsTableModel::JobIdRole).toString();
        if (!id.isEmpty() && !ids.contains(id)) {
            ids.append(id);
        }
    }
    return ids;
}

void DownloadsTableView::selectRowByJobId(const QString& jobId)
{
    int sourceRow = m_sourceModel->findRow(jobId);
    if (sourceRow < 0) return;

    QModelIndex sourceIdx = m_sourceModel->index(sourceRow, 0);
    QModelIndex proxyIdx = m_proxyModel->mapFromSource(sourceIdx);
    if (proxyIdx.isValid()) {
        selectRow(proxyIdx.row());
        scrollTo(proxyIdx);
    }
}

bool DownloadsTableView::focusJob(const QString& jobId)
{
    if (jobId.isEmpty() || m_sourceModel->findRow(jobId) < 0) return false;
    // A search or category filter may hide the row; clear them so the row can be shown.
    QModelIndex proxyIdx = m_proxyModel->mapFromSource(m_sourceModel->index(m_sourceModel->findRow(jobId), 0));
    if (!proxyIdx.isValid()) {
        m_proxyModel->setSearchFilter(QString());
        m_proxyModel->setCategoryFilter("all");
        emit filtersReset();
        proxyIdx = m_proxyModel->mapFromSource(m_sourceModel->index(m_sourceModel->findRow(jobId), 0));
    }
    if (!proxyIdx.isValid()) return false;
    selectionModel()->setCurrentIndex(proxyIdx, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
    scrollTo(proxyIdx);
    setFocus(Qt::OtherFocusReason);
    return true;
}

void DownloadsTableView::onHeaderContextMenu(const QPoint& pos)
{
    QMenu menu(this);
    auto* header = horizontalHeader();
    int visible = 0;
    for (int col = 0; col < m_sourceModel->columnCount(); ++col) {
        if (!header->isSectionHidden(col)) ++visible;
    }
    for (int col = 0; col < m_sourceModel->columnCount(); ++col) {
        QAction* a = menu.addAction(m_sourceModel->headerData(col, Qt::Horizontal).toString());
        a->setCheckable(true);
        a->setChecked(!header->isSectionHidden(col));
        // The file name column and the last visible column cannot be hidden.
        a->setEnabled(col != Column::ColFileName && !(visible == 1 && !header->isSectionHidden(col)));
        connect(a, &QAction::toggled, this, [header, col](bool on) { header->setSectionHidden(col, !on); });
    }
    menu.exec(header->mapToGlobal(pos));
}

void DownloadsTableView::filterByCategory(const QString& category)
{
    m_proxyModel->setCategoryFilter(category);
}

void DownloadsTableView::setSearchFilter(const QString& text)
{
    m_proxyModel->setSearchFilter(text);
}

void DownloadsTableView::keyPressEvent(QKeyEvent *event)
{
    if (event->key() == Qt::Key_Delete) {
        QStringList ids = selectedJobIds();
        if (!ids.isEmpty()) {
            emit deleteRequested(ids);
            event->accept();
            return;
        }
    } else if (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) {
        QString id = selectedJobId();
        if (!id.isEmpty()) {
            emit downloadDoubleClicked(id);
            event->accept();
            return;
        }
    } else if (event->modifiers() & Qt::ControlModifier && event->key() == Qt::Key_F) {
        emit searchShortcutTriggered();
        event->accept();
        return;
    }

    QTableView::keyPressEvent(event);
}

void DownloadsTableView::onDoubleClicked(const QModelIndex &index)
{
    if (!index.isValid()) return;
    QModelIndex sourceIdx = m_proxyModel->mapToSource(index);
    QString jobId = m_sourceModel->data(sourceIdx, DownloadsTableModel::JobIdRole).toString();
    if (!jobId.isEmpty()) {
        emit downloadDoubleClicked(jobId);
    }
}

void DownloadsTableView::onContextMenu(const QPoint& pos)
{
    QModelIndex proxyIdx = indexAt(pos);
    if (!proxyIdx.isValid()) return;

    QModelIndex sourceIdx = m_proxyModel->mapToSource(proxyIdx);
    QString jobId = m_sourceModel->data(sourceIdx, DownloadsTableModel::JobIdRole).toString();
    const TableDownloadEntry* entry = m_sourceModel->findEntry(jobId);
    if (!entry) return;

    // Board "ContextMenu". Shortcut hints only for keys the list really handles.
    QMenu menu(this);
    menu.setObjectName(QStringLiteral("downloadContextMenu"));
    QAction* openAction = menu.addAction(tr("Open"));
    QAction* openFolderAction = menu.addAction(tr("Open containing folder"));
    menu.addSeparator();
    QAction* pauseAction = menu.addAction(tr("Pause"));
    QAction* resumeAction = menu.addAction(tr("Resume"));
    QAction* refreshAddressAction = menu.addAction(tr("Refresh address..."));
    QAction* redownloadAction = menu.addAction(tr("Redownload"));
    menu.addSeparator();

    // Every queue the engine knows, including user-created ones.
    QMenu* queueMenu = menu.addMenu(tr("Move to queue"));
    QStringList queueNames{"Main download queue", "Synchronization queue"};
    if (m_engineHandle) {
        df_queue_info_t* qlist = nullptr;
        uint32_t qcount = 0;
        if (df_queue_list(m_engineHandle, &qlist, &qcount) == DF_OK && qlist) {
            for (uint32_t i = 0; i < qcount; ++i) {
                const QString n = QString::fromUtf8(qlist[i].name);
                if (!queueNames.contains(n)) queueNames << n;
            }
            df_queue_list_free(qlist, qcount);
        }
    }
    QList<QAction*> queueActions;
    for (const QString& n : queueNames) {
        QAction* a = queueMenu->addAction(n);
        a->setData(n);
        queueActions << a;
    }

    QAction* copyUrlAction = menu.addAction(tr("Copy URL"));
    QAction* propertiesAction = menu.addAction(tr("Properties") + QStringLiteral("\tEnter"));
    menu.addSeparator();
    QAction* deleteAction = menu.addAction(tr("Delete") + QStringLiteral("\tDel"));

    bool hasFinalPath = !entry->finalPath.isEmpty();
    bool fileExists = hasFinalPath && QFile::exists(entry->finalPath);
    openAction->setEnabled(entry->status == 5 && fileExists);
    openFolderAction->setEnabled(entry->status == 5 && hasFinalPath);

    bool isRunning = (entry->status == 1 || entry->status == 2 || entry->status == 4
                      || entry->status == 8 || entry->status == 9);
    refreshAddressAction->setEnabled(!isRunning && entry->status != 5);
    pauseAction->setEnabled(isRunning || entry->status == 0);
    resumeAction->setEnabled(entry->status == 3 || entry->status == 6 || entry->status == 7 || entry->status == 0);

    QAction* selected = menu.exec(viewport()->mapToGlobal(pos));
    if (!selected) return;

    if (selected == openAction && fileExists) {
        QDesktopServices::openUrl(QUrl::fromLocalFile(entry->finalPath));
    } else if (selected == openFolderAction && hasFinalPath) {
        QFileInfo fi(entry->finalPath);
        QDesktopServices::openUrl(QUrl::fromLocalFile(fi.absolutePath()));
    } else if (selected == pauseAction) {
        emit pauseRequested(jobId);
    } else if (selected == resumeAction) {
        emit resumeRequested(jobId);
    } else if (selected == copyUrlAction) {
        QGuiApplication::clipboard()->setText(entry->description);
    } else if (selected == redownloadAction) {
        emit redownloadRequested(jobId);
    } else if (selected == refreshAddressAction) {
        onRefreshAddress(jobId);
    } else if (queueActions.contains(selected)) {
        for (const QString& id : selectedJobIds().isEmpty() ? QStringList{jobId} : selectedJobIds()) {
            emit moveToQueueRequested(id, selected->data().toString());
        }
    } else if (selected == propertiesAction) {
        emit downloadDoubleClicked(jobId);
    } else if (selected == deleteAction) {
        emit deleteRequested(selectedJobIds());
    }
}

void DownloadsTableView::onRefreshAddress(const QString& jobId)
{
    const TableDownloadEntry* entry = m_sourceModel->findEntry(jobId);
    if (!entry) return;

    if (entry->status == 1 || entry->status == 2 || entry->status == 4 || entry->status == 8 || entry->status == 9) {
        QMessageBox::warning(this, tr("Download Active"),
            tr("The download is currently active. Please pause the download before refreshing its address."));
        return;
    }

    // Separate video/audio (or SABR) streams expire together and are only valid for the browser
    // session that requested them: they are refreshed from the video's page, never typed (O-3).
    const JobOrigin origin = jobOrigin(m_engineHandle, jobId);
    if (needsBrowserRefresh(origin)) {
        QMessageBox msgBox(this);
        msgBox.setWindowTitle(tr("Refresh from the browser"));
        const bool canOpen = isOpenablePage(origin.pageUrl);
        msgBox.setText(canOpen
            ? tr("This download has separate video and audio streams, which expire.\n\n"
                 "DownloadForge opens the video's page. Choose the same quality from the "
                 "DownloadForge menu there and this download continues with the new streams.")
            : tr("This download has separate video and audio streams, which expire.\n\n"
                 "Open the video's page in your browser and choose the same quality from the "
                 "DownloadForge menu there; this download continues with the new streams."));
        QAbstractButton* go = msgBox.addButton(canOpen ? tr("Open page") : tr("Wait for the browser"),
                                               QMessageBox::AcceptRole);
        msgBox.addButton(QMessageBox::Cancel);
        msgBox.exec();
        if (msgBox.clickedButton() == go) {
            if (canOpen) QDesktopServices::openUrl(QUrl(origin.pageUrl));
            emit browserRefreshRequested(jobId);
        }
        return;
    }

    // Board "RefreshAddr": the progress kept, the new link, Cancel | Refresh and resume.
    const QString kept = entry->downloadedBytes > 0
        ? tr("the %1 already downloaded is kept").arg(DownloadsTableModel::formatBytes(entry->downloadedBytes))
        : tr("the download starts again from the new link");
    NoticeDialog dlg(tr("Refresh download address"),
                     tr("The old link may have expired. Paste a fresh link to the same file and %1.").arg(kept), this);
    dlg.setObjectName(QStringLiteral("refreshDialog"));
    QLineEdit* edit = dlg.addField(tr("NEW &ADDRESS"), entry->description, QStringLiteral("editNewAddress"));
    dlg.addNote(tr("DownloadForge checks that the new link gives the same file and size before it resumes."), "muted");
    dlg.addButton(tr("Cancel"), NoticeDialog::Role::Normal, QStringLiteral("btnCancel"));
    QPushButton* go = dlg.addButton(tr("Refresh and resume"), NoticeDialog::Role::Accent, QStringLiteral("btnRefresh"));
    edit->selectAll();
    edit->setFocus();
    if (dlg.exec() != QDialog::Accepted || dlg.clickedButton() != go) return;
    const QString newUrl = edit->text().trimmed();
    if (newUrl.isEmpty()) return;

    if (!m_engineHandle) {
        QMessageBox::warning(this, tr("Engine Error"), tr("Engine handle is not available."));
        return;
    }

    int32_t rc = df_download_refresh_url(
        m_engineHandle,
        jobId.toUtf8().constData(),
        newUrl.toUtf8().constData(),
        nullptr
    );

    if (rc == DF_OK) {
        // Keep the table's address in step with the engine's, then resume (the button says so).
        TableDownloadEntry updated = *entry;
        updated.description = newUrl;
        updated.status = 0; // DF_STATUS_QUEUED
        m_sourceModel->upsertDownload(updated);
        df_download_start(m_engineHandle, jobId.toUtf8().constData());
    } else if (rc == DF_ERR_ALREADY_RUNNING) {
        QMessageBox::warning(this, tr("Download Active"),
            tr("Cannot refresh address while the download is running. Please pause the job first."));
    } else if (rc == DF_ERR_ENGINE) {
        // Catalogue text (A5.14); the FFI owns the user-facing wording.
        const char* msg = df_error_catalog_message("REFRESH_MISMATCH");
        QMessageBox::critical(this, tr("Refresh Mismatch"),
            msg && *msg ? QString::fromUtf8(msg)
                        : tr("The refreshed link points to a different file or size and cannot be used."));
    } else {
        QMessageBox::warning(this, tr("Refresh Failed"),
            tr("Failed to refresh download address (code %1).").arg(rc));
    }
}

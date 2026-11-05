#include "MainWindow.h"
#include "AddDownloadDialog.h"
#include "SchedulerDialog.h"
#include "SiteManagerDialog.h"
#include "OptionsDialog.h"
#include "DownloadCompleteDialog.h"
#include <QLineEdit>
#include <QShortcut>
#include <QToolButton>
#include <QInputDialog>
#include <QSettings>
#include <QMenuBar>
#include <QMenu>
#include <QMessageBox>
#include <QVBoxLayout>
#include <QLabel>
#include <QDateTime>
#include <QStandardPaths>
#include <QDir>
#include <QSystemTrayIcon>
#include <QProcess>
#include <QLocalServer>
#include <QLocalSocket>
#include <QJsonDocument>
#include <QJsonObject>
#include <QFile>
#include <QFileInfo>
#include <QCoreApplication>
#include <QUuid>
#include <QTimer>
#include <QApplication>
#include <QFileDialog>
#include <QRegularExpression>
#include "AppPaths.h"
#include "Categories.h"

MainWindow::MainWindow(QWidget *parent)
    : QMainWindow(parent)
{
    setWindowTitle(QString("DownloadForge %1 - Internet Download Manager").arg(df_version()));
    setWindowIcon(QIcon(":/branding/app-logo.png"));
    resize(1024, 620);

    qRegisterMetaType<quint64>("quint64");
    qRegisterMetaType<quint32>("quint32");
    qRegisterMetaType<std::vector<VisualizerSegment>>("std::vector<VisualizerSegment>");

    connect(this, &MainWindow::progressReceived, this, &MainWindow::onProgressEvent, Qt::QueuedConnection);

    setupUi();
    setupEngine();
    setupIpcServer();
}

MainWindow::~MainWindow()
{
    if (m_localServer) {
        m_localServer->close();
        QFile::remove(AppPaths::ipcInfoFile());
    }
    if (m_engineHandle) {
        df_engine_destroy(m_engineHandle);
        m_engineHandle = nullptr;
    }
}

void MainWindow::setupUi()
{
    createMenus();

    // Toolbar
    m_toolbar = new ToolbarView(this);
    addToolBar(Qt::TopToolBarArea, m_toolbar);

    connect(m_toolbar, &ToolbarView::addUrlRequested, this, &MainWindow::onAddUrl);
    connect(m_toolbar, &ToolbarView::resumeRequested, this, &MainWindow::onResumeSelected);
    connect(m_toolbar, &ToolbarView::pauseRequested, this, &MainWindow::onPauseSelected);
    connect(m_toolbar, &ToolbarView::stopRequested, this, &MainWindow::onStopSelected);
    connect(m_toolbar, &ToolbarView::stopAllRequested, this, &MainWindow::onStopAll);
    connect(m_toolbar, &ToolbarView::deleteRequested, this, &MainWindow::onDeleteSelected);
    connect(m_toolbar, &ToolbarView::deleteCompletedRequested, this, &MainWindow::onDeleteCompleted);
    connect(m_toolbar, &ToolbarView::optionsRequested, this, &MainWindow::onOptions);
    connect(m_toolbar, &ToolbarView::schedulerRequested, this, &MainWindow::onScheduler);
    connect(m_toolbar, &ToolbarView::startQueueRequested, this, &MainWindow::onStartQueue);
    connect(m_toolbar, &ToolbarView::stopQueueRequested, this, &MainWindow::onStopQueue);

    // Splitter with Categories and Downloads Table
    m_splitter = new QSplitter(Qt::Horizontal, this);

    m_categoryTree = new CategoryTreeView(m_splitter);
    m_categoryTree->setMinimumWidth(180);
    connect(m_categoryTree, &CategoryTreeView::categorySelected, this, &MainWindow::onCategorySelected);

    auto *tableContainer = new QWidget(m_splitter);
    auto *tableLayout = new QVBoxLayout(tableContainer);
    tableLayout->setContentsMargins(0, 0, 0, 0);
    tableLayout->setSpacing(0);

    m_storageWarningBanner = new QLabel(tableContainer);
    m_storageWarningBanner->setStyleSheet("background-color: #B71C1C; color: #FFFFFF; font-weight: bold; padding: 8px; border-bottom: 1px solid #E57373;");
    m_storageWarningBanner->setWordWrap(true);
    m_storageWarningBanner->setVisible(false);
    tableLayout->addWidget(m_storageWarningBanner);

    m_searchEdit = new QLineEdit(tableContainer);
    m_searchEdit->setPlaceholderText(tr("Search downloads (Ctrl+F)..."));
    m_searchEdit->setClearButtonEnabled(true);
    m_searchEdit->setStyleSheet(
        "QLineEdit { background-color: #161B22; color: #FFFFFF; border: 1px solid #30363D; "
        "border-radius: 4px; padding: 5px 8px; margin: 4px; font-size: 13px; }"
        "QLineEdit:focus { border: 1px solid #00E5FF; }"
    );
    tableLayout->addWidget(m_searchEdit);

    m_downloadsTable = new DownloadsTableView(tableContainer);
    connect(m_downloadsTable, &DownloadsTableView::downloadDoubleClicked, this, &MainWindow::onDownloadDoubleClicked);
    connect(m_searchEdit, &QLineEdit::textChanged, m_downloadsTable, &DownloadsTableView::setSearchFilter);
    connect(m_downloadsTable, &DownloadsTableView::searchShortcutTriggered, this, [this]() {
        if (m_searchEdit) {
            m_searchEdit->setFocus();
            m_searchEdit->selectAll();
        }
    });
    connect(m_downloadsTable, &DownloadsTableView::deleteRequested, this, &MainWindow::onDeleteSelected);
    connect(m_downloadsTable, &DownloadsTableView::redownloadRequested, this, [this](const QString& jobId) {
        const TableDownloadEntry* entry = m_downloadsTable->findEntry(jobId);
        if (!entry) return;
        QString url = entry->description;
        QString filename = entry->filename;
        QString cat = entry->category;
        removeJob(jobId);
        handleIncomingDownload(url, filename, cat);
    });
    tableLayout->addWidget(m_downloadsTable);

    auto *findShortcut = new QShortcut(QKeySequence::Find, this);
    connect(findShortcut, &QShortcut::activated, this, [this]() {
        if (m_searchEdit) {
            m_searchEdit->setFocus();
            m_searchEdit->selectAll();
        }
    });

    m_splitter->addWidget(m_categoryTree);
    m_splitter->addWidget(tableContainer);
    m_splitter->setStretchFactor(0, 0);
    m_splitter->setStretchFactor(1, 1);
    m_splitter->setSizes({210, 814});

    setCentralWidget(m_splitter);

    // Status Bar
    m_statusActiveCount = new QLabel("Active: 0", this);
    m_statusTotalSpeed = new QLabel("Speed: 0.00 B/s", this);

    m_btnSpeedLimiterToggle = new QToolButton(this);
    m_btnSpeedLimiterToggle->setIcon(QIcon(":/toolbar/tb-speed-limiter.png"));
    m_btnSpeedLimiterToggle->setText("Limiter: Off");
    m_btnSpeedLimiterToggle->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    m_btnSpeedLimiterToggle->setCheckable(true);
    m_btnSpeedLimiterToggle->setPopupMode(QToolButton::MenuButtonPopup);
    m_btnSpeedLimiterToggle->setToolTip(tr("Speed Limiter: Click to toggle global download bandwidth throttling"));
    m_btnSpeedLimiterToggle->setStyleSheet(
        "QToolButton { background-color: #161B22; color: #C9D1D9; border: 1px solid #30363D; border-radius: 3px; padding: 2px 6px; font-size: 11px; }"
        "QToolButton:hover { border-color: #00E5FF; color: #FFFFFF; }"
        "QToolButton:checked { background-color: #0D2D3A; border-color: #00E5FF; color: #00E5FF; font-weight: bold; }"
    );

    auto *limiterMenu = new QMenu(m_btnSpeedLimiterToggle);
    auto *actOff = limiterMenu->addAction(tr("Turn Off (Unlimited)"), [this]() { applyGlobalSpeedLimit(0); });
    limiterMenu->addSeparator();
    limiterMenu->addAction("50 KB/s", [this]() { applyGlobalSpeedLimit(50); });
    limiterMenu->addAction("100 KB/s", [this]() { applyGlobalSpeedLimit(100); });
    limiterMenu->addAction("250 KB/s", [this]() { applyGlobalSpeedLimit(250); });
    limiterMenu->addAction("500 KB/s", [this]() { applyGlobalSpeedLimit(500); });
    limiterMenu->addAction("1000 KB/s (1 MB/s)", [this]() { applyGlobalSpeedLimit(1000); });
    limiterMenu->addAction("2000 KB/s (2 MB/s)", [this]() { applyGlobalSpeedLimit(2000); });
    limiterMenu->addSeparator();
    limiterMenu->addAction(tr("Custom limit..."), [this]() {
        bool ok = false;
        int val = QInputDialog::getInt(this, tr("Global Speed Limit"), tr("Speed limit in KB/s (0 = unlimited):"), 500, 0, 1000000, 50, &ok);
        if (ok) {
            applyGlobalSpeedLimit(static_cast<uint64_t>(val));
        }
    });
    m_btnSpeedLimiterToggle->setMenu(limiterMenu);

    connect(m_btnSpeedLimiterToggle, &QToolButton::clicked, this, [this](bool checked) {
        if (!checked) {
            applyGlobalSpeedLimit(0);
        } else {
            char buf[32] = {0};
            uint64_t limit = 500;
            if (m_engineHandle && df_setting_get(m_engineHandle, "connection.global_speed_limit_kbps", buf, sizeof(buf)) == DF_OK) {
                uint64_t parsed = QString::fromUtf8(buf).toULongLong();
                if (parsed > 0) limit = parsed;
            }
            applyGlobalSpeedLimit(limit);
        }
    });

    m_statusEngineState = new QLabel("Engine: Ready (Rust C-ABI)", this);

    statusBar()->addPermanentWidget(m_statusActiveCount, 1);
    statusBar()->addPermanentWidget(m_statusTotalSpeed, 1);
    statusBar()->addPermanentWidget(m_btnSpeedLimiterToggle, 0);
    statusBar()->addPermanentWidget(m_statusEngineState, 2);

    setupSystemTray();
}

// In MERN terms: Initializing the System Tray Taskbar Icon (like electron.Tray)
void MainWindow::setupSystemTray()
{
    m_trayIcon = new QSystemTrayIcon(QIcon(":/branding/tray-idle.png"), this);
    auto *trayMenu = new QMenu(this);
    trayMenu->addAction(tr("Show DownloadForge"), this, &MainWindow::bringToFront);
    trayMenu->addSeparator();
    trayMenu->addAction(tr("Pause all"), this, &MainWindow::onStopAll);
    trayMenu->addAction(tr("Resume all"), this, &MainWindow::onResumeAll);
    trayMenu->addSeparator();

    auto *speedMenu = trayMenu->addMenu(tr("Speed limit"));
    speedMenu->addAction(tr("Turn Off (Unlimited)"), [this]() { applyGlobalSpeedLimit(0); });
    speedMenu->addSeparator();
    speedMenu->addAction("50 KB/s", [this]() { applyGlobalSpeedLimit(50); });
    speedMenu->addAction("100 KB/s", [this]() { applyGlobalSpeedLimit(100); });
    speedMenu->addAction("250 KB/s", [this]() { applyGlobalSpeedLimit(250); });
    speedMenu->addAction("500 KB/s", [this]() { applyGlobalSpeedLimit(500); });
    speedMenu->addAction("1000 KB/s (1 MB/s)", [this]() { applyGlobalSpeedLimit(1000); });
    speedMenu->addAction("2000 KB/s (2 MB/s)", [this]() { applyGlobalSpeedLimit(2000); });
    speedMenu->addSeparator();
    speedMenu->addAction(tr("Custom limit..."), [this]() {
        bool ok = false;
        int val = QInputDialog::getInt(this, tr("Global Speed Limit"), tr("Speed limit in KB/s (0 = unlimited):"), 500, 0, 1000000, 50, &ok);
        if (ok) {
            applyGlobalSpeedLimit(static_cast<uint64_t>(val));
        }
    });

    trayMenu->addSeparator();
    trayMenu->addAction(tr("Exit"), this, &MainWindow::quitApplication);
    m_trayIcon->setContextMenu(trayMenu);
    m_trayIcon->setToolTip("DownloadForge - Idle");

    connect(m_trayIcon, &QSystemTrayIcon::messageClicked, this, &MainWindow::bringToFront);
    connect(m_trayIcon, &QSystemTrayIcon::activated, this, [this](QSystemTrayIcon::ActivationReason reason) {
        if (reason == QSystemTrayIcon::Trigger || reason == QSystemTrayIcon::DoubleClick) {
            bringToFront();
        }
    });

    m_trayIcon->show();
}

// In MERN / Web terms: Plays the completion audio chime (like `new Audio(...).play()`)
void MainWindow::playCompletionSound()
{
    const QString soundPath = AppPaths::assetFile("sounds/download-complete.wav");
    if (!soundPath.isEmpty()) {
        #if defined(Q_OS_LINUX)
        QProcess::startDetached("paplay", {soundPath});
        #elif defined(Q_OS_WIN)
        QProcess::startDetached("powershell", {"-c", QString("(New-Object Media.SoundPlayer '%1').PlaySync()").arg(soundPath)});
        #endif
    }
}

void MainWindow::createMenus()
{
    auto *menuBar = this->menuBar();

    auto *tasksMenu = menuBar->addMenu("&Tasks");
    tasksMenu->addAction("&Add new download...", QKeySequence::New, this, &MainWindow::onAddUrl);
    tasksMenu->addSeparator();
    tasksMenu->addAction("&Exit", QKeySequence::Quit, this, &MainWindow::quitApplication);

    auto *fileMenu = menuBar->addMenu("&File");
    fileMenu->addAction("&Pause download", this, &MainWindow::onPauseSelected);
    fileMenu->addAction("&Stop download", this, &MainWindow::onStopSelected);
    fileMenu->addAction("&Resume download", this, &MainWindow::onResumeSelected);
    fileMenu->addSeparator();
    fileMenu->addAction("&Delete selected", this, &MainWindow::onDeleteSelected);

    auto *downloadsMenu = menuBar->addMenu("&Downloads");
    downloadsMenu->addAction("&Options...", this, &MainWindow::onOptions);
    downloadsMenu->addAction("&Scheduler...", this, &MainWindow::onScheduler);
    downloadsMenu->addAction("Site &Logins / Manager...", this, &MainWindow::onSiteManager);
    downloadsMenu->addSeparator();
    downloadsMenu->addAction("Start &Queue", this, &MainWindow::onStartQueue);
    downloadsMenu->addAction("Stop Q&ueue", this, &MainWindow::onStopQueue);

    auto *helpMenu = menuBar->addMenu("&Help");
    helpMenu->addAction("&About DownloadForge...", [this]() {
        QMessageBox::about(
            this,
            "About DownloadForge",
            QString("<h2>DownloadForge %1</h2>"
                    "<p>Native High-Speed Internet Download Manager Clone.</p>"
                    "<p>Built with <b>Rust Tokio Engine</b> + <b>Native C++ Qt Interface</b>.</p>"
                    "<p>Features dynamic byte range re-splitting, WebExtension integration, and lossless media muxing.</p>")
            .arg(df_version())
        );
    });
}

void MainWindow::setupEngine()
{
    if (df_abi_version() != DF_ABI_VERSION) {
        QMessageBox::critical(this, "Engine Error",
            QString("libdownload_ffi ABI version %1 does not match this application (%2).\nReinstall DownloadForge.")
                .arg(df_abi_version()).arg(DF_ABI_VERSION));
        return;
    }

    const QString partsDir = AppPaths::partsDir();
    m_engineHandle = df_engine_create(partsDir.toUtf8().constData());
    if (m_engineHandle) {
        m_downloadsTable->setEngineHandle(m_engineHandle);
        m_categoryTree->setEngineHandle(m_engineHandle);
        df_set_progress_callback(m_engineHandle, MainWindow::ffiProgressCallback, this);
        m_statusEngineState->setText("Engine: Connected (Tokio Runtime)");

        // Migrate legacy QSettings (paths/downloads) once on start
        QSettings settings;
        if (settings.contains("paths/downloads")) {
            QString legacyDl = settings.value("paths/downloads").toString();
            if (!legacyDl.isEmpty()) {
                char currentDir[1024] = {0};
                df_setting_get(m_engineHandle, "downloads.default_directory", currentDir, sizeof(currentDir));
                if (strlen(currentDir) == 0) {
                    df_setting_set(m_engineHandle, "downloads.default_directory", legacyDl.toUtf8().constData());
                }
            }
            settings.remove("paths/downloads");
        }

        // Check for persistent storage failures
        char storageErr[512] = {0};
        if (df_engine_storage_error(m_engineHandle, storageErr, sizeof(storageErr)) > 0) {
            m_storageWarningBanner->setText(QString("History is not being saved: %1").arg(QString::fromUtf8(storageErr)));
            m_storageWarningBanner->setVisible(true);
        } else {
            m_storageWarningBanner->setVisible(false);
        }

        // Populate table from persistent storage (ABI v3)
        df_job_info_t* jobList = nullptr;
        uint32_t jobCount = 0;
        if (df_download_list(m_engineHandle, &jobList, &jobCount) == DF_OK) {
            for (uint32_t i = 0; i < jobCount; ++i) {
                m_downloadsTable->upsertDownload(tableEntryFromJobInfo(jobList[i]));
            }
            df_download_list_free(jobList, jobCount);
        }
        char globalLimitBuf[32] = {0};
        if (df_setting_get(m_engineHandle, "connection.global_speed_limit_kbps", globalLimitBuf, sizeof(globalLimitBuf)) == DF_OK) {
            uint64_t initialLimit = QString::fromUtf8(globalLimitBuf).toULongLong();
            if (initialLimit > 0) {
                applyGlobalSpeedLimit(initialLimit);
            }
        }
        updateStatusBarCounts();
    } else {
        m_statusEngineState->setText("Engine: Initialization Failed");
        QMessageBox::critical(this, "Engine Error", "Failed to initialize DownloadForge Tokio engine.\nPlease verify filesystem permissions.");
    }
}

void MainWindow::ffiProgressCallback(const df_progress_data_t* data, void* userData)
{
    if (!data || !userData) return;
    auto *self = static_cast<MainWindow*>(userData);

    std::vector<VisualizerSegment> segs;
    if (data->segments && data->segment_count > 0) {
        segs.reserve(data->segment_count);
        for (uint32_t i = 0; i < data->segment_count; ++i) {
            const auto& s = data->segments[i];
            segs.push_back({s.index, s.start, s.end, s.downloaded, s.done != 0});
        }
    }

    emit self->progressReceived(
        QString::fromUtf8(data->job_id ? data->job_id : ""),
        data->total_bytes,
        data->downloaded_bytes,
        data->speed_bytes_per_sec,
        data->percent,
        data->status,
        data->active_connections,
        segs,
        QString::fromUtf8(data->error_code ? data->error_code : ""),
        QString::fromUtf8(data->error_message ? data->error_message : ""),
        QString::fromUtf8(data->filename ? data->filename : "")
    );
}

void MainWindow::onProgressEvent(
    QString jobId,
    quint64 totalBytes,
    quint64 downloadedBytes,
    quint64 speedBytesPerSec,
    double percent,
    int status,
    quint32 activeConnections,
    std::vector<VisualizerSegment> segments,
    QString errorCode,
    QString errorMessage,
    QString filename)
{
    TableDownloadEntry entry;
    entry.jobId = jobId;
    if (!filename.isEmpty()) {
        entry.filename = filename;
    }
    entry.totalBytes = totalBytes;
    entry.downloadedBytes = downloadedBytes;
    entry.speedBytesPerSec = speedBytesPerSec;
    entry.percent = percent;
    entry.status = status;
    entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
    if (status == 6 /* DF_STATUS_ERROR */) {
        const char* catalogMsg = nullptr;
        if (!errorCode.isEmpty()) {
            QByteArray errBytes = errorCode.toUtf8();
            catalogMsg = df_error_catalog_message(errBytes.constData());
        }
        if (catalogMsg) {
            entry.errorMessage = QString::fromUtf8(catalogMsg);
        } else if (!errorMessage.isEmpty()) {
            entry.errorMessage = errorMessage;
        } else {
            entry.errorMessage = "Download failed";
        }
        if (!errorCode.isEmpty()) entry.errorMessage += QString(" [%1]").arg(errorCode);
        m_statusEngineState->setText("Engine: Download Error");
    } else if (status == 3 /* DF_STATUS_PAUSED */) {
        entry.errorMessage = "";
        m_statusEngineState->setText("Engine: Paused");
    } else if (status == 7 /* DF_STATUS_CANCELLED / Stopped */) {
        entry.errorMessage = "";
        m_statusEngineState->setText("Engine: Stopped");
    } else if (status == 2 /* DF_STATUS_DOWNLOADING */) {
        entry.errorMessage = "";
    } else if (status == 5 /* DF_STATUS_COMPLETE */) {
        entry.errorMessage = "";
        m_statusEngineState->setText("Engine: Complete");
    }

    // Update status dialog if active
    auto it = m_statusDialogs.find(jobId);
    if (it != m_statusDialogs.end() && it->second) {
        it->second->updateProgress(
            totalBytes,
            downloadedBytes,
            speedBytesPerSec,
            percent,
            status,
            activeConnections,
            segments
        );
    }

    const TableDownloadEntry* existing = m_downloadsTable->findEntry(jobId);
    if (existing && !existing->finalPath.isEmpty()) {
        entry.finalPath = existing->finalPath;
    }

    m_downloadsTable->upsertDownload(entry);

    if (speedBytesPerSec > 1024 * 1024) {
        m_statusTotalSpeed->setText(QString::asprintf("Speed: %.2f MB/s", (double)speedBytesPerSec / (1024.0 * 1024.0)));
    } else if (speedBytesPerSec > 1024) {
        m_statusTotalSpeed->setText(QString::asprintf("Speed: %.1f KB/s", (double)speedBytesPerSec / 1024.0));
    } else if (speedBytesPerSec > 0) {
        m_statusTotalSpeed->setText(QString::asprintf("Speed: %llu B/s", (unsigned long long)speedBytesPerSec));
    } else if (status == 2 /* downloading */) {
        // Active downloading: maintain smooth speed display
    } else {
        m_statusTotalSpeed->setText("Speed: 0 KB/s");
    }
    updateStatusBarCounts();


    // Dynamic System Tray Icon states & Audio Chime
    if (m_trayIcon) {
        if (status == 2 /* downloading */) {
            m_trayIcon->setIcon(QIcon(":/branding/tray-downloading.png"));
            m_trayIcon->setToolTip(QString("DownloadForge: Downloading (%1%)").arg(percent, 0, 'f', 1));
        } else if (status == 3 /* paused */ || status == 7 /* stopped */) {
            m_trayIcon->setIcon(QIcon(":/branding/tray-paused.png"));
            m_trayIcon->setToolTip(status == 7 ? "DownloadForge: Stopped" : "DownloadForge: Paused");
        } else if (status == 5 /* complete */) {
            m_trayIcon->setIcon(QIcon(":/branding/tray-idle.png"));
            m_trayIcon->setToolTip("DownloadForge: Idle");
            playCompletionSound();

            if (existing && existing->status != 5) {
                m_trayIcon->showMessage(
                    tr("Download Complete"),
                    tr("Finished downloading %1").arg(entry.filename.isEmpty() ? jobId : entry.filename),
                    QSystemTrayIcon::Information,
                    5000
                );

                char showBuf[16] = {0};
                df_setting_get(m_engineHandle, "downloads.show_complete_dialog", showBuf, sizeof(showBuf));
                if (strcmp(showBuf, "false") != 0) {
                    auto *compDlg = new DownloadCompleteDialog(m_engineHandle, entry.finalPath, entry.filename, entry.totalBytes, this);
                    compDlg->setAttribute(Qt::WA_DeleteOnClose);
                    compDlg->show();
                }
            }
        } else if (status == 6 /* error */ && (!existing || existing->status != 6)) {
            m_trayIcon->setIcon(QIcon(":/branding/tray-idle.png"));
            m_trayIcon->showMessage(
                tr("Download Failed"),
                tr("Download failed for %1: %2").arg(entry.filename.isEmpty() ? jobId : entry.filename, entry.errorMessage),
                QSystemTrayIcon::Critical,
                7000
            );
        }
    }
}

void MainWindow::onAddUrl()
{
    AddDownloadDialog dlg(m_engineHandle, this);
    if (dlg.exec() == QDialog::Accepted) {
        QString url = dlg.url();
        // Send a name only if the user chose one; otherwise the engine names the file from
        // the server's Content-Disposition, the final URL or the MIME type.
        QString filename = dlg.filenameEdited() ? dlg.filename() : QString();
        QString destDir = dlg.destinationDir();
        uint32_t conn = dlg.connections();

        if (url.isEmpty()) {
            QMessageBox::warning(this, "Invalid URL", "Please specify a valid download address.");
            return;
        }

        char jobIdBuf[64] = {0};
        int32_t rc = df_download_add(
            m_engineHandle,
            url.toUtf8().constData(),
            filename.isEmpty() ? nullptr : filename.toUtf8().constData(),
            destDir.toUtf8().constData(),
            conn,
            jobIdBuf,
            sizeof(jobIdBuf)
        );

        if (rc == DF_OK) {
            QString jobId = QString::fromUtf8(jobIdBuf);

            // Duplicate URL check: if already active and in table, focus it instead of duplicating
            const TableDownloadEntry* existing = m_downloadsTable->findEntry(jobId);
            if (existing) {
                m_downloadsTable->selectRowByJobId(jobId);
                statusBar()->showMessage(QString("URL is already actively downloading: focused '%1'").arg(existing->filename), 5000);
                statusDialogFor(jobId, existing->filename)->show();
                return;
            }

            TableDownloadEntry entry;
            entry.jobId = jobId;
            // Provisional label until the engine's resolved name is shown (Phase 4: live rename).
            const QString shown = filename.isEmpty() ? dlg.filename() : filename;
            entry.filename = shown.isEmpty() ? "Detecting..." : shown;
            entry.category = dlg.category();
            entry.status = 0; // DF_STATUS_QUEUED
            entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
            entry.description = url;
            m_downloadsTable->upsertDownload(entry);

            if (dlg.startImmediately()) {
                df_download_start(m_engineHandle, jobIdBuf);

                // Show Download Status Dialog with Connection Visualizer
                statusDialogFor(jobId, entry.filename)->show();
            }
        } else {
            QMessageBox::critical(this, "Engine Error", QString("Failed to add download (error code: %1)").arg(rc));
        }
    }
}

void MainWindow::onResumeSelected()
{
    QString jobId = m_downloadsTable->selectedJobId();
    if (!jobId.isEmpty()) {
        onResumeJob(jobId);
    }
}

void MainWindow::onPauseSelected()
{
    QString jobId = m_downloadsTable->selectedJobId();
    if (!jobId.isEmpty()) {
        onPauseJob(jobId);
    }
}

void MainWindow::onStopSelected()
{
    QString jobId = m_downloadsTable->selectedJobId();
    if (!jobId.isEmpty()) {
        onStopJob(jobId);
    }
}

void MainWindow::onStopAll()
{
    // Every engine job (browser-started ones included), not only those with an open dialog.
    if (m_engineHandle) {
        df_download_stop_all(m_engineHandle);
    }
    QStringList streamIds;
    for (const auto& pair : m_streamJobs) {
        streamIds << pair.first;
    }
    for (const QString& id : streamIds) {
        onStopJob(id);
    }
}

void MainWindow::onResumeAll()
{
    if (!m_downloadsTable) return;
    QStringList pausedIds = m_downloadsTable->jobIdsWithStatus(3); // Paused
    QStringList stoppedIds = m_downloadsTable->jobIdsWithStatus(7); // Stopped
    for (const QString& id : pausedIds) {
        onResumeJob(id);
    }
    for (const QString& id : stoppedIds) {
        onResumeJob(id);
    }
}

void MainWindow::removeJob(const QString& jobId)
{
    auto stream = m_streamJobs.find(jobId);
    if (stream != m_streamJobs.end() && stream->second.process) {
        stream->second.stoppedByUser = true;
        stream->second.process->kill();
    }
    if (m_engineHandle) {
        // Stops the job if needed and deletes its partial data; finished files are kept.
        df_download_remove(m_engineHandle, jobId.toUtf8().constData());
    }
    m_downloadsTable->removeDownload(jobId);
    auto it = m_statusDialogs.find(jobId);
    if (it != m_statusDialogs.end()) {
        it->second->deleteLater();
        m_statusDialogs.erase(it);
    }
    updateStatusBarCounts();
}

void MainWindow::onDeleteSelected()
{
    const QStringList jobIds = m_downloadsTable->selectedJobIds();
    if (jobIds.isEmpty()) return;

    if (jobIds.size() == 1) {
        const QString jobId = jobIds.first();
        const TableDownloadEntry* entry = m_downloadsTable->findEntry(jobId);
        const QString name = entry ? entry->filename : jobId;
        const bool finished = entry && entry->status == 5;
        QMessageBox box(QMessageBox::Question, "Delete download",
            finished ? QString("Remove \"%1\" from the list?\nThe downloaded file stays on disk.").arg(name)
                     : QString("Delete \"%1\"?\nIts partially downloaded data will be deleted.").arg(name),
            QMessageBox::Yes | QMessageBox::No, this);
        box.setDefaultButton(QMessageBox::No);
        if (box.exec() == QMessageBox::Yes) {
            removeJob(jobId);
        }
    } else {
        QMessageBox box(QMessageBox::Question, "Delete downloads",
            QString("Delete/remove the %1 selected download(s)?").arg(jobIds.size()),
            QMessageBox::Yes | QMessageBox::No, this);
        box.setDefaultButton(QMessageBox::No);
        if (box.exec() == QMessageBox::Yes) {
            for (const QString& id : jobIds) {
                removeJob(id);
            }
        }
    }
}

void MainWindow::onDeleteCompleted()
{
    const QStringList completed = m_downloadsTable->jobIdsWithStatus(5);
    for (const QString& id : completed) {
        removeJob(id); // removes list entries only; completed files are never deleted
    }
    statusBar()->showMessage(QString("Removed %1 completed download(s) from the list").arg(completed.size()), 3000);
}

void MainWindow::onOptions()
{
    // Full tabbed options dialog driven by the engine settings service (P4-1)
    OptionsDialog dlg(m_engineHandle, this);
    dlg.exec();
}

// In React terms: When the user clicks the "Scheduler" toolbar icon (onClick handler)
// Open the Scheduler Modal dialog
void MainWindow::onScheduler()
{
    // In React terms: `<SchedulerDialog isOpen={true} />`
    SchedulerDialog dlg(m_engineHandle, this);
    dlg.exec();
}

void MainWindow::onSiteManager()
{
    // In React terms: `<SiteManagerDialog isOpen={true} />`
    SiteManagerDialog dlg(m_engineHandle, this);
    dlg.exec();
}

// In React terms: "Start Queue" toolbar button
// Triggers the queue worker in the Rust backend
void MainWindow::onStartQueue()
{
    if (m_engineHandle) {
        df_queue_start(m_engineHandle, "Main download queue");
        m_statusEngineState->setText("Engine: Main Queue Active");
    }
}

// In React terms: "Stop Queue" toolbar button
// Pauses the queue worker
void MainWindow::onStopQueue()
{
    if (m_engineHandle) {
        df_queue_stop(m_engineHandle, "Main download queue");
        m_statusEngineState->setText("Engine: Main Queue Paused");
    }
}

void MainWindow::onCategorySelected(const QString& category)
{
    m_downloadsTable->filterByCategory(category);
}

DownloadStatusDialog* MainWindow::statusDialogFor(const QString& jobId, const QString& filename)
{
    auto it = m_statusDialogs.find(jobId);
    if (it != m_statusDialogs.end() && it->second) {
        return it->second;
    }
    auto *dlg = new DownloadStatusDialog(m_engineHandle, jobId, filename, this);
    connect(dlg, &DownloadStatusDialog::pauseRequested, this, &MainWindow::onPauseJob);
    connect(dlg, &DownloadStatusDialog::resumeRequested, this, &MainWindow::onResumeJob);
    connect(dlg, &DownloadStatusDialog::cancelRequested, this, &MainWindow::onCancelJob);
    m_statusDialogs[jobId] = dlg;
    return dlg;
}

void MainWindow::onDownloadDoubleClicked(const QString& jobId)
{
    // Every job gets a status dialog on demand, including browser-started ones.
    const TableDownloadEntry* entry = m_downloadsTable->findEntry(jobId);
    auto *dlg = statusDialogFor(jobId, entry ? entry->filename : QString());
    if (entry) {
        dlg->updateProgress(entry->totalBytes, entry->downloadedBytes, entry->speedBytesPerSec,
                            entry->percent, entry->status, 0, {});
    }
    dlg->show();
    dlg->raise();
    dlg->activateWindow();
}

void MainWindow::onPauseJob(const QString& jobId)
{
    auto it = m_streamJobs.find(jobId);
    if (it != m_streamJobs.end() && it->second.process) {
        // FFmpeg-based HLS capture cannot resume yet (native HLS: Master Plan P7-1); be honest.
        it->second.stoppedByUser = true;
        it->second.process->kill();
        statusBar()->showMessage("HLS streams cannot be paused yet; the stream was stopped.", 5000);
        return;
    }
    if (m_engineHandle) {
        df_download_pause(m_engineHandle, jobId.toUtf8().constData());
    }
}

void MainWindow::onStopJob(const QString& jobId)
{
    auto it = m_streamJobs.find(jobId);
    if (it != m_streamJobs.end() && it->second.process) {
        it->second.stoppedByUser = true;
        it->second.process->kill();
    }
    if (m_engineHandle) {
        df_download_stop(m_engineHandle, jobId.toUtf8().constData());
    }
}

void MainWindow::onResumeJob(const QString& jobId)
{
    if (m_engineHandle) {
        df_download_start(m_engineHandle, jobId.toUtf8().constData());
    }
}

void MainWindow::onCancelJob(const QString& jobId)
{
    onStopJob(jobId);
}

void MainWindow::setupIpcServer()
{
    // Per-user endpoint (Linux: $XDG_RUNTIME_DIR, Windows: named pipe) restricted to this user,
    // plus a per-launch token that every message must carry. See IpcProtocol.h.
    const QString endpoint = AppPaths::ipcSocket();
    m_ipcToken = IpcAuth::generateToken();
    m_localServer = new QLocalServer(this);
    m_localServer->setSocketOptions(QLocalServer::UserAccessOption);
    QLocalServer::removeServer(endpoint); // stale endpoint from a crashed session
    if (!m_localServer->listen(endpoint)) {
        const QString why = QString("Browser integration unavailable: cannot listen on %1: %2").arg(endpoint, m_localServer->errorString());
        qWarning("%s", qPrintable(why));
        statusBar()->showMessage(why, 10000);
        return;
    }
    connect(m_localServer, &QLocalServer::newConnection, this, &MainWindow::onNewIpcConnection);
    if (!IpcAuth::writeInfoFile(AppPaths::ipcInfoFile(), m_localServer->fullServerName(), m_ipcToken)) {
        const QString why = QString("Browser integration unavailable: cannot write %1").arg(AppPaths::ipcInfoFile());
        qWarning("%s", qPrintable(why));
        statusBar()->showMessage(why, 10000);
    }
}

void MainWindow::onNewIpcConnection()
{
    while (m_localServer && m_localServer->hasPendingConnections()) {
        QLocalSocket *clientSocket = m_localServer->nextPendingConnection();
        m_ipcBuffers[clientSocket] = IpcLineBuffer{};
        connect(clientSocket, &QLocalSocket::readyRead, this, &MainWindow::onIpcReadyRead);
        connect(clientSocket, &QLocalSocket::disconnected, this, [this, clientSocket]() {
            m_ipcBuffers.erase(clientSocket);
            clientSocket->deleteLater();
        });
    }
}

void MainWindow::onIpcReadyRead()
{
    auto *socket = qobject_cast<QLocalSocket*>(sender());
    if (!socket) return;

    QList<QByteArray> lines;
    if (!m_ipcBuffers[socket].feed(socket->readAll(), lines)) {
        socket->abort(); // oversized message
        return;
    }
    for (const QByteArray& line : lines) {
        handleIpcMessage(line);
    }
}

void MainWindow::handleIpcMessage(const QByteArray& line)
{
    {
        QJsonDocument doc = QJsonDocument::fromJson(line);
        if (!doc.isObject()) return;

        QJsonObject obj = doc.object();
        if (!IpcAuth::tokenMatches(obj, m_ipcToken)) {
            qWarning("[DownloadForge IPC] rejected message without a valid token");
            return;
        }
        QString action = obj["action"].toString();
        if (action == "download") {
            QString url = obj["url"].toString();
            QString filename = obj["filename"].toString();
            QString category = obj["category"].toString();
            QString audioUrl = obj["audio_url"].toString();
            QJsonObject sabr = obj["sabr"].toObject();
            QJsonObject headers = obj["headers"].toObject();
            QString jobId = obj["job_id"].toString();
            if (jobId.isEmpty()) {
                jobId = QUuid::createUuid().toString(QUuid::WithoutBraces);
            }

            bool useHls = url.contains(".m3u8", Qt::CaseInsensitive);

            if (useHls) {
                startStreamJob(jobId, url, filename, headers);
            } else {
                handleIncomingDownload(url, filename, category, audioUrl, headers, sabr, jobId);
            }
        } else if (action == "progress") {
            QString jobId = obj["job_id"].toString();
            TableDownloadEntry entry;
            entry.jobId = jobId;
            entry.filename = obj["filename"].toString();
            entry.totalBytes = obj["total_bytes"].toVariant().toULongLong();
            entry.downloadedBytes = obj["downloaded_bytes"].toVariant().toULongLong();
            entry.speedBytesPerSec = obj["speed"].toVariant().toULongLong();
            entry.percent = obj["percent"].toDouble();
            entry.status = obj["status"].toInt(2);
            entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
            if (obj.contains("error")) {
                entry.errorMessage = obj["error"].toString();
            }

            m_downloadsTable->upsertDownload(entry);

            if (m_statusTotalSpeed) {
                quint64 spd = entry.speedBytesPerSec;
                if (spd > 1024 * 1024) m_statusTotalSpeed->setText(QString("Speed: %1 MB/s").arg(spd / (1024.0 * 1024.0), 0, 'f', 2));
                else if (spd > 1024) m_statusTotalSpeed->setText(QString("Speed: %1 KB/s").arg(spd / 1024.0, 0, 'f', 1));
                else if (spd > 0) m_statusTotalSpeed->setText(QString("Speed: %1 B/s").arg(spd));
                else if (entry.status == 2) m_statusTotalSpeed->setText("Speed: 0.00 KB/s");
                else if (entry.status == 5 || entry.status == 3 || entry.status == 7) m_statusTotalSpeed->setText("Speed: 0 KB/s");
            }

            if (entry.status == 5 /* complete */) {
                playCompletionSound();
            } else if (entry.status == 6 /* error */) {
                QString err = entry.errorMessage.isEmpty() ? "Unknown download error" : entry.errorMessage;
                statusBar()->showMessage(QString("Download failed: %1 — %2").arg(entry.filename, err), 10000);
            } else if (entry.status == 3 /* paused */) {
                statusBar()->showMessage(QString("Download paused: %1").arg(entry.filename), 3000);
            } else if (entry.status == 7 /* stopped */) {
                statusBar()->showMessage(QString("Download stopped: %1").arg(entry.filename), 3000);
            }

        } else if (action == "show_window" || action == "focus" || action == "open") {
            bringToFront();
        }
    }
}

void MainWindow::bringToFront()
{
    setWindowState((windowState() & ~Qt::WindowMinimized) | Qt::WindowActive);
    showNormal();
    raise();
    activateWindow();
}

void MainWindow::handleIncomingDownload(
    const QString& url,
    const QString& filename,
    const QString& category,
    const QString& audioUrl,
    const QJsonObject& headers,
    const QJsonObject& sabr,
    const QString& explicitJobId)
{
    if (!m_engineHandle || (url.isEmpty() && sabr.isEmpty())) return;

    QString cleanName = filename.trimmed();
    if (cleanName.isEmpty()) {
        if (!sabr.isEmpty()) {
            cleanName = sabr["videoId"].toString();
            if (cleanName.isEmpty()) cleanName = "youtube_video";
        } else {
            QString pathPart = QUrl(url).path();
            cleanName = QFileInfo(pathPart).fileName();
            if (cleanName.isEmpty()) {
                cleanName = "video";
            }
        }
    }
    if (cleanName.endsWith(".m3u8", Qt::CaseInsensitive)) {
        cleanName = cleanName.left(cleanName.length() - 5) + ".mp4";
    }
    if (!cleanName.contains('.')) {
        cleanName += ".mp4";
    }

    const QString destDir = AppPaths::downloadsDir();

    // Always non-NULL: this is the browser path, which the engine restricts to public destinations.
    const QByteArray headersBytes = QJsonDocument(headers).toJson(QJsonDocument::Compact);
    const char* headersJsonPtr = headersBytes.constData();

    char jobIdBuf[64] = {0};
    int32_t rc = DF_ERR_ENGINE;

    if (!sabr.isEmpty()) {
        QByteArray sabrBytes = QJsonDocument(sabr).toJson(QJsonDocument::Compact);
        rc = df_download_add_sabr(
            m_engineHandle,
            sabrBytes.constData(),
            cleanName.toUtf8().constData(),
            destDir.toUtf8().constData(),
            headersJsonPtr,
            jobIdBuf,
            sizeof(jobIdBuf)
        );
    } else if (!audioUrl.isEmpty()) {
        rc = df_download_add_adaptive_with_headers(
            m_engineHandle,
            url.toUtf8().constData(),
            audioUrl.toUtf8().constData(),
            cleanName.toUtf8().constData(),
            destDir.toUtf8().constData(),
            8,
            headersJsonPtr,
            jobIdBuf,
            sizeof(jobIdBuf)
        );
    } else {
        rc = df_download_add_with_headers(
            m_engineHandle,
            url.toUtf8().constData(),
            cleanName.toUtf8().constData(),
            destDir.toUtf8().constData(),
            8,
            headersJsonPtr,
            jobIdBuf,
            sizeof(jobIdBuf)
        );
    }

    if (rc == DF_OK) {
        QString jobId = QString::fromUtf8(jobIdBuf);

        TableDownloadEntry entry;
        entry.jobId = jobId;
        entry.filename = cleanName;
        entry.category = category.isEmpty() ? categoryForFilename(cleanName) : category;
        entry.status = 1; // DF_STATUS_PROBING (Connecting...)
        entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
        entry.description = url;

        m_downloadsTable->upsertDownload(entry);

        df_download_start(m_engineHandle, jobIdBuf);

        bringToFront();
    } else {
        QString failedId = explicitJobId.isEmpty() ? QUuid::createUuid().toString(QUuid::WithoutBraces) : explicitJobId;
        TableDownloadEntry entry;
        entry.jobId = failedId;
        entry.filename = cleanName;
        entry.category = category.isEmpty() ? categoryForFilename(cleanName) : category;
        entry.status = 6; // DF_STATUS_ERROR
        entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
        entry.description = url;
        entry.errorMessage = QString("Server rejected download connection (engine error code %1)").arg(rc);

        m_downloadsTable->upsertDownload(entry);
        bringToFront();

        statusBar()->showMessage(QString("Cannot start download: %1 (code %2)").arg(entry.filename).arg(rc), 10000);
    }
}

void MainWindow::quitApplication()
{
    if (m_downloadsTable) {
        m_downloadsTable->saveLayoutState();
    }
    m_isQuitting = true;
    QApplication::quit();
}

void MainWindow::closeEvent(QCloseEvent *event)
{
    if (m_downloadsTable) {
        m_downloadsTable->saveLayoutState();
    }
    if (!m_isQuitting && m_trayIcon && m_trayIcon->isVisible()) {
        hide();
        m_trayIcon->showMessage(
            "DownloadForge",
            "DownloadForge is still running in background. Click tray icon to restore.",
            QSystemTrayIcon::Information,
            2000
        );
        event->ignore();
    } else {
        event->accept();
    }
}

void MainWindow::updateStatusBarCounts()
{
    if (!m_downloadsTable) return;
    int count = m_downloadsTable->activeDownloadCount();
    uint64_t totalSpeed = m_downloadsTable->totalSpeedBytesPerSec();

    if (m_statusActiveCount) {
        m_statusActiveCount->setText(QString("Active: %1").arg(count));
    }
    if (m_statusTotalSpeed) {
        m_statusTotalSpeed->setText(QString("Speed: %1").arg(DownloadsTableModel::formatSpeed(totalSpeed, 2)));
    }
}

void MainWindow::applyGlobalSpeedLimit(uint64_t kbps)
{
    if (m_engineHandle) {
        df_set_global_speed_limit(m_engineHandle, kbps);
        QString limitStr = QString::number(kbps);
        df_setting_set(m_engineHandle, "connection.global_speed_limit_kbps", limitStr.toUtf8().constData());
    }

    if (m_btnSpeedLimiterToggle) {
        bool enabled = (kbps > 0);
        m_btnSpeedLimiterToggle->setChecked(enabled);
        if (enabled) {
            m_btnSpeedLimiterToggle->setText(QString("Limiter: %1 KB/s").arg(kbps));
            statusBar()->showMessage(QString("Global speed limiter enabled: %1 KB/s").arg(kbps), 4000);
        } else {
            m_btnSpeedLimiterToggle->setText("Limiter: Off");
            statusBar()->showMessage("Global speed limiter disabled (unlimited)", 4000);
        }
    }
}

void MainWindow::startStreamJob(
    const QString& jobId,
    const QString& url,
    const QString& filename,
    const QJsonObject& headers)
{
    QString cleanName = filename.trimmed();
    if (cleanName.isEmpty()) {
        QString pathPart = QUrl(url).path();
        cleanName = QFileInfo(pathPart).fileName();
        if (cleanName.isEmpty()) {
            cleanName = "video.mp4";
        }
    }
    if (cleanName.endsWith(".m3u8", Qt::CaseInsensitive)) {
        cleanName = cleanName.left(cleanName.length() - 5) + ".mp4";
    }
    if (!cleanName.contains('.')) {
        cleanName += ".mp4";
    }

    const QString destDir = AppPaths::downloadsDir();

    // Never let `ffmpeg -y` overwrite an existing file: pick "name (n).ext" like the engine does.
    QString outputPath = destDir + "/" + cleanName;
    for (int n = 1; QFileInfo::exists(outputPath); ++n) {
        const QFileInfo fi(cleanName);
        outputPath = QString("%1/%2 (%3)%4").arg(destDir, fi.completeBaseName()).arg(n)
                         .arg(fi.suffix().isEmpty() ? QString() : "." + fi.suffix());
    }

    // Insert entry into table
    TableDownloadEntry entry;
    entry.jobId = jobId;
    entry.filename = cleanName;
    entry.category = "Video";
    entry.status = 2; // Downloading / Connecting
    entry.percent = 0.0;
    entry.totalBytes = 0;
    entry.downloadedBytes = 0;
    entry.speedBytesPerSec = 0;
    entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
    entry.description = url;
    m_downloadsTable->upsertDownload(entry);

    bringToFront();

    auto *proc = new QProcess(this);
    StreamJob job;
    job.jobId = jobId;
    job.filename = cleanName;
    job.outputPath = outputPath;
    job.process = proc;
    m_streamJobs[jobId] = job;

    if (m_statusEngineState) {
        m_statusEngineState->setText("Engine: Active HLS Stream");
    }
    updateStatusBarCounts();

    QStringList args = {"-y"};
    if (!headers.isEmpty()) {
        QString headerArg;
        for (auto it = headers.begin(); it != headers.end(); ++it) {
            headerArg += QString("%1: %2\r\n").arg(it.key(), it.value().toString());
        }
        if (!headerArg.isEmpty()) {
            args << "-headers" << headerArg;
        }
    }
    args << "-nostdin" << "-i" << url << "-c" << "copy" << "-bsf:a" << "aac_adtstoasc"
         << "-progress" << "pipe:1" << "-nostats" << outputPath;

    // Real progress: total duration from stderr ("Duration: HH:MM:SS.xx"), position and size
    // from `-progress pipe:1` key=value lines on stdout.
    connect(proc, &QProcess::readyReadStandardError, this, [this, jobId, proc]() {
        const QString text = QString::fromUtf8(proc->readAllStandardError());
        static const QRegularExpression durationRe("Duration:\\s*(\\d+):(\\d+):(\\d+(?:\\.\\d+)?)");
        const auto m = durationRe.match(text);
        auto it = m_streamJobs.find(jobId);
        if (m.hasMatch() && it != m_streamJobs.end() && it->second.durationUs == 0) {
            const double secs = m.captured(1).toDouble() * 3600 + m.captured(2).toDouble() * 60 + m.captured(3).toDouble();
            it->second.durationUs = static_cast<qint64>(secs * 1e6);
        }
    });
    connect(proc, &QProcess::readyReadStandardOutput, this, [this, jobId, cleanName, proc]() {
        auto it = m_streamJobs.find(jobId);
        if (it == m_streamJobs.end()) return;
        StreamJob& job = it->second;
        while (proc->canReadLine()) {
            const QString line = QString::fromUtf8(proc->readLine()).trimmed();
            if (line.startsWith("out_time_us=")) job.positionUs = line.mid(12).toLongLong();
            else if (line.startsWith("total_size=")) job.downloadedBytes = line.mid(11).toULongLong();
            else if (line.startsWith("progress=")) {
                TableDownloadEntry e;
                e.jobId = jobId;
                e.filename = cleanName;
                e.downloadedBytes = job.downloadedBytes;
                e.status = 2; // Downloading
                e.percent = job.durationUs > 0 ? qBound(0.0, 100.0 * job.positionUs / job.durationUs, 99.9) : 0.0;
                e.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
                m_downloadsTable->upsertDownload(e);
            }
        }
    });

    connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
            this, [this, jobId, cleanName, outputPath, proc](int exitCode, QProcess::ExitStatus) {
        QFileInfo fi(outputPath);
        TableDownloadEntry e;
        e.jobId = jobId;
        e.filename = cleanName;
        e.category = "Video";
        e.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");

        bool userStopped = false;
        auto itStream = m_streamJobs.find(jobId);
        if (itStream != m_streamJobs.end()) {
            userStopped = itStream->second.stoppedByUser;
        }

        if (userStopped) {
            e.status = 7; // Stopped: FFmpeg HLS capture cannot be resumed
            e.speedBytesPerSec = 0;
            e.errorMessage = "";
            m_downloadsTable->upsertDownload(e);
            statusBar()->showMessage(QString("Stream stopped: %1").arg(cleanName), 3000);
        } else if (exitCode == 0 && fi.exists() && fi.size() > 0) {
            e.status = 5; // Complete
            e.percent = 100.0;
            e.totalBytes = fi.size();
            e.downloadedBytes = fi.size();
            e.speedBytesPerSec = 0;
            m_downloadsTable->upsertDownload(e);
            playCompletionSound();
            if (m_trayIcon) {
                m_trayIcon->showMessage("Download Complete", cleanName, QSystemTrayIcon::Information, 4000);
            }
        } else {
            e.status = 6; // Error
            e.errorMessage = QString("HLS stream extraction failed (FFmpeg exit code %1)").arg(exitCode);
            m_downloadsTable->upsertDownload(e);
            statusBar()->showMessage(QString("HLS stream failed: %1 (code %2)").arg(cleanName).arg(exitCode), 10000);
        }

        auto it = m_streamJobs.find(jobId);
        if (it != m_streamJobs.end()) {
            m_streamJobs.erase(it);
        }
        proc->deleteLater();

        if (m_statusTotalSpeed) {
            m_statusTotalSpeed->setText("Speed: 0 KB/s");
        }
        if (m_statusEngineState) {
            m_statusEngineState->setText("Engine: Idle");
        }
        updateStatusBarCounts();
    });

    proc->start("ffmpeg", args);
}

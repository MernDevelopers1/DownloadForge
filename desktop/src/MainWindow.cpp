#include "MainWindow.h"
#include "AddDownloadDialog.h"
#include "SchedulerDialog.h"
#include "SiteManagerDialog.h"
#include <QMenuBar>
#include <QMenu>
#include <QMessageBox>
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

MainWindow::MainWindow(QWidget *parent)
    : QMainWindow(parent)
{
    setWindowTitle(QString("DownloadForge %1 - Internet Download Manager").arg(df_version()));
    setWindowIcon(QIcon("assets/branding/app-logo.png"));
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
        QFile::remove("/tmp/downloadforge.sock");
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

    m_downloadsTable = new DownloadsTableView(m_splitter);
    connect(m_downloadsTable, &DownloadsTableView::downloadDoubleClicked, this, &MainWindow::onDownloadDoubleClicked);

    m_splitter->addWidget(m_categoryTree);
    m_splitter->addWidget(m_downloadsTable);
    m_splitter->setStretchFactor(0, 0);
    m_splitter->setStretchFactor(1, 1);
    m_splitter->setSizes({210, 814});

    setCentralWidget(m_splitter);

    // Status Bar
    m_statusActiveCount = new QLabel("Active: 0", this);
    m_statusTotalSpeed = new QLabel("Speed: 0 KB/s", this);
    m_statusEngineState = new QLabel("Engine: Ready (Rust C-ABI)", this);

    statusBar()->addPermanentWidget(m_statusActiveCount, 1);
    statusBar()->addPermanentWidget(m_statusTotalSpeed, 1);
    statusBar()->addPermanentWidget(m_statusEngineState, 2);

    setupSystemTray();
}

// In MERN terms: Initializing the System Tray Taskbar Icon (like electron.Tray)
void MainWindow::setupSystemTray()
{
    m_trayIcon = new QSystemTrayIcon(QIcon("assets/branding/tray-idle.png"), this);
    auto *trayMenu = new QMenu(this);
    trayMenu->addAction("Show DownloadForge", this, &MainWindow::bringToFront);
    trayMenu->addSeparator();
    trayMenu->addAction("Exit", this, &MainWindow::quitApplication);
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
    QString soundPath = "assets/sounds/download-complete.wav";
    if (QFile::exists(soundPath)) {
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
    tasksMenu->addAction("&Add new download...", this, &MainWindow::onAddUrl, QKeySequence::New);
    tasksMenu->addSeparator();
    tasksMenu->addAction("&Exit", this, &MainWindow::quitApplication, QKeySequence::Quit);

    auto *fileMenu = menuBar->addMenu("&File");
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
    QStringList candidates = {
        "/tmp/downloadforge/parts",
        "/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/parts",
        QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + "/downloadforge/parts",
        QDir::tempPath() + "/downloadforge/parts"
    };

    QString partsDir;
    for (const QString& cand : candidates) {
        if (cand.isEmpty()) continue;
        QDir().mkpath(cand);
        QString testFile = cand + "/.df_write_test";
        QFile f(testFile);
        if (f.open(QIODevice::WriteOnly)) {
            f.write("1");
            f.close();
            f.remove();
            partsDir = cand;
            break;
        }
    }
    if (partsDir.isEmpty()) partsDir = "/tmp/downloadforge/parts";
    QDir().mkpath(partsDir);

    m_engineHandle = df_engine_create(partsDir.toUtf8().constData());
    if (m_engineHandle) {
        df_set_progress_callback(m_engineHandle, MainWindow::ffiProgressCallback, this);
        m_statusEngineState->setText("Engine: Connected (Tokio Runtime)");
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
        segs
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
    std::vector<VisualizerSegment> segments)
{
    TableDownloadEntry entry;
    entry.jobId = jobId;
    entry.totalBytes = totalBytes;
    entry.downloadedBytes = downloadedBytes;
    entry.speedBytesPerSec = speedBytesPerSec;
    entry.percent = percent;
    entry.status = status;
    entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
    if (status == 6 /* DF_STATUS_ERROR */) {
        entry.errorMessage = "Connection closed or remote server rejected byte range request";
        m_statusEngineState->setText("Engine: Download Error");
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
            m_trayIcon->setIcon(QIcon("assets/branding/tray-downloading.png"));
            m_trayIcon->setToolTip(QString("DownloadForge: Downloading (%.1f%%)").arg(percent));
        } else if (status == 3 /* paused */) {
            m_trayIcon->setIcon(QIcon("assets/branding/tray-paused.png"));
            m_trayIcon->setToolTip("DownloadForge: Paused");
        } else if (status == 5 /* complete */) {
            m_trayIcon->setIcon(QIcon("assets/branding/tray-idle.png"));
            m_trayIcon->setToolTip("DownloadForge: Idle");
            playCompletionSound();
        }
    }
}

void MainWindow::onAddUrl()
{
    AddDownloadDialog dlg(this);
    if (dlg.exec() == QDialog::Accepted) {
        QString url = dlg.url();
        QString filename = dlg.filename();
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

            TableDownloadEntry entry;
            entry.jobId = jobId;
            entry.filename = filename.isEmpty() ? "Detecting..." : filename;
            entry.category = dlg.category();
            entry.status = 0; // DF_STATUS_QUEUED
            entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
            entry.description = url;
            m_downloadsTable->upsertDownload(entry);

            if (dlg.startImmediately()) {
                df_download_start(m_engineHandle, jobIdBuf);

                // Show Download Status Dialog with Connection Visualizer
                auto *statusDlg = new DownloadStatusDialog(jobId, entry.filename, this);
                connect(statusDlg, &DownloadStatusDialog::pauseRequested, this, &MainWindow::onPauseJob);
                connect(statusDlg, &DownloadStatusDialog::resumeRequested, this, &MainWindow::onResumeJob);
                connect(statusDlg, &DownloadStatusDialog::cancelRequested, this, &MainWindow::onCancelJob);
                m_statusDialogs[jobId] = statusDlg;
                statusDlg->show();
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

void MainWindow::onStopSelected()
{
    QString jobId = m_downloadsTable->selectedJobId();
    if (!jobId.isEmpty()) {
        onPauseJob(jobId);
    }
}

void MainWindow::onStopAll()
{
    // Iterate through active dialogs and stop
    for (const auto& pair : m_statusDialogs) {
        onPauseJob(pair.first);
    }
}

void MainWindow::onDeleteSelected()
{
    QString jobId = m_downloadsTable->selectedJobId();
    if (!jobId.isEmpty()) {
        onPauseJob(jobId);
        m_downloadsTable->removeDownload(jobId);
        auto it = m_statusDialogs.find(jobId);
        if (it != m_statusDialogs.end()) {
            it->second->deleteLater();
            m_statusDialogs.erase(it);
        }
    }
}

void MainWindow::onDeleteCompleted()
{
    m_downloadsTable->filterByCategory("all");
}

void MainWindow::onOptions()
{
    QMessageBox::information(this, "Options", "Default connections: 8\nChunk directory: ~/.cache/downloadforge/parts");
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

void MainWindow::onDownloadDoubleClicked(const QString& jobId)
{
    auto it = m_statusDialogs.find(jobId);
    if (it != m_statusDialogs.end() && it->second) {
        it->second->show();
        it->second->raise();
        it->second->activateWindow();
    }
}

void MainWindow::onPauseJob(const QString& jobId)
{
    auto it = m_streamJobs.find(jobId);
    if (it != m_streamJobs.end() && it->second.process) {
        it->second.process->kill();
    }
    if (m_engineHandle) {
        df_download_pause(m_engineHandle, jobId.toUtf8().constData());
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
    onPauseJob(jobId);
}

void MainWindow::setupIpcServer()
{
    m_localServer = new QLocalServer(this);
    const QString socketPath = "/tmp/downloadforge.sock";
    QFile::remove(socketPath); // Remove any stale socket file from previous sessions
    if (m_localServer->listen(socketPath)) {
        connect(m_localServer, &QLocalServer::newConnection, this, &MainWindow::onNewIpcConnection);
    }
}

void MainWindow::onNewIpcConnection()
{
    while (m_localServer && m_localServer->hasPendingConnections()) {
        QLocalSocket *clientSocket = m_localServer->nextPendingConnection();
        connect(clientSocket, &QLocalSocket::readyRead, this, &MainWindow::onIpcReadyRead);
        connect(clientSocket, &QLocalSocket::disconnected, clientSocket, &QLocalSocket::deleteLater);
    }
}

void MainWindow::onIpcReadyRead()
{
    auto *socket = qobject_cast<QLocalSocket*>(sender());
    if (!socket) return;

    QByteArray rawData = socket->readAll();
    QByteArrayList lines = rawData.split('\n');
    for (const QByteArray& line : lines) {
        if (line.trimmed().isEmpty()) continue;
        QJsonDocument doc = QJsonDocument::fromJson(line);
        if (!doc.isObject()) continue;

        QJsonObject obj = doc.object();
        QString action = obj["action"].toString();
        if (action == "download") {
            QString url = obj["url"].toString();
            QString filename = obj["filename"].toString();
            QString category = obj["category"].toString("Video");
            QString audioUrl = obj["audio_url"].toString();
            QJsonObject sabr = obj["sabr"].toObject();
            QJsonObject headers = obj["headers"].toObject();
            QString jobId = obj["job_id"].toString();
            if (jobId.isEmpty()) {
                jobId = QUuid::createUuid().toString(QUuid::WithoutBraces);
            }

            bool useBridgeRunner = !sabr.isEmpty() || url.contains(".m3u8");

            if (useBridgeRunner) {
                startStreamJob(jobId, url, filename, sabr, headers, audioUrl);
            } else {
                handleIncomingDownload(url, filename, category, audioUrl, headers, jobId);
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
            entry.category = "Video";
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
                else if (entry.status == 5) m_statusTotalSpeed->setText("Speed: 0 KB/s");
            }

            if (entry.status == 5 /* complete */) {
                playCompletionSound();
            } else if (entry.status == 6 /* error */) {
                QString err = entry.errorMessage.isEmpty() ? "Unknown download error" : entry.errorMessage;
                statusBar()->showMessage(QString("Download failed: %1 — %2").arg(entry.filename, err), 10000);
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
    const QString& explicitJobId)
{
    if (!m_engineHandle || url.isEmpty()) return;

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

    QStringList candidates = {
        "/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/Downloads",
        "/tmp/downloadforge/downloads",
        QStandardPaths::writableLocation(QStandardPaths::DownloadLocation),
        QDir::tempPath()
    };
    QString destDir;
    for (const QString& cand : candidates) {
        if (cand.isEmpty()) continue;
        QDir().mkpath(cand);
        QString testFile = cand + "/.df_write_test";
        QFile f(testFile);
        if (f.open(QIODevice::WriteOnly)) {
            f.write("1");
            f.close();
            f.remove();
            destDir = cand;
            break;
        }
    }
    if (destDir.isEmpty()) destDir = "/tmp/downloadforge/downloads";
    QDir().mkpath(destDir);

    QByteArray headersBytes = headers.isEmpty() ? QByteArray() : QJsonDocument(headers).toJson(QJsonDocument::Compact);
    const char* headersJsonPtr = headersBytes.isEmpty() ? nullptr : headersBytes.constData();

    char jobIdBuf[64] = {0};
    int32_t rc = DF_ERR_ENGINE;

    if (!audioUrl.isEmpty()) {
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
        entry.category = category.isEmpty() ? "Video" : category;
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
        entry.category = category.isEmpty() ? "Video" : category;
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
    m_isQuitting = true;
    QApplication::quit();
}

void MainWindow::closeEvent(QCloseEvent *event)
{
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
    if (m_statusActiveCount && m_downloadsTable) {
        int count = m_downloadsTable->activeDownloadCount();
        m_statusActiveCount->setText(QString("Active: %1").arg(count));
    }
}

void MainWindow::startStreamJob(
    const QString& jobId,
    const QString& url,
    const QString& filename,
    const QJsonObject& sabr,
    const QJsonObject& headers,
    const QString& audioUrl)
{
    QString cleanName = filename.trimmed();
    if (cleanName.isEmpty()) {
        cleanName = "video.mp4";
    }
    if (cleanName.endsWith(".m3u8", Qt::CaseInsensitive)) {
        cleanName = cleanName.left(cleanName.length() - 5) + ".mp4";
    }
    if (!cleanName.contains('.')) {
        cleanName += ".mp4";
    }

    // Determine reliable writable destination directory
    QStringList candidates = {
        "/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/Downloads",
        "/tmp/downloadforge/downloads",
        QStandardPaths::writableLocation(QStandardPaths::DownloadLocation),
        QDir::tempPath()
    };
    QString destDir;
    for (const QString& cand : candidates) {
        if (cand.isEmpty()) continue;
        QDir().mkpath(cand);
        QString testFile = cand + "/.df_write_test";
        QFile f(testFile);
        if (f.open(QIODevice::WriteOnly)) {
            f.write("1");
            f.close();
            f.remove();
            destDir = cand;
            break;
        }
    }
    if (destDir.isEmpty()) destDir = "/tmp/downloadforge/downloads";
    QDir().mkpath(destDir);

    QString partsDir = "/tmp/downloadforge/parts";
    QDir().mkpath(partsDir);

    QString configPath = partsDir + "/" + jobId + ".sabr.json";
    QString videoPath = partsDir + "/" + jobId + ".video.mp4";
    QString audioPath = partsDir + "/" + jobId + ".audio.mp4";
    QString outputPath = destDir + "/" + cleanName;

    // Build the runner config object
    QJsonObject cfg;
    if (!sabr.isEmpty()) {
        cfg["session"] = sabr;
    }
    cfg["url"] = url;
    cfg["videoUrl"] = url;
    if (!audioUrl.isEmpty()) {
        cfg["audioUrl"] = audioUrl;
    }
    if (!headers.isEmpty()) {
        cfg["headers"] = headers;
    }
    cfg["videoPath"] = videoPath;
    cfg["audioPath"] = audioPath;
    cfg["outputPath"] = outputPath;

    QFile cfgFile(configPath);
    if (!cfgFile.open(QIODevice::WriteOnly)) {
        TableDownloadEntry entry;
        entry.jobId = jobId;
        entry.filename = cleanName;
        entry.category = "Video";
        entry.status = 6;
        entry.errorMessage = "Failed to write download config file: " + cfgFile.errorString();
        entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
        m_downloadsTable->upsertDownload(entry);
        return;
    }
    cfgFile.write(QJsonDocument(cfg).toJson());
    cfgFile.close();

    // Insert entry into table
    TableDownloadEntry entry;
    entry.jobId = jobId;
    entry.filename = cleanName;
    entry.category = "Video";
    entry.status = 2; // Downloading
    entry.percent = 0.0;
    entry.totalBytes = 0;
    entry.downloadedBytes = 0;
    entry.speedBytesPerSec = 0;
    entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
    entry.description = url;
    m_downloadsTable->upsertDownload(entry);

    bringToFront();

    // Locate sabr-runner.mjs
    QStringList runnerCandidates = {
        "/run/media/mern-developer/7027e68a-3cba-440a-959e-c945759fc2a7/Projects/IDM CLONE IN NATIVE/downloadforge/bridge/sabr-runner.mjs",
        QCoreApplication::applicationDirPath() + "/../bridge/sabr-runner.mjs",
        "/usr/share/downloadforge/bridge/sabr-runner.mjs",
        "/tmp/downloadforge/sabr-runner.mjs"
    };
    QString runnerScript;
    for (const QString& rc : runnerCandidates) {
        if (QFile::exists(rc)) {
            runnerScript = rc;
            break;
        }
    }

    if (runnerScript.isEmpty()) {
        entry.status = 6;
        entry.errorMessage = "Missing stream runner script (sabr-runner.mjs not found)";
        m_downloadsTable->upsertDownload(entry);
        return;
    }

    auto *proc = new QProcess(this);
    proc->setWorkingDirectory(QFileInfo(runnerScript).absolutePath());

    StreamJob job;
    job.jobId = jobId;
    job.filename = cleanName;
    job.outputPath = outputPath;
    job.configPath = configPath;
    job.videoPath = videoPath;
    job.audioPath = audioPath;
    job.process = proc;
    m_streamJobs[jobId] = job;

    if (m_statusEngineState) {
        m_statusEngineState->setText("Engine: Active Transfer");
    }
    updateStatusBarCounts();

    connect(proc, &QProcess::readyReadStandardOutput, this, [this, jobId, cleanName, outputPath, proc]() {
        while (proc->canReadLine()) {
            QByteArray line = proc->readLine().trimmed();
            if (line.isEmpty()) continue;
            QJsonDocument doc = QJsonDocument::fromJson(line);
            if (!doc.isObject()) continue;
            QJsonObject obj = doc.object();
            QString type = obj["type"].toString();

            TableDownloadEntry e;
            e.jobId = jobId;
            e.filename = cleanName;
            e.category = "Video";
            e.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");

            if (type == "progress") {
                quint64 dl = obj["downloaded"].toVariant().toULongLong();
                quint64 tot = obj["total"].toVariant().toULongLong();
                quint64 spd = obj["speed"].toVariant().toULongLong();
                double pct = obj["percent"].toDouble();

                e.downloadedBytes = dl;
                e.totalBytes = tot;
                e.speedBytesPerSec = spd;
                e.percent = pct;
                e.status = 2; // Downloading

                m_downloadsTable->upsertDownload(e);
                updateStatusBarCounts();

                if (m_statusTotalSpeed) {
                    QString spdStr;
                    if (spd > 1024 * 1024) spdStr = QString("%1 MB/s").arg(spd / (1024.0 * 1024.0), 0, 'f', 2);
                    else if (spd > 1024) spdStr = QString("%1 KB/s").arg(spd / 1024.0, 0, 'f', 1);
                    else if (spd > 0) spdStr = QString("%1 B/s").arg(spd);
                    else spdStr = "0.00 KB/s";
                    m_statusTotalSpeed->setText(QString("Speed: %1").arg(spdStr));
                }
            } else if (type == "assembling") {
                e.status = 4; // Assembling
                e.percent = 99.0;
                m_downloadsTable->upsertDownload(e);
                updateStatusBarCounts();
                if (m_statusTotalSpeed) {
                    m_statusTotalSpeed->setText("Status: Assembling & Muxing File...");
                }
            } else if (type == "complete") {
                quint64 tot = obj["total"].toVariant().toULongLong();
                if (tot == 0) {
                    QFileInfo fi(outputPath);
                    if (fi.exists()) tot = fi.size();
                }
                e.downloadedBytes = tot;
                e.totalBytes = tot;
                e.speedBytesPerSec = 0;
                e.percent = 100.0;
                e.status = 5; // Complete

                m_downloadsTable->upsertDownload(e);
                playCompletionSound();
                if (m_trayIcon) {
                    m_trayIcon->showMessage("Download Complete", cleanName, QSystemTrayIcon::Information, 4000);
                }
                if (m_statusTotalSpeed) {
                    m_statusTotalSpeed->setText("Speed: 0 KB/s");
                }
                if (m_statusEngineState) {
                    m_statusEngineState->setText("Engine: Idle");
                }
                updateStatusBarCounts();
            } else if (type == "error") {
                e.status = 6; // Error
                e.errorMessage = obj["error"].toString();
                m_downloadsTable->upsertDownload(e);
                statusBar()->showMessage(QString("Download error: %1 — %2").arg(e.filename, e.errorMessage), 10000);
                if (m_statusTotalSpeed) {
                    m_statusTotalSpeed->setText("Speed: 0 KB/s");
                }
                if (m_statusEngineState) {
                    m_statusEngineState->setText("Engine: Idle");
                }
                updateStatusBarCounts();
            }
        }
    });

    connect(proc, &QProcess::readyReadStandardError, this, [proc]() {
        QByteArray err = proc->readAllStandardError();
        if (!err.trimmed().isEmpty()) {
            qWarning("[StreamRunner Stderr] %s", err.constData());
        }
    });

    connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
            this, [this, jobId, cleanName, configPath, outputPath, proc](int exitCode, QProcess::ExitStatus) {
        QByteArray remaining = proc->readAllStandardOutput();
        if (!remaining.isEmpty()) {
            QByteArrayList lines = remaining.split('\n');
            for (const QByteArray& line : lines) {
                if (line.trimmed().isEmpty()) continue;
                QJsonDocument doc = QJsonDocument::fromJson(line.trimmed());
                if (doc.isObject() && doc.object()["type"] == "complete") {
                    TableDownloadEntry e;
                    e.jobId = jobId;
                    e.filename = cleanName;
                    e.category = "Video";
                    e.status = 5;
                    e.percent = 100.0;
                    QFileInfo fi(outputPath);
                    if (fi.exists()) {
                        e.totalBytes = fi.size();
                        e.downloadedBytes = fi.size();
                    }
                    m_downloadsTable->upsertDownload(e);
                    playCompletionSound();
                }
            }
        }
        QString videoPath, audioPath;
        auto it = m_streamJobs.find(jobId);
        if (it != m_streamJobs.end()) {
            videoPath = it->second.videoPath;
            audioPath = it->second.audioPath;
            m_streamJobs.erase(it);
        }
        proc->deleteLater();
        QFile::remove(configPath);

        QFileInfo fi(outputPath);
        if (exitCode != 0 && (!fi.exists() || fi.size() == 0)) {
            TableDownloadEntry e;
            e.jobId = jobId;
            e.filename = cleanName;
            e.category = "Video";
            e.status = 6;
            e.errorMessage = QString("Download process terminated unexpectedly (exit code %1)").arg(exitCode);
            uint64_t partialBytes = 0;
            if (!videoPath.isEmpty() && QFile::exists(videoPath)) partialBytes += QFileInfo(videoPath).size();
            if (!audioPath.isEmpty() && QFile::exists(audioPath)) partialBytes += QFileInfo(audioPath).size();
            e.downloadedBytes = partialBytes;
            m_downloadsTable->upsertDownload(e);
        }

        if (m_statusTotalSpeed) {
            m_statusTotalSpeed->setText("Speed: 0 KB/s");
        }
        if (m_statusEngineState) {
            m_statusEngineState->setText("Engine: Idle");
        }
        updateStatusBarCounts();
    });

    proc->start("node", QStringList() << runnerScript << configPath);
}

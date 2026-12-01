#include "MainWindow.h"
#include "AppTheme.h"
#include "JobOrigin.h"
#include "DashSelect.h"
#include "UpdateChecker.h"
#include "BatchDownloadDialog.h"
#include "PlaylistDialog.h"
#include <QProgressDialog>
#include "SiteGrabberWizard.h"
#include "DropTargetWindow.h"
#include "ClipboardMonitor.h"
#include <QFileDialog>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include "AddDownloadDialog.h"
#include "SchedulerDialog.h"
#include "SiteManagerDialog.h"
#include "LinkPickerDialog.h"
#include "OptionsDialog.h"
#include "DownloadCompleteDialog.h"
#include "NoticeDialog.h"
#include "AboutDialog.h"
#include "BrowserIntegration.h"
#include "ExtensionSetupDialog.h"
#include <QResizeEvent>
#include <QStackedWidget>
#include "DiskCard.h"
#include "PowerActionCountdownDialog.h"
#include "SoundManager.h"
#include "EngineSettings.h"
#include "DownloadSubmit.h"
#include "Autostart.h"
#include <QDesktopServices>
#include <QCoreApplication>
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
#include <QCheckBox>
#include <QActionGroup>
#include <QWidgetAction>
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

    m_clipboardMonitor = new ClipboardMonitor(this);
    connect(m_clipboardMonitor, &ClipboardMonitor::urlDetected, this, &MainWindow::onClipboardUrlDetected);
    applyClipboardSettings();

}

MainWindow::~MainWindow()
{
    if (m_localServer) {
        m_localServer->close();
        QFile::remove(AppPaths::ipcInfoFile());
    }
    // ~QWidget deletes the client sockets after m_ipcBuffers is gone; their `disconnected`
    // handler erases from that map, so cut it loose now (a connected bridge crashed the app on quit).
    for (const auto& entry : m_ipcBuffers) {
        QObject::disconnect(entry.first, nullptr, this, nullptr);
    }
    m_ipcBuffers.clear();
    if (m_engineHandle) {
        df_engine_destroy(m_engineHandle);
        m_engineHandle = nullptr;
    }
}

void MainWindow::setupUi()
{
    createMenus();

    // Toolbar
    m_toolbar = new ToolbarView(this); // placed in the right pane below (board "Desktop")

    connect(m_toolbar, &ToolbarView::addUrlRequested, this, &MainWindow::onAddUrl);
    for (QAction* a : m_toolbar->actions())
        if (a->text() == tr("Add URL")) a->setVisible(false); // the Add URL pill does this (board "Desktop")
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

    // Board "Desktop": sidebar (tree + disk card) | right pane (Add URL pill + toolbar, the list
    // or the empty state); search in the menu bar's corner; the footer is the status bar.
    auto *central = new QWidget(this);
    auto *row = new QHBoxLayout(central);
    row->setContentsMargins(0, 0, 0, 0);
    row->setSpacing(0);

    m_sidebar = new QFrame(central);
    m_sidebar->setObjectName(QStringLiteral("sidebar"));
    m_sidebar->setProperty("dfSide", true);
    m_sidebar->setFixedWidth(244);
    auto *sideCol = new QVBoxLayout(m_sidebar);
    sideCol->setContentsMargins(14, 14, 14, 14);
    sideCol->setSpacing(12);
    m_categoryTree = new CategoryTreeView(m_sidebar);
    connect(m_categoryTree, &CategoryTreeView::categorySelected, this, &MainWindow::onCategorySelected);
    sideCol->addWidget(m_categoryTree, 1);
    m_diskCard = new DiskCard(m_sidebar);
    connect(m_diskCard, &DiskCard::openFolderRequested, this, [this]() {
        QDesktopServices::openUrl(QUrl::fromLocalFile(AppPaths::downloadsDir()));
    });
    sideCol->addWidget(m_diskCard);
    row->addWidget(m_sidebar);

    auto *pane = new QWidget(central);
    auto *paneCol = new QVBoxLayout(pane);
    paneCol->setContentsMargins(0, 0, 0, 0);
    paneCol->setSpacing(0);
    auto *tools = new QFrame(pane);
    tools->setObjectName(QStringLiteral("toolRow"));
    tools->setProperty("dfHeader", true);
    auto *toolsRow = new QHBoxLayout(tools);
    toolsRow->setContentsMargins(18, 10, 18, 10);
    toolsRow->setSpacing(8);
    m_btnSidebar = new QToolButton(tools);
    m_btnSidebar->setObjectName(QStringLiteral("btnSidebar"));
    m_btnSidebar->setIcon(themedIcon(QStringLiteral("menu")));
    m_btnSidebar->setIconSize(QSize(22, 22));
    m_btnSidebar->setAccessibleName(tr("Show categories"));
    m_btnSidebar->setToolTip(tr("Show categories"));
    m_btnSidebar->setVisible(false);
    connect(m_btnSidebar, &QToolButton::clicked, this, [this]() { m_sidebar->setVisible(!m_sidebar->isVisible()); });
    toolsRow->addWidget(m_btnSidebar);

    // The Add URL pill: paste a link, press Enter or the button.
    auto *pill = new QFrame(tools);
    pill->setObjectName(QStringLiteral("addUrlPill"));
    pill->setProperty("dfPill", true);
    pill->setFixedWidth(280);
    auto *pillRow = new QHBoxLayout(pill);
    pillRow->setContentsMargins(14, 4, 5, 4);
    pillRow->setSpacing(8);
    auto *linkIcon = new QLabel(pill);
    linkIcon->setPixmap(themedIcon(QStringLiteral("add-url")).pixmap(18, 18));
    pillRow->addWidget(linkIcon);
    m_addUrlEdit = new QLineEdit(pill);
    m_addUrlEdit->setObjectName(QStringLiteral("addUrlEdit"));
    m_addUrlEdit->setPlaceholderText(tr("Add URL"));
    m_addUrlEdit->setAccessibleName(tr("Address to download"));
    m_addUrlEdit->setFrame(false);
    pillRow->addWidget(m_addUrlEdit, 1);
    auto *addButton = new QPushButton(pill);
    addButton->setObjectName(QStringLiteral("btnAddUrl"));
    addButton->setProperty("accent", true); // the window's main action (board "Desktop")
    addButton->setProperty("dfRound", true);
    addButton->setIcon(tintedIcon(QStringLiteral("download"), "onPrimary"));
    addButton->setIconSize(QSize(20, 20));
    addButton->setFixedSize(40, 40);
    addButton->setAccessibleName(tr("Add a download"));
    addButton->setToolTip(tr("Add a download (Ctrl+N)"));
    pillRow->addWidget(addButton);
    connect(addButton, &QPushButton::clicked, this, &MainWindow::addUrlFromPill);
    connect(m_addUrlEdit, &QLineEdit::returnPressed, this, &MainWindow::addUrlFromPill);
    connect(ThemeNotifier::instance(), &ThemeNotifier::changed, this, [this, linkIcon, addButton]() {
        linkIcon->setPixmap(themedIcon(QStringLiteral("add-url")).pixmap(18, 18));
        addButton->setIcon(tintedIcon(QStringLiteral("download"), "onPrimary"));
        m_btnSidebar->setIcon(themedIcon(QStringLiteral("menu")));
    });
    toolsRow->addWidget(pill);
    auto *divider = new QFrame(tools);
    divider->setProperty("dfRule", true);
    divider->setFixedSize(1, 36);
    toolsRow->addWidget(divider);
    toolsRow->addWidget(m_toolbar, 1);
    paneCol->addWidget(tools);

    m_storageWarningBanner = new QLabel(pane);
    m_storageWarningBanner->setProperty("dfBanner", "danger"); // styled by the app sheet (P13-3)
    m_storageWarningBanner->setWordWrap(true);
    m_storageWarningBanner->setVisible(false);
    paneCol->addWidget(m_storageWarningBanner);

    m_searchEdit = new QLineEdit(this);
    m_searchEdit->setObjectName(QStringLiteral("searchPill"));
    m_searchEdit->setPlaceholderText(tr("Search in the list"));
    m_searchEdit->setClearButtonEnabled(true);
    m_searchEdit->setAccessibleName(tr("Search downloads"));
    m_searchEdit->setFixedWidth(300);
    QAction *searchIcon = m_searchEdit->addAction(themedIcon(QStringLiteral("search")), QLineEdit::LeadingPosition);
    connect(ThemeNotifier::instance(), &ThemeNotifier::changed, searchIcon,
            [searchIcon]() { searchIcon->setIcon(themedIcon(QStringLiteral("search"))); });
    menuBar()->setCornerWidget(m_searchEdit, Qt::TopRightCorner);

    m_downloadsTable = new DownloadsTableView(this);
    connect(m_downloadsTable, &DownloadsTableView::downloadDoubleClicked, this, &MainWindow::onDownloadDoubleClicked);
    connect(m_searchEdit, &QLineEdit::textChanged, m_downloadsTable, &DownloadsTableView::setSearchFilter);
    connect(m_downloadsTable, &DownloadsTableView::searchShortcutTriggered, this, [this]() {
        if (m_searchEdit) {
            m_searchEdit->setFocus();
            m_searchEdit->selectAll();
        }
    });
    connect(m_downloadsTable, &DownloadsTableView::deleteRequested, this, &MainWindow::onDeleteSelected);
    connect(m_downloadsTable, &DownloadsTableView::redownloadRequested, this, &MainWindow::onRedownload);
    connect(m_downloadsTable, &DownloadsTableView::pauseRequested, this, &MainWindow::onPauseJob);
    connect(m_downloadsTable, &DownloadsTableView::resumeRequested, this, &MainWindow::onResumeJob);
    connect(m_downloadsTable, &DownloadsTableView::moveToQueueRequested, this, [this](const QString& jobId, const QString& queueName) {
        if (!m_engineHandle) return;
        const int rc = df_queue_add_job(m_engineHandle, queueName.toUtf8().constData(), jobId.toUtf8().constData());
        statusBar()->showMessage(rc == DF_OK ? tr("Moved to \"%1\"").arg(queueName)
                                             : tr("Could not move to \"%1\" (code %2)").arg(queueName).arg(rc), 5000);
    });
    connect(m_downloadsTable, &DownloadsTableView::filtersReset, this, [this]() {
        if (m_searchEdit) m_searchEdit->clear();
    });
    connect(m_downloadsTable, &DownloadsTableView::browserRefreshRequested, this, [this](const QString& jobId) {
        beginBrowserRefresh(jobId, jobOrigin(m_engineHandle, jobId));
    });
    m_downloadsTable->setAccessibleName(tr("Downloads"));
    m_categoryTree->setAccessibleName(tr("Categories and queues"));
    m_downloadsTable->setAccessibleName(tr("Downloads"));
    m_categoryTree->setAccessibleName(tr("Categories and queues"));

    // The list, or the empty state when there is nothing in it (board "EmptyMain").
    m_centerStack = new QStackedWidget(pane);
    m_centerStack->addWidget(m_downloadsTable);
    m_emptyState = buildEmptyState(m_centerStack);
    m_centerStack->addWidget(m_emptyState);
    connect(m_downloadsTable, &DownloadsTableView::entryCountChanged, this, [this]() { updateEmptyState(); });
    paneCol->addWidget(m_centerStack, 1);
    row->addWidget(pane, 1);

    auto *findShortcut = new QShortcut(QKeySequence::Find, this);
    connect(findShortcut, &QShortcut::activated, this, [this]() {
        if (m_searchEdit) {
            m_searchEdit->setFocus();
            m_searchEdit->selectAll();
        }
    });

    setCentralWidget(central);
    updateEmptyState();

    // Footer (board "Desktop"): Select all ... speed, active count, limiter, engine state.
    m_chkSelectAll = new QCheckBox(tr("Select all"), this);
    m_chkSelectAll->setObjectName(QStringLiteral("chkSelectAll"));
    connect(m_chkSelectAll, &QCheckBox::clicked, this, [this](bool on) {
        if (on) m_downloadsTable->selectAll(); else m_downloadsTable->clearSelection();
    });
    connect(m_downloadsTable->selectionModel(), &QItemSelectionModel::selectionChanged, this, [this]() {
        const int rows = m_downloadsTable->model()->rowCount();
        const QSignalBlocker block(m_chkSelectAll);
        m_chkSelectAll->setChecked(rows > 0 && m_downloadsTable->selectionModel()->selectedRows().size() == rows);
    });
    statusBar()->addWidget(m_chkSelectAll);
    auto *speedIcon = new QLabel(this);
    speedIcon->setPixmap(tintedIcon(QStringLiteral("download"), "active").pixmap(16, 16));
    connect(ThemeNotifier::instance(), &ThemeNotifier::changed, speedIcon,
            [speedIcon]() { speedIcon->setPixmap(tintedIcon(QStringLiteral("download"), "active").pixmap(16, 16)); });
    m_statusTotalSpeed = new QLabel(this);
    m_statusTotalSpeed->setObjectName(QStringLiteral("lblSpeed"));
    m_statusTotalSpeed->setProperty("dfMono", true);
    m_statusTotalSpeed->setStyleSheet(QStringLiteral("font-size: 14px;"));
    m_statusTotalSpeed->setAccessibleName(tr("Total speed"));
    m_statusActiveCount = new QLabel(this);
    m_statusActiveCount->setObjectName(QStringLiteral("lblActive"));

    m_btnSpeedLimiterToggle = new QToolButton(this);
    m_btnSpeedLimiterToggle->setIcon(themedIcon(QStringLiteral("speed")));
    connect(ThemeNotifier::instance(), &ThemeNotifier::changed, m_btnSpeedLimiterToggle,
            [this]() { m_btnSpeedLimiterToggle->setIcon(themedIcon(QStringLiteral("speed"))); });
    m_btnSpeedLimiterToggle->setText("Limiter: Off");
    m_btnSpeedLimiterToggle->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    m_btnSpeedLimiterToggle->setCheckable(true);
    m_btnSpeedLimiterToggle->setAccessibleName(tr("Speed limiter"));
    m_btnSpeedLimiterToggle->setPopupMode(QToolButton::MenuButtonPopup);
    m_btnSpeedLimiterToggle->setToolTip(tr("Speed Limiter: Click to toggle global download bandwidth throttling"));
    m_btnSpeedLimiterToggle->setProperty("dfChip", true); // a checkable chip from the app sheet

    auto *limiterMenu = new QMenu(m_btnSpeedLimiterToggle);
    limiterMenu->setObjectName(QStringLiteral("limiterMenu"));
    connect(limiterMenu, &QMenu::aboutToShow, this, [this, limiterMenu]() { fillSpeedLimitMenu(limiterMenu); });
    fillSpeedLimitMenu(limiterMenu);
    m_btnSpeedLimiterToggle->setMenu(limiterMenu);

    connect(m_btnSpeedLimiterToggle, &QToolButton::clicked, this, [this](bool checked) {
        // Switching off keeps the last limit in memory so switching on restores it.
        applyGlobalSpeedLimit(checked ? m_lastSpeedLimitKbps : 0);
    });

    m_statusEngineState = new QLabel("Engine: Ready (Rust C-ABI)", this);

    m_statusEngineState->setObjectName(QStringLiteral("lblEngine"));
    setThemeRole(m_statusEngineState, "muted");

    statusBar()->addPermanentWidget(speedIcon);
    statusBar()->addPermanentWidget(m_statusTotalSpeed);
    statusBar()->addPermanentWidget(m_statusActiveCount);
    statusBar()->addPermanentWidget(m_btnSpeedLimiterToggle);
    statusBar()->addPermanentWidget(m_statusEngineState);
    updateStatusBarCounts();

    // The disk card follows the drive as files arrive.
    auto *diskTimer = new QTimer(this);
    connect(diskTimer, &QTimer::timeout, m_diskCard, &DiskCard::refresh);
    diskTimer->start(30000);

    setupSystemTray();
}

// In MERN terms: Initializing the System Tray Taskbar Icon (like electron.Tray)
void MainWindow::setupSystemTray()
{
    m_trayIcon = new QSystemTrayIcon(QIcon(":/branding/tray-idle.png"), this);
    // Board "TrayMenu": a header with the live speed, then the actions.
    auto *trayMenu = new QMenu(this);
    trayMenu->setObjectName(QStringLiteral("trayMenu"));
    auto *header = new QWidget(trayMenu);
    auto *headerRow = new QHBoxLayout(header);
    headerRow->setContentsMargins(12, 10, 12, 10);
    headerRow->setSpacing(10);
    auto *logo = new QLabel(header);
    logo->setPixmap(QPixmap(QStringLiteral(":/branding/app-logo.png")).scaled(32, 32, Qt::KeepAspectRatio, Qt::SmoothTransformation));
    headerRow->addWidget(logo);
    auto *headerText = new QVBoxLayout();
    headerText->setSpacing(0);
    auto *name = new QLabel(QStringLiteral("DownloadForge"), header);
    name->setStyleSheet(QStringLiteral("font-size: 15px; font-weight: bold;"));
    auto *speed = new QLabel(header);
    speed->setObjectName(QStringLiteral("lblTraySpeed"));
    speed->setProperty("dfMono", true);
    setThemeRole(speed, "accent");
    headerText->addWidget(name);
    headerText->addWidget(speed);
    headerRow->addLayout(headerText, 1);
    header->setMinimumWidth(250);
    auto *headerAction = new QWidgetAction(trayMenu); // enabled: a disabled one greys its labels
    headerAction->setDefaultWidget(header);
    trayMenu->addAction(headerAction);
    trayMenu->addSeparator();
    trayMenu->addAction(tr("Show DownloadForge"), this, &MainWindow::bringToFront);
    trayMenu->addAction(tr("Add URL..."), this, [this]() { bringToFront(); onAddUrl(); });
    trayMenu->addAction(tr("Pause all"), this, &MainWindow::onStopAll);
    trayMenu->addAction(tr("Resume all"), this, &MainWindow::onResumeAll);
    trayMenu->addSeparator();
    auto *speedMenu = trayMenu->addMenu(tr("Speed limit"));
    speedMenu->setObjectName(QStringLiteral("traySpeedMenu"));
    connect(speedMenu, &QMenu::aboutToShow, this, [this, speedMenu]() { fillSpeedLimitMenu(speedMenu); });
    fillSpeedLimitMenu(speedMenu);
    trayMenu->addAction(tr("Options..."), this, [this]() { bringToFront(); onOptions(); });
    trayMenu->addSeparator();
    trayMenu->addAction(tr("Exit"), this, &MainWindow::quitApplication);
    connect(trayMenu, &QMenu::aboutToShow, this, [this, speed, speedMenu]() {
        if (!m_downloadsTable) return;
        speed->setText(tr("%1 · %2 active")
                           .arg(DownloadsTableModel::formatSpeed(m_downloadsTable->totalSpeedBytesPerSec(), 2))
                           .arg(m_downloadsTable->activeDownloadCount()));
        const uint64_t limit = EngineSettings::get(m_engineHandle, "connection.global_speed_limit_kbps", "0").toULongLong();
        speedMenu->setTitle(tr("Speed limit: %1").arg(limit > 0 ? speedLimitLabel(limit) : tr("Off")));
    });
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

void MainWindow::playCompletionSound()
{
    SoundManager::instance().playEventSound(SoundManager::Complete);
}

void MainWindow::createMenus()
{
    auto *menuBar = this->menuBar();

    auto *tasksMenu = menuBar->addMenu("&Tasks");
    tasksMenu->addAction("&Add new download...", QKeySequence::New, this, &MainWindow::onAddUrl);
    tasksMenu->addAction("Add &batch download (wildcard)...", this, &MainWindow::onAddBatch);
    tasksMenu->addAction("&Run Site Grabber...", this, &MainWindow::onSiteGrabber);
    tasksMenu->addSeparator();
    tasksMenu->addAction("&Import from URL list (.txt, .lst, .csv)...", this, &MainWindow::onImportUrls);
    tasksMenu->addAction("&Export URL list...", this, &MainWindow::onExportUrls);
    tasksMenu->addAction("Export &all downloads as JSON...", this, &MainWindow::onExportAllJson);
    tasksMenu->addSeparator();
    tasksMenu->addAction("Toggle &Drop Target window", this, &MainWindow::onToggleDropTarget);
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
    helpMenu->addAction("Install &Browser Extension...", this, &MainWindow::onInstallExtension);
    helpMenu->addAction("Check for &Updates...", this, &MainWindow::onCheckForUpdates);
    helpMenu->addAction("&About DownloadForge...", this, [this]() {
        AboutDialog dlg(this); // board "About": the real version, not [VERSION]
        dlg.exec();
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
        SoundManager::instance().setEngineHandle(m_engineHandle);
        df_set_progress_callback(m_engineHandle, MainWindow::ffiProgressCallback, this);
        df_set_queue_finished_callback(m_engineHandle, MainWindow::ffiQueueFinishedCallback, this);
        // Schedules are local times: keep the engine's UTC offset current (DST changes too).
        auto syncOffset = [this]() {
            if (m_engineHandle) {
                df_scheduler_set_utc_offset(m_engineHandle, QDateTime::currentDateTime().offsetFromUtc());
            }
        };
        syncOffset();
        auto *offsetTimer = new QTimer(this);
        connect(offsetTimer, &QTimer::timeout, this, syncOffset);
        offsetTimer->start(60 * 1000);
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
        applyUiSettings();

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
        QString::fromUtf8(data->filename ? data->filename : ""),
        QString::fromUtf8(data->final_path ? data->final_path : "")
    );
}

void MainWindow::ffiQueueFinishedCallback(const char* queueName, int32_t powerAction, void* userData)
{
    if (!userData) return;
    auto *self = static_cast<MainWindow*>(userData);
    QString qName = QString::fromUtf8(queueName ? queueName : "");
    QMetaObject::invokeMethod(self, [self, qName, powerAction]() {
        self->handleQueueFinished(qName, powerAction);
    }, Qt::QueuedConnection);
}

void MainWindow::handleQueueFinished(const QString& queueName, int32_t powerAction)
{
    SoundManager::instance().playEventSound(SoundManager::SoundEvent::QueueFinished);
    if (m_trayIcon) {
        m_trayIcon->showMessage(tr("Queue Finished"),
                                tr("Queue \"%1\" has finished all downloads").arg(queueName),
                                QSystemTrayIcon::Information, 5000);
    }
    if (powerAction != DF_POWER_NONE) {
        startPowerCountdown(powerAction);
    }
}

void MainWindow::startPowerCountdown(int32_t powerAction)
{
    auto *countdown = new PowerActionCountdownDialog(powerAction, 30, this);
    connect(countdown, &PowerActionCountdownDialog::countdownExpired, this, &MainWindow::executePowerAction);
    countdown->setAttribute(Qt::WA_DeleteOnClose);
    countdown->show();
}

void MainWindow::executePowerAction(int32_t act)
{
    if (act == DF_POWER_EXIT_APP) {
        // "Exit DownloadForge when done" is the app's own action, not the system's.
        quitApplication();
        return;
    }
    if (!m_engineHandle) return;
    if (df_power_execute(m_engineHandle, act) != DF_OK) {
        const QString msg = tr("The system refused the power action (or it is not supported here).");
        statusBar()->showMessage(msg, 10000);
        if (m_trayIcon) m_trayIcon->showMessage(tr("Power action failed"), msg, QSystemTrayIcon::Warning, 7000);
    }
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
    QString filename,
    QString finalPath)
{
    // When this session first saw the job transfer; the "Download complete" summary uses it.
    if (status == 2 /* DF_STATUS_DOWNLOADING */ && !m_transferStartedAt.count(jobId))
        m_transferStartedAt[jobId] = QDateTime::currentMSecsSinceEpoch();

    TableDownloadEntry entry;
    entry.jobId = jobId;
    if (!filename.isEmpty()) {
        entry.filename = filename;
    }
    if (!finalPath.isEmpty()) {
        entry.finalPath = finalPath;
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

    // Read the previous state *before* the upsert: findEntry() points into the model, and the
    // upsert overwrites that row in place.
    const TableDownloadEntry* existing = m_downloadsTable->findEntry(jobId);
    const int previousStatus = existing ? existing->status : -1;
    if (entry.finalPath.isEmpty() && existing && !existing->finalPath.isEmpty()) {
        entry.finalPath = existing->finalPath;
    }

    m_downloadsTable->upsertDownload(entry);
    updateStatusBarCounts();
    const bool becameComplete = status == 5 && previousStatus != 5;
    const bool becameError = status == 6 && previousStatus != 6;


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
        } else if (becameError) {
            m_trayIcon->setIcon(QIcon(":/branding/tray-idle.png"));
            m_trayIcon->showMessage(
                tr("Download Failed"),
                tr("Download failed for %1: %2").arg(entry.filename.isEmpty() ? jobId : entry.filename, entry.errorMessage),
                QSystemTrayIcon::Critical,
                7000
            );
            SoundManager::instance().playEventSound(SoundManager::Error);
        }
    }

    if (becameError) showDownloadFailed(jobId);

    if (becameComplete) {
        const TableDownloadEntry* row = m_downloadsTable->findEntry(jobId);
        const QString name = row && !row->filename.isEmpty() ? row->filename : jobId;
        const QString path = row ? row->finalPath : entry.finalPath;
        playCompletionSound();
        if (m_trayIcon) {
            m_trayIcon->showMessage(tr("Download Complete"), tr("Finished downloading %1").arg(name),
                                    QSystemTrayIcon::Information, 5000);
        }
        // Per-job "On completion" choices from the progress dialog. The global options of the
        // same name are run by the engine (post-download hooks), so they are not repeated here.
        auto dlgIt = m_statusDialogs.find(jobId);
        if (dlgIt != m_statusDialogs.end() && dlgIt->second) {
            if (!path.isEmpty()) {
                if (dlgIt->second->openFileOnComplete()
                    && !EngineSettings::getBool(m_engineHandle, "downloads.open_file_on_complete", false)) {
                    QDesktopServices::openUrl(QUrl::fromLocalFile(path));
                }
                if (dlgIt->second->openFolderOnComplete()
                    && !EngineSettings::getBool(m_engineHandle, "downloads.open_folder_on_complete", false)) {
                    QDesktopServices::openUrl(QUrl::fromLocalFile(QFileInfo(path).absolutePath()));
                }
            }
            if (dlgIt->second->turnOffComputerOnComplete()) {
                startPowerCountdown(DF_POWER_SHUTDOWN);
            }
        }
        if (dlgIt != m_statusDialogs.end() && dlgIt->second) dlgIt->second->setFinalPath(path);
        if (EngineSettings::getBool(m_engineHandle, "downloads.show_complete_dialog", true)) {
            // Like IDM: the progress window hands over to the "Download complete" window.
            const bool statusWasVisible = dlgIt != m_statusDialogs.end() && dlgIt->second && dlgIt->second->isVisible();
            if (statusWasVisible) dlgIt->second->hide();
            auto *compDlg = new DownloadCompleteDialog(m_engineHandle, path, name, row ? row->totalBytes : totalBytes, this);
            if (auto started = m_transferStartedAt.find(jobId); started != m_transferStartedAt.end())
                compDlg->setTransferTime(QDateTime::currentMSecsSinceEpoch() - started->second);
            compDlg->setAttribute(Qt::WA_DeleteOnClose);
            compDlg->show();
            compDlg->raise();
            compDlg->activateWindow();
        }
        m_transferStartedAt.erase(jobId);
    }
}

void MainWindow::showFirstRunIfPending()
{
    if (!FirstRunDialog::isPending()) return;
    FirstRunDialog dlg(m_engineHandle, this);
    connect(&dlg, &FirstRunDialog::settingsApplied, this, &MainWindow::applyUiSettings);
    dlg.exec();
}

void MainWindow::showDownloadFailed(const QString& jobId)
{
    // Like "Download complete": only a download the user is watching (its progress window is
    // open) gets a window; queue downloads report a failure in the list and the tray.
    auto dlgIt = m_statusDialogs.find(jobId);
    if (dlgIt == m_statusDialogs.end() || !dlgIt->second || !dlgIt->second->isVisible()) return;
    const TableDownloadEntry* row = m_downloadsTable->findEntry(jobId);
    if (!row) return;
    dlgIt->second->hide();

    // Board "ErrorDialog".
    const QString saved = row->downloadedBytes > 0
        ? tr("Your progress is saved: %1 of %2.").arg(DownloadsTableModel::formatBytes(row->downloadedBytes),
                                                      row->totalBytes > 0 ? DownloadsTableModel::formatBytes(row->totalBytes) : tr("unknown size"))
        : tr("Nothing was saved yet.");
    auto* dlg = new NoticeDialog(tr("Download failed"),
                                 tr("DownloadForge could not finish this download.") + QLatin1Char(' ') + saved, this);
    dlg->setObjectName(QStringLiteral("downloadFailedDialog"));
    dlg->setAttribute(Qt::WA_DeleteOnClose);
    dlg->setGlyph(NoticeDialog::Glyph::Warning);
    dlg->setDetail((row->filename.isEmpty() ? jobId : row->filename) + QLatin1Char('\n')
                   + tr("Error: %1").arg(row->errorMessage));
    dlg->addButton(tr("Close"), NoticeDialog::Role::Normal, QStringLiteral("btnClose"));
    QPushButton* refresh = dlg->addButton(tr("Refresh address"), NoticeDialog::Role::Normal, QStringLiteral("btnRefresh"));
    QPushButton* retry = dlg->addButton(tr("Retry now"), NoticeDialog::Role::Accent, QStringLiteral("btnRetry"));
    connect(dlg, &QDialog::finished, this, [this, dlg, refresh, retry, jobId]() {
        if (dlg->clickedButton() == retry) {
            onResumeJob(jobId);
        } else if (dlg->clickedButton() == refresh) {
            QMetaObject::invokeMethod(m_downloadsTable, "onRefreshAddress", Qt::QueuedConnection, Q_ARG(QString, jobId));
        }
    });
    dlg->show();
    dlg->raise();
    dlg->activateWindow();
}

void MainWindow::onAddUrl()
{
    openAddDialog(QString());
}

void MainWindow::openAddDialog(const QString& url)
{
    AddDownloadDialog dlg(m_engineHandle, this);
    if (!url.isEmpty()) dlg.setInitialUrl(url);
    if (dlg.exec() == QDialog::Accepted) {
        const QString u = dlg.url().trimmed();
        if (PlaylistDialog::isPlaylistUrl(u)) {
            handlePlaylistUrl(u, QByteArray());
        } else {
            addFromDialog(dlg, QByteArray());
        }
    }
}

void MainWindow::addFromDialog(AddDownloadDialog& dlg, const QByteArray& headersJson,
                               const QString& outputFormat)
{
    DownloadRequest req;
    req.url = dlg.url();
    // Send a name only if the user typed one (or the browser supplied it); otherwise the engine
    // names the file from Content-Disposition, the final URL or the MIME type.
    req.filename = dlg.requestedFilename();
    req.provisionalName = dlg.filename();
    req.directory = dlg.destinationDir();
    req.category = dlg.category();
    req.connections = dlg.connections();
    req.headersJson = headersJson;
    req.fileExistsOverride = dlg.fileExistsOverride();
    req.queueName = dlg.selectedQueue();
    req.start = dlg.startImmediately();
    req.resolveWithYtdlp = dlg.useExtendedSites();
    req.ytdlpFormat = dlg.ytdlpFormat();
    // P7-7: a browser click's MP3/M4A/SRT choice survives the File Info dialog.
    QString chosenFmt = conversionFor(outputFormat);
    if (chosenFmt.isEmpty()) {
        chosenFmt = dlg.ytdlpConversion(); // "mp3" only for the Audio only row
    }
    req.outputFormat = chosenFmt;
    req.outputTitle = QFileInfo(req.provisionalName).completeBaseName();

    const SubmitResult r = submitDownload(m_engineHandle, m_downloadsTable, req);
    if (r.rc != DF_OK) {
        QMessageBox::critical(this, tr("Engine Error"), tr("Failed to add download (error code: %1)").arg(r.rc));
        return;
    }
    const TableDownloadEntry* row = m_downloadsTable->findEntry(r.jobId);
    const QString name = row ? row->filename : req.provisionalName;
    if (r.focusedExisting) {
        statusBar()->showMessage(tr("This address is already downloading: \"%1\"").arg(name), 5000);
        bringToFront();
        return;
    }
    if (req.start) {
        statusDialogFor(r.jobId, name)->show();
    }
}

bool MainWindow::refreshAdaptiveJob(const QString& jobId, const QString& videoUrl, const QString& audioUrl,
                                    const QByteArray& headersJson)
{
    if (!m_engineHandle || jobId.isEmpty() || videoUrl.isEmpty() || audioUrl.isEmpty()) {
        return false;
    }
    int32_t rc = df_download_refresh_adaptive(
        m_engineHandle,
        jobId.toUtf8().constData(),
        videoUrl.toUtf8().constData(),
        audioUrl.toUtf8().constData(),
        headersJson.isEmpty() ? nullptr : headersJson.constData()
    );
    if (rc == DF_OK) {
        if (m_downloadsTable) {
            const TableDownloadEntry* entry = m_downloadsTable->findEntry(jobId);
            if (entry) {
                TableDownloadEntry updated = *entry;
                updated.description = videoUrl;
                updated.status = 0; // DF_STATUS_QUEUED
                m_downloadsTable->sourceModel()->upsertDownload(updated);
            }
        }
        statusBar()->showMessage(tr("Adaptive download streams successfully refreshed from browser."), 5000);
        return true;
    }
    return false;
}

void MainWindow::beginBrowserRefresh(const QString& jobId, const JobOrigin& origin)
{
    if (!needsBrowserRefresh(origin)) return;
    m_pendingRefreshJobId = jobId;
    m_pendingRefreshPage = origin.pageUrl;
    m_pendingRefreshKind = origin.kind;
    m_pendingRefreshUntilMs = QDateTime::currentMSecsSinceEpoch() + 10 * 60 * 1000;
    statusBar()->showMessage(tr("Waiting for the video's page: choose the same quality in the DownloadForge menu."), 30000);
}

bool MainWindow::tryBrowserRefresh(const QJsonObject& download)
{
    if (m_pendingRefreshJobId.isEmpty()) return false;
    if (QDateTime::currentMSecsSinceEpoch() > m_pendingRefreshUntilMs) {
        m_pendingRefreshJobId.clear();
        return false;
    }
    const QJsonObject headers = download.value(QStringLiteral("headers")).toObject();
    QString referer;
    for (auto it = headers.begin(); it != headers.end(); ++it) {
        if (it.key().compare(QLatin1String("referer"), Qt::CaseInsensitive) == 0) referer = it.value().toString();
    }
    // Only the job's own page may refresh it; a job saved without its page accepts none.
    if (m_pendingRefreshPage.isEmpty() || !samePage(referer, m_pendingRefreshPage)) return false;

    const QString jobId = m_pendingRefreshJobId;
    const QByteArray headersJson = headers.isEmpty() ? QByteArray() : QJsonDocument(headers).toJson(QJsonDocument::Compact);
    bool refreshed = false;
    if (m_pendingRefreshKind == QLatin1String("sabr")) {
        const QJsonObject sabr = download.value(QStringLiteral("sabr")).toObject();
        if (!sabr.isEmpty() && m_engineHandle) {
            const QByteArray sabrJson = QJsonDocument(sabr).toJson(QJsonDocument::Compact);
            refreshed = df_download_refresh_sabr(m_engineHandle, jobId.toUtf8().constData(), sabrJson.constData(),
                                                 headersJson.isEmpty() ? nullptr : headersJson.constData()) == DF_OK;
        }
    } else {
        refreshed = refreshAdaptiveJob(jobId, download.value(QStringLiteral("url")).toString(),
                                       download.value(QStringLiteral("audio_url")).toString(), headersJson);
    }
    if (!refreshed) return false;
    m_pendingRefreshJobId.clear();
    m_pendingRefreshPage.clear();
    statusBar()->showMessage(tr("Download refreshed from the browser: resume it to continue."), 8000);
    return true;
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

    // Board "DeleteConfirm". Unfinished data always goes with the entry; finished files stay
    // unless the box is ticked.
    QStringList finishedFiles;
    bool anyUnfinished = false;
    QString singleName;
    for (const QString& id : jobIds) {
        const TableDownloadEntry* entry = m_downloadsTable->findEntry(id);
        if (entry && entry->status == 5) {
            if (!entry->finalPath.isEmpty()) finishedFiles << entry->finalPath;
        } else {
            anyUnfinished = true;
        }
        if (jobIds.size() == 1) singleName = entry && !entry->filename.isEmpty() ? entry->filename : id;
    }
    const bool one = jobIds.size() == 1;
    QString message = one ? tr("It is removed from the list.") : tr("They are removed from the list.");
    if (!finishedFiles.isEmpty())
        message += QLatin1Char(' ') + tr("Saved files stay on disk unless you tick the box below.");
    if (anyUnfinished)
        message += QLatin1Char(' ') + tr("Partly downloaded data is deleted.");
    NoticeDialog box(one ? tr("Delete \"%1\"?").arg(singleName) : tr("Delete %1 downloads?").arg(jobIds.size()),
                     message, this);
    box.setObjectName(QStringLiteral("deleteDialog"));
    QCheckBox* deleteFiles = finishedFiles.isEmpty()
        ? nullptr : box.addCheckBox(tr("Also delete the files"), QStringLiteral("chkDeleteFiles"));
    box.addButton(tr("Cancel"), NoticeDialog::Role::Normal, QStringLiteral("btnCancel"));
    QPushButton* del = box.addButton(tr("Delete"), NoticeDialog::Role::DangerFilled, QStringLiteral("btnDelete"));
    if (box.exec() != QDialog::Accepted || box.clickedButton() != del) return;

    for (const QString& id : jobIds) removeJob(id);
    if (deleteFiles && deleteFiles->isChecked()) {
        int failed = 0;
        for (const QString& path : finishedFiles)
            if (QFile::exists(path) && !QFile::remove(path)) ++failed;
        if (failed > 0)
            statusBar()->showMessage(tr("Could not delete %1 of the files from the disk").arg(failed), 6000);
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
    connect(&dlg, &OptionsDialog::settingsApplied, this, &MainWindow::applyUiSettings);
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
    dlg->setGlobalCompletionActions(
        EngineSettings::getBool(m_engineHandle, "downloads.open_file_on_complete", false),
        EngineSettings::getBool(m_engineHandle, "downloads.open_folder_on_complete", false));
    connect(dlg, &DownloadStatusDialog::pauseRequested, this, &MainWindow::onPauseJob);
    connect(dlg, &DownloadStatusDialog::resumeRequested, this, &MainWindow::onResumeJob);
    connect(dlg, &DownloadStatusDialog::cancelRequested, this, &MainWindow::onCancelJob);
    connect(dlg, &DownloadStatusDialog::openFileRequested, this, [](const QString& path) {
        if (!path.isEmpty()) QDesktopServices::openUrl(QUrl::fromLocalFile(path));
    });
    connect(dlg, &DownloadStatusDialog::openFolderRequested, this, [](const QString& path) {
        if (!path.isEmpty()) QDesktopServices::openUrl(QUrl::fromLocalFile(QFileInfo(path).absolutePath()));
    });
    if (const TableDownloadEntry* row = m_downloadsTable->findEntry(jobId)) {
        dlg->setFinalPath(row->finalPath);
        dlg->setSourceUrl(row->description); // the job's address (tableEntryFromJobInfo)
    }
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
    // HLS/DASH/FTP are engine jobs now (P7-1..P7-3): pause works the same for every kind.
    if (m_engineHandle) {
        df_download_pause(m_engineHandle, jobId.toUtf8().constData());
    }
}

void MainWindow::onStopJob(const QString& jobId)
{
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
            QString dashManifest = obj["dash_manifest"].toString();
            // R-5: a Facebook height row keeps only that short side's video Representations.
            const int dashHeight = obj["dash_height"].toInt(0);
            if (!dashManifest.isEmpty() && dashHeight > 0) {
                dashManifest = DashSelect::keepShortSide(dashManifest, dashHeight);
                if (dashManifest.isEmpty()) {
                    const QString msg = tr("The chosen quality (%1p) is not in this video's stream list. Reopen the menu and choose again.").arg(dashHeight);
                    statusBar()->showMessage(msg, 15000);
                    if (m_trayIcon) m_trayIcon->showMessage(tr("Download not added"), msg, QSystemTrayIcon::Warning, 7000);
                    return;
                }
            }
            QString baseUrl = obj["base_url"].toString();
            QJsonObject headers = obj["headers"].toObject();
            QString jobId = obj["job_id"].toString();
            // P7-7: MP3/M4A/subtitle choices from the video panel are converted on completion.
            m_pendingOutputFormat = obj["output_format"].toString();
            if (jobId.isEmpty()) {
                jobId = QUuid::createUuid().toString(QUuid::WithoutBraces);
            }

            if (tryBrowserRefresh(obj)) {
                return;
            }

            handleIncomingDownload(url, filename, category, audioUrl, headers, sabr, jobId, dashManifest, baseUrl);
        } else if (action == "batch_links") {
            QJsonArray links = obj["links"].toArray();
            showLinkPicker(links);
        } else if (action == "playlist") {
            QString url = obj["url"].toString();
            QJsonObject headers = obj["headers"].toObject();
            const QByteArray headersJson = PlaylistDialog::browserHeadersJson(headers);
            bringToFront();
            handlePlaylistUrl(url, headersJson);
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

            updateStatusBarCounts();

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
        } else if (action == "cli_add") {
            handleCliAdd(obj);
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
    const QString& explicitJobId,
    const QString& dashManifest,
    const QString& baseUrl)
{
    if (!m_engineHandle || (url.isEmpty() && sabr.isEmpty() && dashManifest.isEmpty())) return;

    // Always non-NULL: this is the browser path, which the engine restricts to public destinations.
    const QByteArray headersBytes = QJsonDocument(headers).toJson(QJsonDocument::Compact);
    const uint32_t conns = static_cast<uint32_t>(
        qMax(1, EngineSettings::get(m_engineHandle, "connection.max_connections_per_download", "8").toInt()));
    const bool isHls = QUrl(url).path().endsWith(".m3u8", Qt::CaseInsensitive);
    const bool isDashManifest = !dashManifest.isEmpty();
    const bool isMedia = !sabr.isEmpty() || isDashManifest || !audioUrl.isEmpty() || isHls;

    QString cleanName = filename.trimmed();
    QString cat = category;
    int32_t rc = DF_ERR_ENGINE;

    if (!isMedia) {
        // Plain file: pass the browser's name as is, or none so the engine resolves it (P3-3).
        if (cat.isEmpty() && !cleanName.isEmpty()) cat = categoryForFilename(cleanName);
        const QString dir = EngineSettings::destinationFor(m_engineHandle, cat);
        const bool askNow = EngineSettings::get(m_engineHandle, "downloads.duplicate_policy", "rename") == "ask"
                            && !cleanName.isEmpty() && QFile::exists(QDir(dir).filePath(cleanName));
        const bool showInfo = EngineSettings::getBool(m_engineHandle, "general.show_file_info_dialog", true)
                              && !EngineSettings::getBool(m_engineHandle, "downloads.start_immediately", false);
        if (askNow || showInfo) {
            showFileInfoForBrowser(url, cleanName, cat, headersBytes, m_pendingOutputFormat);
            return;
        }

        DownloadRequest req;
        req.url = url;
        req.filename = cleanName;
        req.provisionalName = cleanName.isEmpty() ? QFileInfo(QUrl(url).path()).fileName() : cleanName;
        req.directory = dir;
        req.category = cat.isEmpty() ? categoryForFilename(req.provisionalName) : cat;
        req.connections = conns;
        req.headersJson = headersBytes;
        req.outputFormat = conversionFor(m_pendingOutputFormat);
        req.outputTitle = QFileInfo(req.provisionalName).completeBaseName();
        const SubmitResult r = submitDownload(m_engineHandle, m_downloadsTable, req);
        rc = r.rc;
        if (rc == DF_OK) {
            if (r.focusedExisting) {
                statusBar()->showMessage(tr("This address is already downloading"), 5000);
            }
            bringToFront();
            return;
        }
        if (cleanName.isEmpty()) cleanName = req.provisionalName;
    } else {
        // Media (SABR, adaptive video+audio, HLS): these paths still need a container name.
        if (cleanName.isEmpty()) {
            if (!sabr.isEmpty()) {
                cleanName = sabr["videoId"].toString();
                if (cleanName.isEmpty()) cleanName = "youtube_video";
            } else {
                cleanName = QFileInfo(QUrl(url).path()).fileName();
                if (cleanName.isEmpty()) cleanName = "video";
            }
        }
        if (cleanName.endsWith(".m3u8", Qt::CaseInsensitive)) {
            cleanName = cleanName.left(cleanName.length() - 5) + ".mp4";
        }
        if (!cleanName.contains('.')) {
            cleanName += ".mp4";
        }
        if (cat.isEmpty()) cat = categoryForFilename(cleanName);
        const QString destDir = EngineSettings::destinationFor(m_engineHandle, cat);
        const char* headersJsonPtr = headersBytes.constData();

        char jobIdBuf[64] = {0};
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
        } else if (isDashManifest) {
            rc = df_download_add_dash_manifest(
                m_engineHandle,
                dashManifest.toUtf8().constData(),
                baseUrl.toUtf8().constData(),
                cleanName.toUtf8().constData(),
                destDir.toUtf8().constData(),
                conns,
                headersJsonPtr,
                jobIdBuf,
                sizeof(jobIdBuf)
            );
        } else if (isHls) {
            rc = df_download_add_hls(
                m_engineHandle,
                url.toUtf8().constData(),
                cleanName.toUtf8().constData(),
                destDir.toUtf8().constData(),
                conns,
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
                conns,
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
                conns,
                headersJsonPtr,
                jobIdBuf,
                sizeof(jobIdBuf)
            );
        }

        if (rc == DF_OK) {
            const QString jobId = QString::fromUtf8(jobIdBuf);
            // Same URL already running: focus that row instead of restarting it.
            if (!m_downloadsTable->focusJob(jobId)) {
                TableDownloadEntry entry;
                entry.jobId = jobId;
                entry.filename = cleanName;
                entry.category = cat;
                entry.status = 1; // DF_STATUS_PROBING (Connecting...)
                entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
                entry.description = url;
                m_downloadsTable->upsertDownload(entry);
                const QByteArray fmt = conversionFor(m_pendingOutputFormat).toUtf8();
                if (!fmt.isEmpty()) {
                    const QByteArray title = QFileInfo(cleanName).completeBaseName().toUtf8();
                    df_download_set_conversion(m_engineHandle, jobIdBuf, fmt.constData(), 0, title.constData());
                }
                df_download_start(m_engineHandle, jobIdBuf);
            } else if (!sabr.isEmpty()) {
                // P8-0b: the engine continued an unfinished job of this video with the fresh
                // session; start it (a running job just answers "already running").
                df_download_start(m_engineHandle, jobIdBuf);
            }
            bringToFront();
            return;
        }
    }

    QString failedId = explicitJobId.isEmpty() ? QUuid::createUuid().toString(QUuid::WithoutBraces) : explicitJobId;
    TableDownloadEntry entry;
    entry.jobId = failedId;
    entry.filename = cleanName;
    entry.category = cat.isEmpty() ? categoryForFilename(cleanName) : cat;
    entry.status = 6; // DF_STATUS_ERROR
    entry.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
    entry.description = url;
    entry.errorMessage = QString("Server rejected download connection (engine error code %1)").arg(rc);

    m_downloadsTable->upsertDownload(entry);
    bringToFront();

    statusBar()->showMessage(QString("Cannot start download: %1 (code %2)").arg(entry.filename).arg(rc), 10000);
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
        m_statusActiveCount->setText(tr("%1 active").arg(count));
    }
    if (m_statusTotalSpeed) {
        m_statusTotalSpeed->setText(DownloadsTableModel::formatSpeed(totalSpeed, 2));
    }
    // Sidebar counts (board "Desktop").
    if (m_categoryTree) {
        QHash<QString, int> counts;
        for (const TableDownloadEntry& e : m_downloadsTable->sourceModel()->entries()) {
            ++counts[QStringLiteral("all")];
            ++counts[categoryForFilename(e.filename).toLower()];
            ++counts[e.status == 5 ? QStringLiteral("finished") : QStringLiteral("unfinished")];
        }
        if (counts != m_lastCounts) {
            m_lastCounts = counts;
            m_categoryTree->setCounts(counts);
        }
    }
}

void MainWindow::updateEmptyState()
{
    if (!m_centerStack) return;
    m_centerStack->setCurrentWidget(m_downloadsTable->entryCount() == 0 ? m_emptyState
                                                                         : static_cast<QWidget*>(m_downloadsTable));
    updateStatusBarCounts();
}

QWidget* MainWindow::buildEmptyState(QWidget* parent)
{
    // Board "EmptyMain".
    auto *page = new QWidget(parent);
    page->setObjectName(QStringLiteral("emptyState"));
    auto *col = new QVBoxLayout(page);
    col->setSpacing(12);
    col->addStretch(1);
    auto *icon = new QLabel(page);
    icon->setObjectName(QStringLiteral("lblEmptyIcon"));
    icon->setPixmap(tintedIcon(QStringLiteral("empty-tray"), "active").pixmap(72, 72));
    icon->setAlignment(Qt::AlignCenter);
    connect(ThemeNotifier::instance(), &ThemeNotifier::changed, icon,
            [icon]() { icon->setPixmap(tintedIcon(QStringLiteral("empty-tray"), "active").pixmap(72, 72)); });
    col->addWidget(icon);
    auto *title = new QLabel(tr("Nothing downloading yet"), page);
    title->setObjectName(QStringLiteral("lblEmptyTitle"));
    title->setProperty("dfTitle", true);
    title->setStyleSheet(QStringLiteral("font-size: 22px;"));
    title->setAlignment(Qt::AlignCenter);
    col->addWidget(title);
    auto *text = new QLabel(tr("Paste a link, drop one onto this window, or press the indigo button on any video in your browser."), page);
    text->setWordWrap(true);
    text->setAlignment(Qt::AlignCenter);
    text->setFixedWidth(440); // wraps over two lines (a maximum width alone kept one clipped line)
    text->setObjectName(QStringLiteral("lblEmptyText"));
    setThemeRole(text, "muted");
    // Centred with stretches: with an alignment flag Qt ignores the wrapped label's height.
    auto *textRow = new QHBoxLayout();
    textRow->addStretch(1);
    textRow->addWidget(text);
    textRow->addStretch(1);
    col->addLayout(textRow);
    auto *buttons = new QHBoxLayout();
    buttons->setSpacing(10);
    buttons->addStretch(1);
    auto *add = new QPushButton(tr("Add URL"), page);
    add->setObjectName(QStringLiteral("btnEmptyAdd"));
    add->setProperty("accent", true);
    connect(add, &QPushButton::clicked, this, &MainWindow::onAddUrl);
    auto *ext = new QPushButton(tr("Install browser extension"), page);
    ext->setObjectName(QStringLiteral("btnInstallExtension"));
    connect(ext, &QPushButton::clicked, this, &MainWindow::onInstallExtension);
    buttons->addWidget(add);
    buttons->addWidget(ext);
    buttons->addStretch(1);
    col->addLayout(buttons);
    auto *tip = new QLabel(tr("Tip: Ctrl+N adds a download"), page);
    tip->setObjectName(QStringLiteral("lblEmptyTip"));
    tip->setProperty("dfMono", true);
    tip->setAlignment(Qt::AlignCenter);
    setThemeRole(tip, "muted");
    col->addWidget(tip);
    col->addStretch(2);
    return page;
}

void MainWindow::addUrlFromPill()
{
    const QString url = m_addUrlEdit->text().trimmed();
    m_addUrlEdit->clear();
    openAddDialog(url);
}

void MainWindow::resizeEvent(QResizeEvent* event)
{
    QMainWindow::resizeEvent(event);
    // Board "DesktopNarrow": below 760 px the sidebar folds behind the menu button and the toolbar
    // shows icons only.
    const bool narrow = width() < 760;
    if (narrow == m_narrow && m_btnSidebar && m_btnSidebar->isVisible() == narrow) return;
    m_narrow = narrow;
    if (m_btnSidebar) m_btnSidebar->setVisible(narrow);
    if (m_sidebar) m_sidebar->setVisible(!narrow);
    if (m_toolbar) m_toolbar->setToolButtonStyle(narrow ? Qt::ToolButtonIconOnly : Qt::ToolButtonTextUnderIcon);
}

QString MainWindow::speedLimitLabel(uint64_t kbps)
{
    if (kbps > 0 && kbps % 1024 == 0) return tr("%1 MB/s").arg(kbps / 1024);
    return tr("%1 KB/s").arg(kbps);
}

void MainWindow::fillSpeedLimitMenu(QMenu* menu)
{
    // Board "SpeedLimiter": a caps header, the presets with their value on the right, a check on
    // the limit in force, and Custom... (checked with its value when the limit is not a preset).
    menu->clear();
    auto *caption = new QLabel(tr("GLOBAL SPEED LIMIT"), menu);
    caption->setProperty("dfCaps", true);
    caption->setContentsMargins(12, 8, 12, 6);
    auto *header = new QWidgetAction(menu);
    header->setDefaultWidget(caption);
    header->setEnabled(false);
    menu->addAction(header);
    const uint64_t current = m_engineHandle
        ? EngineSettings::get(m_engineHandle, "connection.global_speed_limit_kbps", "0").toULongLong() : 0;
    auto *group = new QActionGroup(menu);
    group->setExclusive(true);
    bool preset = false;
    const uint64_t presets[] = {0, 1024, 2048, 5120};
    for (uint64_t kbps : presets) {
        const QString text = kbps == 0 ? tr("Off (unlimited)")
                                       : speedLimitLabel(kbps) + QLatin1Char('\t') + tr("%1 KB/s").arg(kbps);
        QAction *a = menu->addAction(text, this, [this, kbps]() { applyGlobalSpeedLimit(kbps); });
        a->setCheckable(true);
        a->setChecked(kbps == current);
        preset = preset || kbps == current;
        group->addAction(a);
    }
    QAction *custom = menu->addAction(preset ? tr("Custom...") : tr("Custom...") + QLatin1Char('\t') + tr("%1 KB/s").arg(current),
                                      this, [this, current]() {
        bool ok = false;
        const int val = QInputDialog::getInt(this, tr("Global speed limit"), tr("Speed limit in KB/s (0 = unlimited):"),
                                             current > 0 ? int(current) : 500, 0, 1000000, 50, &ok);
        if (ok) applyGlobalSpeedLimit(static_cast<uint64_t>(val));
    });
    custom->setCheckable(true);
    custom->setChecked(!preset);
    group->addAction(custom);
}

void MainWindow::applyGlobalSpeedLimit(uint64_t kbps)
{
    if (kbps > 0) m_lastSpeedLimitKbps = kbps;
    if (m_engineHandle) {
        // Persisting it through the settings service also applies it to the engine.
        EngineSettings::set(m_engineHandle, "connection.global_speed_limit_kbps", QString::number(kbps));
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

void MainWindow::applyUiSettings()
{
    if (!m_engineHandle) return;
    applyClipboardSettings();
    // Phase 13 (P13-0): Dark / Light / System from the stored appearance.
    if (auto* app = qobject_cast<QApplication*>(QCoreApplication::instance())) {
        const Appearance wanted = appearanceFromSetting(EngineSettings::get(m_engineHandle, "appearance.theme", "dark"));
        if (wanted != currentAppearance()) applyAppTheme(*app, wanted);
    }
    // Download folder: the browser path and the dialogs read it through AppPaths.
    const QString dir = EngineSettings::get(m_engineHandle, "downloads.default_directory").trimmed();
    AppPaths::setDownloadsDir(dir);

    // Start on login: keep the OS entry in step with the setting.
    const bool login = EngineSettings::getBool(m_engineHandle, "general.start_on_login", false);
    if (login != Autostart::isEnabled()) {
        if (!Autostart::apply(login, QCoreApplication::applicationFilePath())) {
            statusBar()->showMessage(tr("Could not update the start-on-login entry"), 6000);
        }
    }

    // Limiter button mirrors the stored global limit (the engine already applies it).
    const uint64_t limit = EngineSettings::get(m_engineHandle, "connection.global_speed_limit_kbps", "0").toULongLong();
    if (limit > 0) m_lastSpeedLimitKbps = limit;
    if (m_btnSpeedLimiterToggle) {
        m_btnSpeedLimiterToggle->setChecked(limit > 0);
        m_btnSpeedLimiterToggle->setText(limit > 0 ? tr("Limiter: %1 KB/s").arg(limit) : tr("Limiter: Off"));
    }
}

void MainWindow::onRedownload(const QString& jobId)
{
    const TableDownloadEntry* entry = m_downloadsTable->findEntry(jobId);
    if (!entry || !m_engineHandle) return;
    const TableDownloadEntry old = *entry;
    if (QMessageBox::question(this, tr("Redownload"),
            tr("Download \"%1\" again from the start?\nThe old entry is removed from the list; a finished file stays on disk.").arg(old.filename),
            QMessageBox::Yes | QMessageBox::No, QMessageBox::No) != QMessageBox::Yes) {
        return;
    }
    // The engine copies the job's request (including its browser-origin restriction, A5.15).
    char newId[64] = {0};
    const int rc = df_download_redownload(m_engineHandle, jobId.toUtf8().constData(), newId, sizeof(newId));
    if (rc != DF_OK) {
        QMessageBox::warning(this, tr("Redownload"),
            rc == DF_ERR_ENGINE ? tr("Redownload is available for regular downloads only.")
                                : tr("Could not redownload (error code %1).").arg(rc));
        return;
    }
    removeJob(jobId);
    TableDownloadEntry fresh;
    fresh.jobId = QString::fromUtf8(newId);
    fresh.filename = old.filename;
    fresh.category = old.category;
    fresh.description = old.description;
    fresh.status = 0;
    fresh.lastTryDate = QDateTime::currentDateTime().toString("yyyy-MM-dd hh:mm:ss");
    m_downloadsTable->upsertDownload(fresh);
    df_download_start(m_engineHandle, newId);
    m_downloadsTable->focusJob(fresh.jobId);
}

void MainWindow::showFileInfoForBrowser(const QString& url, const QString& filename, const QString& category,
                                        const QByteArray& headersJson, const QString& outputFormat)
{
    auto *dlg = new AddDownloadDialog(m_engineHandle, this);
    dlg->setAttribute(Qt::WA_DeleteOnClose);
    dlg->setSuggestedFilename(filename);
    dlg->setInitialUrl(url);
    if (!category.isEmpty()) dlg->setInitialCategory(category);
    connect(dlg, &QDialog::accepted, this, [this, dlg, headersJson, outputFormat]() {
        addFromDialog(*dlg, headersJson, outputFormat);
    });
    bringToFront();
    dlg->show();
    dlg->raise();
    dlg->activateWindow();
}

void MainWindow::showLinkPicker(const QJsonArray& linksArray)
{
    if (linksArray.isEmpty()) return;

    QList<PickedLink> links;
    for (const auto& val : linksArray) {
        QJsonObject o = val.toObject();
        QString url = o["url"].toString();
        if (url.isEmpty()) continue;
        PickedLink item;
        item.url = url;
        item.title = o["title"].toString();
        item.filename = o["filename"].toString();
        item.checked = true;
        links.append(item);
    }
    if (links.isEmpty()) return;

    auto *dlg = new LinkPickerDialog(m_engineHandle, this);
    dlg->setAttribute(Qt::WA_DeleteOnClose);
    dlg->setLinks(links);
    connect(dlg, &QDialog::accepted, this, [this, dlg]() {
        const auto chosen = dlg->selectedLinks();
        for (const auto& item : chosen) {
            DownloadRequest req;
            req.url = item.url;
            req.filename = item.filename;
            req.provisionalName = item.filename.isEmpty() ? QFileInfo(QUrl(item.url).path()).fileName() : item.filename;
            req.category = categoryForFilename(req.provisionalName);
            req.directory = EngineSettings::destinationFor(m_engineHandle, req.category);
            req.connections = static_cast<uint32_t>(qMax(1, EngineSettings::get(m_engineHandle, "connection.max_connections_per_download", "8").toInt()));
            // The links come from a web page: keep the browser policy (public_only, A5.15).
            req.headersJson = "{}";
            submitDownload(m_engineHandle, m_downloadsTable, req);
        }
    });

    bringToFront();
    dlg->show();
    dlg->raise();
    dlg->activateWindow();
}

QString MainWindow::conversionFor(const QString& outputFormat)
{
    // P7-7: audio and subtitle choices are converted; a video choice keeps its container.
    const QString f = outputFormat.trimmed().toLower();
    return (f == "mp3" || f == "m4a" || f == "srt") ? f : QString();
}


// A download whose URL came from outside the app (CLI, drop target, URL list, clipboard,
// grabber): the engine resolves the name, the category picks the folder, and non-empty
// headers ("{}") make the job public-only (A5.15).
static DownloadRequest externalRequest(df_engine_handle_t engine, const QString& url,
                                       const QString& name = QString())
{
    DownloadRequest req;
    req.url = url.trimmed();
    req.filename = name.trimmed();
    req.provisionalName = req.filename.isEmpty() ? QFileInfo(QUrl(req.url).path()).fileName() : req.filename;
    req.category = categoryForFilename(req.provisionalName);
    req.directory = EngineSettings::destinationFor(engine, req.category);
    req.connections = static_cast<uint32_t>(
        qMax(1, EngineSettings::get(engine, "connection.max_connections_per_download", "8").toInt()));
    req.headersJson = "{}";
    return req;
}

void MainWindow::handleCliAdd(const QJsonObject& cmd)
{
    const QString url = cmd.value("url").toString().trimmed();
    if (url.isEmpty() || !m_engineHandle) return;
    DownloadRequest req = externalRequest(m_engineHandle, url, cmd.value("name").toString());
    const QString dir = cmd.value("dir").toString().trimmed();
    if (!dir.isEmpty()) req.directory = dir;
    req.queueName = cmd.value("queue").toString().trimmed();
    // Without --start the download is only added (to the queue, if one was named).
    req.start = cmd.value("start").toBool(false);
    const SubmitResult r = submitDownload(m_engineHandle, m_downloadsTable, req);
    if (r.rc != DF_OK) {
        statusBar()->showMessage(tr("Command line download not added (code %1)").arg(r.rc), 8000);
    }
    if (!cmd.value("silent").toBool(false)) bringToFront();
}

void MainWindow::onAddBatch() {
    BatchDownloadDialog dlg(m_engineHandle, this);
    if (dlg.exec() != QDialog::Accepted) return;
    const QString queue = dlg.targetQueue();
    for (const QString& u : dlg.expandedUrls()) {
        // Typed by the user, like the Add URL dialog: not public-only.
        DownloadRequest req = externalRequest(m_engineHandle, u);
        req.headersJson.clear();
        req.directory = dlg.destinationDirectory();
        req.queueName = queue;
        req.start = queue.isEmpty();
        submitDownload(m_engineHandle, m_downloadsTable, req);
    }
}

int MainWindow::importUrlList(const QByteArray& content, const QString& formatHint)
{
    char* out_json = nullptr;
    if (!m_engineHandle
        || df_urllist_import(content.constData(), formatHint.toUtf8().constData(), &out_json) != DF_OK
        || !out_json) {
        return 0;
    }
    const QJsonDocument doc = QJsonDocument::fromJson(QByteArray(out_json));
    df_string_free(out_json);
    int added = 0;
    for (const auto& val : doc.array()) {
        const QJsonObject obj = val.toObject();
        // The list is untrusted: its "directory" column is ignored (a crafted list could
        // otherwise choose where files land), the category picks the folder as usual.
        DownloadRequest req = externalRequest(m_engineHandle, obj.value("url").toString(),
                                              obj.value("filename").toString());
        req.queueName = obj.value("queue").toString();
        req.start = false;
        if (submitDownload(m_engineHandle, m_downloadsTable, req).rc == DF_OK) ++added;
    }
    return added;
}

void MainWindow::onImportUrls() {
    QString path = QFileDialog::getOpenFileName(this, tr("Import URL List"), QString(), tr("Text / CSV Files (*.txt *.lst *.csv);;All Files (*)"));
    if (path.isEmpty()) return;
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) return;
    const int added = importUrlList(file.readAll(), path.endsWith(".csv", Qt::CaseInsensitive) ? "csv" : "txt");
    statusBar()->showMessage(tr("%1 downloads imported").arg(added), 6000);
}

void MainWindow::addDroppedUrls(const QStringList& urls)
{
    for (const QString& u : urls) {
        if (PlaylistDialog::isPlaylistUrl(u)) {
            handlePlaylistUrl(u, QByteArray("{}"));
        } else {
            submitDownload(m_engineHandle, m_downloadsTable, externalRequest(m_engineHandle, u));
        }
    }
}

void MainWindow::onSiteGrabber() {
    SiteGrabberWizard wizard(m_engineHandle, this);
    connect(&wizard, &SiteGrabberWizard::crawlFinished, this, [this](const QString& resultsJson) {
        QJsonParseError err;
        QJsonDocument doc = QJsonDocument::fromJson(resultsJson.toUtf8(), &err);
        if (err.error == QJsonParseError::NoError && doc.isArray()) {
            QJsonArray arr = doc.array();
            QList<PickedLink> links;
            for (const auto& v : arr) {
                QJsonObject obj = v.toObject();
                QString url = obj.value("url").toString();
                if (url.isEmpty()) continue;
                PickedLink item;
                item.url = url;
                item.filename = QFileInfo(QUrl(url).path()).fileName();
                item.title = obj.value("file_type").toString();
                item.checked = true;
                links.append(item);
            }
            if (!links.isEmpty()) {
                auto* dlg = new LinkPickerDialog(m_engineHandle, this);
                dlg->setAttribute(Qt::WA_DeleteOnClose);
                dlg->setLinks(links);
                connect(dlg, &QDialog::accepted, this, [this, dlg]() {
                    const auto chosen = dlg->selectedLinks();
                    for (const auto& item : chosen) {
                        DownloadRequest req;
                        req.url = item.url;
                        req.filename = item.filename;
                        req.provisionalName = item.filename.isEmpty() ? QFileInfo(QUrl(item.url).path()).fileName() : item.filename;
                        req.category = categoryForFilename(req.provisionalName);
                        req.directory = EngineSettings::destinationFor(m_engineHandle, req.category);
                        req.connections = static_cast<uint32_t>(qMax(1, EngineSettings::get(m_engineHandle, "connection.max_connections_per_download", "8").toInt()));
                        req.headersJson = "{}"; // public_only preserved for grabber links (A5.15)
                        submitDownload(m_engineHandle, m_downloadsTable, req);
                    }
                });
                bringToFront();
                dlg->show();
                dlg->raise();
                dlg->activateWindow();
            }
        }
    });
    wizard.exec();
}

void MainWindow::onExportUrls() {
    QString path = QFileDialog::getSaveFileName(this, tr("Export URL List"), "urls.txt", tr("Text File (*.txt);;LST File (*.lst);;CSV File (*.csv)"));
    if (path.isEmpty()) return;

    char* out_json = nullptr;
    int32_t rc = df_download_export_all_json(m_engineHandle, &out_json);
    if (rc != DF_OK || out_json == nullptr) return;

    QJsonDocument doc = QJsonDocument::fromJson(QByteArray(out_json));
    df_string_free(out_json);
    if (!doc.isArray()) return;

    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Text)) return;

    if (path.endsWith(".csv", Qt::CaseInsensitive)) {
        file.write("url,filename,directory,queue\n");
        for (const auto& val : doc.array()) {
            QJsonObject obj = val.toObject();
            QString line = QString("\"%1\",\"%2\",\"%3\",\"%4\"\n")
                .arg(obj.value("url").toString().replace('"', "\"\""))
                .arg(obj.value("filename").toString().replace('"', "\"\""))
                .arg(obj.value("directory").toString().replace('"', "\"\""))
                .arg(obj.value("queue_name").toString().replace('"', "\"\""));
            file.write(line.toUtf8());
        }
    } else {
        for (const auto& val : doc.array()) {
            QJsonObject obj = val.toObject();
            QString u = obj.value("url").toString();
            if (!u.isEmpty()) {
                file.write(QString("%1\n").arg(u).toUtf8());
            }
        }
    }
    file.close();
}

void MainWindow::onExportAllJson() {
    QString path = QFileDialog::getSaveFileName(this, tr("Export All Downloads JSON"), "downloads.json", tr("JSON Files (*.json)"));
    if (path.isEmpty()) return;

    char* out_json = nullptr;
    int32_t rc = df_download_export_all_json(m_engineHandle, &out_json);
    if (rc == DF_OK && out_json != nullptr) {
        QFile file(path);
        if (file.open(QIODevice::WriteOnly | QIODevice::Text)) {
            file.write(out_json);
            file.close();
        }
        df_string_free(out_json);
    }
}

void MainWindow::onToggleDropTarget() {
    if (!m_dropTarget) {
        m_dropTarget = new DropTargetWindow(this);
        connect(m_dropTarget, &DropTargetWindow::urlsDropped, this, &MainWindow::addDroppedUrls);
    }
    m_dropTarget->setVisible(!m_dropTarget->isVisible());
}

void MainWindow::applyClipboardSettings()
{
    if (!m_clipboardMonitor || !m_engineHandle) return;
    m_clipboardMonitor->setEnabled(EngineSettings::getBool(m_engineHandle, "general.monitor_clipboard", true));
    const QString exts = EngineSettings::get(m_engineHandle, "file_types.monitored_extensions");
    if (!exts.trimmed().isEmpty()) {
        m_clipboardMonitor->setMonitoredExtensions(exts.split(QRegularExpression("[,;\\s]+"), Qt::SkipEmptyParts));
    }
}

void MainWindow::onClipboardUrlDetected(const QString& url) {
    if (m_trayIcon) {
        m_trayIcon->showMessage(tr("DownloadForge: URL Captured"), tr("Captured from clipboard: %1").arg(url), QSystemTrayIcon::Information, 3000);
    }
    if (PlaylistDialog::isPlaylistUrl(url)) {
        handlePlaylistUrl(url, QByteArray("{}"));
        return;
    }
    AddDownloadDialog dlg(m_engineHandle, this);
    dlg.setInitialUrl(url);
    if (dlg.exec() == QDialog::Accepted) {
        // Clipboard text can be put there by any web page: public-only (A5.15).
        addFromDialog(dlg, QByteArray("{}"));
    }
}

void MainWindow::handlePlaylistUrl(const QString& url, const QByteArray& headersJson)
{
    if (PlaylistDialog::isVideoInPlaylistUrl(url)) {
        QMessageBox msg(this);
        msg.setWindowTitle(tr("Playlist Detected"));
        msg.setText(tr("This link contains both a video and a playlist.\n\nWould you like to download:"));
        auto *btnVideo = msg.addButton(tr("This video"), QMessageBox::ActionRole);
        auto *btnPlaylist = msg.addButton(tr("The whole playlist"), QMessageBox::ActionRole);
        auto *btnCancel = msg.addButton(QMessageBox::Cancel);
        msg.exec();
        if (msg.clickedButton() == btnCancel) {
            return;
        }
        if (msg.clickedButton() == btnVideo) {
            AddDownloadDialog dlg(m_engineHandle, this);
            dlg.setInitialUrl(url);
            if (dlg.exec() == QDialog::Accepted) {
                addFromDialog(dlg, headersJson);
            }
            return;
        }
    }

    auto *progress = new QProgressDialog(tr("Reading playlist with yt-dlp..."), tr("Cancel"), 0, 0, this);
    progress->setWindowModality(Qt::WindowModal);
    progress->setMinimumDuration(0);
    progress->setValue(0);
    progress->show();

    struct ResolveContext {
        MainWindow *win;
        QProgressDialog *progress;
        QByteArray headersJson;
        std::atomic<bool> cancelled{false};
    };

    auto *ctx = new ResolveContext{this, progress, headersJson, {false}};
    connect(progress, &QProgressDialog::canceled, this, [ctx]() {
        ctx->cancelled.store(true);
    });

    auto cb = [](int32_t statusCode, const char *resultJson, void *userData) {
        auto *c = static_cast<ResolveContext*>(userData);
        const QString res = resultJson ? QString::fromUtf8(resultJson) : QString();
        QMetaObject::invokeMethod(c->win, [c, statusCode, res]() {
            if (!c->cancelled.load()) {
                c->progress->close();
                c->win->onPlaylistResolved(statusCode, res, c->headersJson);
            }
            c->progress->deleteLater();
            delete c;
        }, Qt::QueuedConnection);
    };

    int rc = df_playlist_resolve(
        m_engineHandle,
        url.toUtf8().constData(),
        headersJson.isEmpty() ? nullptr : headersJson.constData(),
        cb,
        ctx
    );
    if (rc != DF_OK) {
        progress->close();
        progress->deleteLater();
        delete ctx;
        QMessageBox::critical(this, tr("Playlist Error"), tr("Failed to start playlist resolver (code %1)").arg(rc));
    }
}

void MainWindow::onPlaylistResolved(int statusCode, const QString& resultJson, const QByteArray& headersJson)
{
    if (statusCode != DF_OK || resultJson.trimmed().isEmpty()) {
        QMessageBox::critical(this, tr("Playlist Error"),
            tr("Failed to read playlist:\n%1").arg(resultJson.isEmpty() ? tr("Unknown error") : resultJson));
        return;
    }

    PlaylistDialog dlg(m_engineHandle, resultJson, this);
    if (dlg.exec() == QDialog::Accepted) {
        const QByteArray batchJson = dlg.buildBatchJson();
        char batchIdBuf[64] = {0};
        int rc = df_download_add_playlist_batch(
            m_engineHandle,
            batchJson.constData(),
            headersJson.isEmpty() ? nullptr : headersJson.constData(),
            batchIdBuf,
            sizeof(batchIdBuf)
        );
        if (rc != DF_OK) {
            QMessageBox::critical(this, tr("Playlist Error"), tr("Failed to add playlist batch (code %1)").arg(rc));
            return;
        }

        df_job_info_t* jobList = nullptr;
        uint32_t jobCount = 0;
        if (df_download_list(m_engineHandle, &jobList, &jobCount) == DF_OK) {
            for (uint32_t i = 0; i < jobCount; ++i) {
                m_downloadsTable->upsertDownload(tableEntryFromJobInfo(jobList[i]));
            }
            df_download_list_free(jobList, jobCount);
        }
        updateStatusBarCounts();

        statusBar()->showMessage(tr("Added playlist: \"%1\" (%2 videos)")
            .arg(dlg.playlistTitle())
            .arg(dlg.selectedCount()), 5000);
    }
}

void MainWindow::onInstallExtension()
{
    // A packaged install has the bridge next to the app: (re)write the per-user host manifests
    // with the canonical extension IDs. A development build is left to
    // bridge/register-linux-hosts.sh, which registers the native-host.sh wrapper instead.
#if defined(Q_OS_WIN)
    const QString bridge = QCoreApplication::applicationDirPath() + QStringLiteral("/downloadforge-bridge.exe");
#else
    const QString bridge = QCoreApplication::applicationDirPath() + QStringLiteral("/downloadforge-bridge");
#endif
    const bool repaired = QFileInfo(bridge).isFile() && BrowserIntegration::repair(bridge);
    ExtensionSetupDialog dlg(BrowserIntegration::extensionDir(), repaired || BrowserIntegration::isRegistered(), this);
    dlg.exec();
}

void MainWindow::onCheckForUpdates()
{
    if (!m_updateChecker) {
        m_updateChecker = new UpdateChecker(this);
        connect(m_updateChecker, &UpdateChecker::updateAvailable, this, [this](const QString &latestVersion, const QString &notes, const QString &downloadUrl) {
            const QString prompt = tr("A new version (%1) of DownloadForge is available.\n\nRelease Notes:\n%2\n\nWould you like to open the release download page?")
                                       .arg(latestVersion, notes.left(400));
            if (QMessageBox::question(this, tr("Update Available"), prompt, QMessageBox::Yes | QMessageBox::No) == QMessageBox::Yes) {
                // Check if any downloads are actively transferring
                const int activeCount = m_downloadsTable ? m_downloadsTable->activeDownloadCount() : 0;
                if (activeCount > 0) {
                    QMessageBox::warning(this, tr("Active Downloads Running"),
                        tr("DownloadForge currently has %1 active download(s) running.\n"
                           "To prevent corrupt transfers, do not restart or update the application until active downloads are completed or paused.")
                            .arg(activeCount));
                }
                QDesktopServices::openUrl(QUrl(downloadUrl));
            }
        });
        connect(m_updateChecker, &UpdateChecker::alreadyLatest, this, [this](const QString &currentVersion) {
            QMessageBox::information(this, tr("Check for Updates"),
                tr("DownloadForge is up to date (version %1).").arg(currentVersion));
        });
        connect(m_updateChecker, &UpdateChecker::checkFailed, this, [this](const QString &error) {
            QMessageBox::warning(this, tr("Update Check Failed"),
                tr("Could not check for updates:\n%1").arg(error));
        });
    }

    m_updateChecker->checkForUpdates(false);
}

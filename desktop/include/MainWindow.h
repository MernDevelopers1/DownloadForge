#ifndef MAINWINDOW_H
#define MAINWINDOW_H

#include <QMainWindow>
#include <QLineEdit>
#include <QToolButton>
#include <QHash>
#include <QFrame>
#include <QJsonArray>
#include <QSplitter>
#include <QStatusBar>
#include <QLabel>
#include <QCloseEvent>
#include <QProcess>
#include <QJsonObject>
#include <QJsonDocument>
#include <map>
#include <memory>
#include "downloadforge.h"
#include "ToolbarView.h"
#include "CategoryTreeView.h"
#include "DownloadsTableView.h"
#include "DownloadStatusDialog.h"
#include "IpcProtocol.h"

struct JobOrigin;

class MainWindow : public QMainWindow {
    Q_OBJECT

public:
    // Board "FirstRun": shown once, after the window first appears (main.cpp).
    void showFirstRunIfPending();
    explicit MainWindow(QWidget *parent = nullptr);
    ~MainWindow() override;

    bool refreshAdaptiveJob(const QString& jobId, const QString& videoUrl, const QString& audioUrl,
                            const QByteArray& headersJson = QByteArray());
    // O-3 browser refresh: wait (10 minutes) for a handoff from this job's page.
    void beginBrowserRefresh(const QString& jobId, const JobOrigin& origin);
    // Called for every browser download handoff: true when it refreshed the waiting job.
    bool tryBrowserRefresh(const QJsonObject& download);
    void quitApplication();
    QLabel* storageWarningBanner() const { return m_storageWarningBanner; }
    df_engine_handle_t engineHandle() const { return m_engineHandle; }
    void handleIpcMessage(const QByteArray& line);
    QString ipcToken() const { return m_ipcToken; }
    // P8-6: `downloadforge --add URL [--dir] [--name] [--queue] [--start] [--silent]`, from the
    // IPC (a second launch) or directly (the launch that started the app).
    void handleCliAdd(const QJsonObject& cmd);
    // P8-2: adds the URLs of a .txt/.lst/.csv list (not started); returns how many were added.
    int importUrlList(const QByteArray& content, const QString& formatHint);
    // P8-4: links dropped on the drop target (started at once).
    void addDroppedUrls(const QStringList& urls);
    class ClipboardMonitor* clipboardMonitor() const { return m_clipboardMonitor; }

protected:
    void closeEvent(QCloseEvent *event) override;

signals:
    void progressReceived(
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
        QString filename = QString(),
        QString finalPath = QString()
    );

protected:
    void resizeEvent(QResizeEvent* event) override;

private slots:
    void onAddUrl();
    // Board "ErrorDialog": the watched download's progress window hands over to "Download failed".
    void showDownloadFailed(const QString& jobId);
    void onResumeSelected();
    void onPauseSelected();
    void onStopSelected();
    void onStopAll();
    void onResumeAll();
    void onDeleteSelected();
    void onDeleteCompleted();
    void onOptions();
    void onScheduler();
    void onSiteManager();
    void onStartQueue();
    void onStopQueue();
    void onCheckForUpdates();
    // "Install browser extension": registers the browser connection and shows the add steps.
    void onInstallExtension();

    void onCategorySelected(const QString& category);
    void onDownloadDoubleClicked(const QString& jobId);

    void onProgressEvent(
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
        QString filename = QString(),
        QString finalPath = QString()
    );

    void onPauseJob(const QString& jobId);
    void onStopJob(const QString& jobId);
    void onResumeJob(const QString& jobId);
    void onCancelJob(const QString& jobId);

    // Browser Extension Native Messaging IPC slots
    void onNewIpcConnection();
    void onIpcReadyRead();
    void bringToFront();

private:
    void setupUi();
    void setupEngine();
    void setupIpcServer();
    void createMenus();

    void handleIncomingDownload(
        const QString& url,
        const QString& filename,
        const QString& category,
        const QString& audioUrl = QString(),
        const QJsonObject& headers = QJsonObject(),
        const QJsonObject& sabr = QJsonObject(),
        const QString& explicitJobId = QString(),
        const QString& dashManifest = QString(),
        const QString& baseUrl = QString()
    );

    void updateStatusBarCounts();
    void updateEmptyState();
    QWidget* buildEmptyState(QWidget* parent);
    void addUrlFromPill();
    void openAddDialog(const QString& url);
    void removeJob(const QString& jobId);
    DownloadStatusDialog* statusDialogFor(const QString& jobId, const QString& filename);

    static void ffiProgressCallback(const df_progress_data_t* data, void* userData);
    static void ffiQueueFinishedCallback(const char* queueName, int32_t powerAction, void* userData);
    void handleQueueFinished(const QString& queueName, int32_t powerAction);
    void startPowerCountdown(int32_t powerAction);
    void executePowerAction(int32_t powerAction);

    df_engine_handle_t m_engineHandle{nullptr};

    ToolbarView *m_toolbar{nullptr};
    QFrame *m_sidebar{nullptr};
    class DiskCard *m_diskCard{nullptr};
    QToolButton *m_btnSidebar{nullptr};
    QLineEdit *m_addUrlEdit{nullptr};
    class QStackedWidget *m_centerStack{nullptr};
    QWidget *m_emptyState{nullptr};
    class QCheckBox *m_chkSelectAll{nullptr};
    bool m_narrow{false};
    QHash<QString, int> m_lastCounts;
    CategoryTreeView *m_categoryTree{nullptr};
    class QLineEdit *m_searchEdit{nullptr};
    DownloadsTableView *m_downloadsTable{nullptr};
    QLabel *m_storageWarningBanner{nullptr};

    QLabel *m_statusActiveCount{nullptr};
    QLabel *m_statusTotalSpeed{nullptr};
    class QToolButton *m_btnSpeedLimiterToggle{nullptr};
    QLabel *m_statusEngineState{nullptr};

    void applyGlobalSpeedLimit(uint64_t kbps);
    // Fills a speed-limit menu (status chip, tray) from the stored limit (board "SpeedLimiter").
    void fillSpeedLimitMenu(QMenu* menu);
    static QString speedLimitLabel(uint64_t kbps);
    // Re-applies the settings the desktop itself consumes (download folder, start on login,
    // limiter button) after start-up and after the Options dialog saved.
    void applyUiSettings();
    void handlePlaylistUrl(const QString& url, const QByteArray& headersJson = QByteArray());
    void onPlaylistResolved(int statusCode, const QString& resultJson, const QByteArray& headersJson);
    // Opens the Download File Info dialog for a browser click (general.show_file_info_dialog).
    // `outputFormat` is the browser's MP3/M4A/SRT choice, carried to the dialog's accept.
    void showFileInfoForBrowser(const QString& url, const QString& filename, const QString& category,
                                const QByteArray& headersJson, const QString& outputFormat = QString());
    void showLinkPicker(const QJsonArray& linksArray);
    // P7-7: format chosen in the browser for the download being handled ("" = none).
    QString m_pendingOutputFormat;
    QString m_pendingRefreshJobId;
    QString m_pendingRefreshPage;
    QString m_pendingRefreshKind;
    qint64 m_pendingRefreshUntilMs = 0;
    static QString conversionFor(const QString& outputFormat);
    void addFromDialog(class AddDownloadDialog& dlg, const QByteArray& headersJson,
                       const QString& outputFormat = QString());
    void onRedownload(const QString& jobId);
    void onAddBatch();
    void onSiteGrabber();
    void onImportUrls();
    void onExportUrls();
    void onExportAllJson();
    void onToggleDropTarget();
    void onClipboardUrlDetected(const QString& url);
    void applyClipboardSettings();
    // Last non-zero global limit, so the status-bar toggle can switch it back on.
    uint64_t m_lastSpeedLimitKbps{500};

    std::map<QString, DownloadStatusDialog*> m_statusDialogs;
    std::map<QString, qint64> m_transferStartedAt; // job id -> ms since epoch, first DOWNLOADING seen

    // In MERN / desktop terms: System Tray Icon (displays in the OS notification taskbar)
    class QSystemTrayIcon *m_trayIcon{nullptr};
    class QLocalServer *m_localServer{nullptr};
    QString m_ipcToken;
    std::map<class QLocalSocket*, IpcLineBuffer> m_ipcBuffers;
    bool m_isQuitting{false};
    class DropTargetWindow* m_dropTarget{nullptr};
    class ClipboardMonitor* m_clipboardMonitor{nullptr};
    class UpdateChecker* m_updateChecker{nullptr};
    void setupSystemTray();
    void playCompletionSound();
};

#endif // MAINWINDOW_H

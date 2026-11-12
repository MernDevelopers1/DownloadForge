#ifndef DOWNLOADSTATUSDIALOG_H
#define DOWNLOADSTATUSDIALOG_H

#include <QDialog>
#include <QLabel>
#include <QProgressBar>
#include <QPushButton>
#include <QCheckBox>
#include <QSpinBox>
#include <QTabWidget>
#include "SegmentVisualizerWidget.h"
#include <downloadforge.h>
#include <vector>

class DownloadStatusDialog : public QDialog {
    Q_OBJECT

public:
    explicit DownloadStatusDialog(
        df_engine_handle_t engineHandle,
        const QString& jobId,
        const QString& filename,
        QWidget *parent = nullptr
    );
    ~DownloadStatusDialog() override = default;

    QString jobId() const { return m_jobId; }

    void updateProgress(
        uint64_t totalBytes,
        uint64_t downloadedBytes,
        uint64_t speedBytesPerSec,
        double percent,
        int status,
        uint32_t activeConnections,
        const std::vector<VisualizerSegment>& segments
    );

    bool openFileOnComplete() const;
    // When Options already opens the file/folder for every download, show that box checked and
    // locked here (the engine runs it; MainWindow must not run it a second time).
    void setGlobalCompletionActions(bool openFile, bool openFolder);
    bool openFolderOnComplete() const;
    bool turnOffComputerOnComplete() const;
    // Where the finished file is; used by the completion view's Open / Open folder buttons.
    void setFinalPath(const QString& path) { m_finalPath = path; }

signals:
    void pauseRequested(const QString& jobId);
    void resumeRequested(const QString& jobId);
    void cancelRequested(const QString& jobId);
    void openFileRequested(const QString& path);
    void openFolderRequested(const QString& path);

private slots:
    void onPauseResumeClicked();
    void onSpeedLimitToggled(bool enabled);
    void onSpeedLimitValueChanged(int value);

private:
    void setupUi();
    void createConnectionsTab();
    void createSpeedLimiterTab();
    void createOnCompletionTab();

    void applySpeedLimit();
    QString formatBytes(uint64_t bytes) const;
    QString formatSpeed(uint64_t bytesPerSec, int status = 2) const;

    df_engine_handle_t m_engineHandle{nullptr};
    QString m_jobId;
    QString m_filename;
    bool m_isPaused{false};

    // Header progress overview
    QLabel *m_lblFileName{nullptr};
    QLabel *m_lblStatus{nullptr};
    QLabel *m_lblFileSize{nullptr};
    QLabel *m_lblDownloaded{nullptr};
    QLabel *m_lblTransferRate{nullptr};
    QLabel *m_lblTimeLeft{nullptr};
    QLabel *m_lblConnections{nullptr};
    QProgressBar *m_progressBar{nullptr};

    // Tabbed container
    QTabWidget *m_tabWidget{nullptr};

    // Tab 1: Connections visualizer
    SegmentVisualizerWidget *m_visualizer{nullptr};

    // Tab 2: Speed limiter
    QCheckBox *m_chkSpeedLimit{nullptr};
    QSpinBox *m_spinSpeedLimit{nullptr};

    // Tab 3: On completion
    QCheckBox *m_chkOpenFileOnDone{nullptr};
    QCheckBox *m_chkOpenFolderOnDone{nullptr};
    QCheckBox *m_chkTurnOffComputer{nullptr};

    // Bottom action buttons
    QPushButton *m_btnPauseResume{nullptr};
    QPushButton *m_btnCancel{nullptr};
    QPushButton *m_btnHide{nullptr};
    bool m_completed{false};
    QString m_finalPath;
};

#endif // DOWNLOADSTATUSDIALOG_H

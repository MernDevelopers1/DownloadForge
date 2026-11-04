#ifndef DOWNLOADSTATUSDIALOG_H
#define DOWNLOADSTATUSDIALOG_H

#include <QDialog>
#include <QLabel>
#include <QProgressBar>
#include <QPushButton>
#include <QCheckBox>
#include <QSlider>
#include "SegmentVisualizerWidget.h"
#include <vector>

class DownloadStatusDialog : public QDialog {
    Q_OBJECT

public:
    explicit DownloadStatusDialog(const QString& jobId, const QString& filename, QWidget *parent = nullptr);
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

signals:
    void pauseRequested(const QString& jobId);
    void resumeRequested(const QString& jobId);
    void cancelRequested(const QString& jobId);

private slots:
    void onPauseResumeClicked();

private:
    void setupUi();
    QString formatBytes(uint64_t bytes) const;
    QString formatSpeed(uint64_t bytesPerSec, int status = 2) const;

    QString m_jobId;
    QString m_filename;
    bool m_isPaused{false};

    QLabel *m_lblFileName{nullptr};
    QLabel *m_lblStatus{nullptr};
    QLabel *m_lblFileSize{nullptr};
    QLabel *m_lblDownloaded{nullptr};
    QLabel *m_lblTransferRate{nullptr};
    QLabel *m_lblTimeLeft{nullptr};
    QLabel *m_lblConnections{nullptr};
    QProgressBar *m_progressBar{nullptr};
    SegmentVisualizerWidget *m_visualizer{nullptr};

    QPushButton *m_btnPauseResume{nullptr};
    QPushButton *m_btnCancel{nullptr};
    QPushButton *m_btnHide{nullptr};
};

#endif // DOWNLOADSTATUSDIALOG_H

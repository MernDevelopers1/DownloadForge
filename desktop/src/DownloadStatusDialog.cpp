#include "DownloadStatusDialog.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QGroupBox>

DownloadStatusDialog::DownloadStatusDialog(const QString& jobId, const QString& filename, QWidget *parent)
    : QDialog(parent), m_jobId(jobId), m_filename(filename)
{
    setWindowTitle(QString("%1 - Download status").arg(filename));
    resize(560, 380);
    setupUi();
}

void DownloadStatusDialog::setupUi()
{
    auto *mainLayout = new QVBoxLayout(this);

    // File info group
    auto *infoGroup = new QGroupBox("Download Progress", this);
    auto *gridLayout = new QGridLayout(infoGroup);

    gridLayout->addWidget(new QLabel("File name:"), 0, 0);
    m_lblFileName = new QLabel(m_filename);
    m_lblFileName->setStyleSheet("font-weight: bold;");
    gridLayout->addWidget(m_lblFileName, 0, 1);

    gridLayout->addWidget(new QLabel("Status:"), 1, 0);
    m_lblStatus = new QLabel("Connecting...");
    gridLayout->addWidget(m_lblStatus, 1, 1);

    gridLayout->addWidget(new QLabel("File size:"), 2, 0);
    m_lblFileSize = new QLabel("Calculating...");
    gridLayout->addWidget(m_lblFileSize, 2, 1);

    gridLayout->addWidget(new QLabel("Downloaded:"), 3, 0);
    m_lblDownloaded = new QLabel("0 B");
    gridLayout->addWidget(m_lblDownloaded, 3, 1);

    gridLayout->addWidget(new QLabel("Transfer rate:"), 4, 0);
    m_lblTransferRate = new QLabel("0 B/s");
    gridLayout->addWidget(m_lblTransferRate, 4, 1);

    gridLayout->addWidget(new QLabel("Time left:"), 5, 0);
    m_lblTimeLeft = new QLabel("-");
    gridLayout->addWidget(m_lblTimeLeft, 5, 1);

    gridLayout->addWidget(new QLabel("Connections:"), 6, 0);
    m_lblConnections = new QLabel("0 active");
    gridLayout->addWidget(m_lblConnections, 6, 1);

    mainLayout->addWidget(infoGroup);

    // Overall Progress Bar
    m_progressBar = new QProgressBar(this);
    m_progressBar->setRange(0, 1000);
    m_progressBar->setValue(0);
    m_progressBar->setTextVisible(true);
    m_progressBar->setFormat("%p%");
    mainLayout->addWidget(m_progressBar);

    // Segment Visualizer Group (Signature IDM feature)
    auto *visualizerGroup = new QGroupBox("Multi-Connection Dynamic Visualizer", this);
    auto *vLayout = new QVBoxLayout(visualizerGroup);
    m_visualizer = new SegmentVisualizerWidget(this);
    vLayout->addWidget(m_visualizer);
    mainLayout->addWidget(visualizerGroup);

    // Action buttons
    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch();

    m_btnPauseResume = new QPushButton("Pause", this);
    connect(m_btnPauseResume, &QPushButton::clicked, this, &DownloadStatusDialog::onPauseResumeClicked);
    btnLayout->addWidget(m_btnPauseResume);

    m_btnCancel = new QPushButton("Cancel", this);
    connect(m_btnCancel, &QPushButton::clicked, this, [this]() {
        emit cancelRequested(m_jobId);
        reject();
    });
    btnLayout->addWidget(m_btnCancel);

    m_btnHide = new QPushButton("Hide", this);
    connect(m_btnHide, &QPushButton::clicked, this, &QDialog::hide);
    btnLayout->addWidget(m_btnHide);

    mainLayout->addLayout(btnLayout);
}

void DownloadStatusDialog::onPauseResumeClicked()
{
    if (m_isPaused) {
        emit resumeRequested(m_jobId);
        m_btnPauseResume->setText("Pause");
        m_isPaused = false;
    } else {
        emit pauseRequested(m_jobId);
        m_btnPauseResume->setText("Resume");
        m_isPaused = true;
    }
}

void DownloadStatusDialog::updateProgress(
    uint64_t totalBytes,
    uint64_t downloadedBytes,
    uint64_t speedBytesPerSec,
    double percent,
    int status,
    uint32_t activeConnections,
    const std::vector<VisualizerSegment>& segments)
{
    m_lblFileSize->setText(formatBytes(totalBytes));
    m_lblDownloaded->setText(QString("%1 (%2%)").arg(formatBytes(downloadedBytes)).arg(percent, 0, 'f', 1));
    m_lblTransferRate->setText(formatSpeed(speedBytesPerSec, status));
    m_lblConnections->setText(QString("%1 parallel connections").arg(activeConnections));

    switch (status) {
        case 1: m_lblStatus->setText("Probing remote server..."); break;
        case 2: m_lblStatus->setText("Downloading"); break;
        case 3: m_lblStatus->setText("Paused"); break;
        case 4: m_lblStatus->setText("Assembling parts into file..."); break;
        case 5: m_lblStatus->setText("Complete"); break;
        case 6: m_lblStatus->setText("Error occurred"); break;
        case 7: m_lblStatus->setText("Stopped"); break;
        default: break;
    }

    if (totalBytes > 0 && speedBytesPerSec > 0 && downloadedBytes < totalBytes) {
        uint64_t rem = (totalBytes - downloadedBytes) / speedBytesPerSec;
        m_lblTimeLeft->setText(QString("%1 min %2 sec").arg(rem / 60).arg(rem % 60));
    } else if (downloadedBytes >= totalBytes && totalBytes > 0) {
        m_lblTimeLeft->setText("00:00");
    } else if (status == 2) {
        m_lblTimeLeft->setText("Calculating...");
    }

    m_progressBar->setValue(static_cast<int>(percent * 10.0));

    // Update connection visualizer segments
    m_visualizer->updateSegments(totalBytes, segments);

    if (status == 3 /* paused */ || status == 7 /* stopped */) {
        m_btnPauseResume->setText("Resume");
        m_isPaused = true;
    } else if (status == 2 /* downloading */) {
        m_btnPauseResume->setText("Pause");
        m_isPaused = false;
    } else if (status == 5 /* complete */) {
        m_btnPauseResume->setEnabled(false);
    }
}

QString DownloadStatusDialog::formatBytes(uint64_t bytes) const
{
    if (bytes == 0) return "Unknown";
    const char* units[] = {"B", "KB", "MB", "GB", "TB"};
    int idx = 0;
    double d = static_cast<double>(bytes);
    while (d >= 1024.0 && idx < 4) {
        d /= 1024.0;
        idx++;
    }
    return QString::asprintf("%.2f %s", d, units[idx]);
}

QString DownloadStatusDialog::formatSpeed(uint64_t bytesPerSec, int status) const
{
    if (status == 2 /* downloading */ || status == 1 /* connecting */ || status == 4 /* assembling */) {
        if (bytesPerSec == 0) return "0.00 KB/s";
        return formatBytes(bytesPerSec) + "/s";
    }
    if (bytesPerSec == 0) return "-";
    return formatBytes(bytesPerSec) + "/s";
}


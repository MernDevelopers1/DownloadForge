#include "DownloadStatusDialog.h"
#include "DialogStyle.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QFormLayout>
#include <QGroupBox>

DownloadStatusDialog::DownloadStatusDialog(
    df_engine_handle_t engineHandle,
    const QString& jobId,
    const QString& filename,
    QWidget *parent
)
    : QDialog(parent), m_engineHandle(engineHandle), m_jobId(jobId), m_filename(filename)
{
    setWindowTitle(QString("%1 - Download status").arg(filename));
    resize(600, 480);
    setupUi();
}

void DownloadStatusDialog::setupUi()
{
    setStyleSheet(
        "QDialog { background-color: #0D1117; color: #E6EDF3; font-size: 13px; }"
        "QGroupBox { color: #00E5FF; font-weight: bold; border: 1px solid #30363D; border-radius: 6px; margin-top: 10px; padding-top: 10px; }"
        "QTabWidget::pane { border: 1px solid #30363D; background-color: #161B22; border-radius: 6px; top: -1px; }"
        "QTabBar::tab { background-color: #21262D; color: #8B949E; border: 1px solid #30363D; border-bottom: none; border-top-left-radius: 4px; border-top-right-radius: 4px; padding: 6px 14px; margin-right: 2px; }"
        "QTabBar::tab:selected { background-color: #161B22; color: #00E5FF; font-weight: bold; border-color: #30363D; border-bottom: 2px solid #00E5FF; }"
        "QTabBar::tab:hover:!selected { background-color: #30363D; color: #E6EDF3; }"
        "QLineEdit, QSpinBox { background-color: #0D1117; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 5px; }"
        "QLineEdit:focus, QSpinBox:focus { border: 1px solid #00E5FF; }"
        "QCheckBox { color: #E6EDF3; spacing: 8px; }"
        "QCheckBox::indicator { width: 16px; height: 16px; border: 1px solid #30363D; border-radius: 3px; background-color: #161B22; }"
        "QCheckBox::indicator:checked { background-color: #00E5FF; border-color: #00E5FF; }"
        "QProgressBar { background-color: #161B22; border: 1px solid #30363D; border-radius: 4px; text-align: center; color: #E6EDF3; font-weight: bold; }"
        "QProgressBar::chunk { background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #00A3BF, stop:1 #00E5FF); border-radius: 3px; }"
        "QPushButton { background-color: #21262D; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 6px 14px; font-weight: bold; }"
        "QPushButton:hover { background-color: #30363D; border-color: #00E5FF; }"
        "QPushButton:pressed { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnPause { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnPause:hover { background-color: #33EBFF; }"
        + DialogStyle::disabledButtons({"btnPause"})
    );

    auto *mainLayout = new QVBoxLayout(this);

    // Top overview section
    auto *infoGroup = new QGroupBox(tr("Download Progress"), this);
    auto *gridLayout = new QGridLayout(infoGroup);

    gridLayout->addWidget(new QLabel(tr("File name:")), 0, 0);
    m_lblFileName = new QLabel(m_filename);
    m_lblFileName->setStyleSheet("font-weight: bold; color: #00E5FF;");
    gridLayout->addWidget(m_lblFileName, 0, 1);

    gridLayout->addWidget(new QLabel(tr("Status:")), 1, 0);
    m_lblStatus = new QLabel(tr("Connecting..."));
    gridLayout->addWidget(m_lblStatus, 1, 1);

    gridLayout->addWidget(new QLabel(tr("File size:")), 2, 0);
    m_lblFileSize = new QLabel(tr("Calculating..."));
    gridLayout->addWidget(m_lblFileSize, 2, 1);

    gridLayout->addWidget(new QLabel(tr("Downloaded:")), 3, 0);
    m_lblDownloaded = new QLabel("0 B");
    gridLayout->addWidget(m_lblDownloaded, 3, 1);

    gridLayout->addWidget(new QLabel(tr("Transfer rate:")), 4, 0);
    m_lblTransferRate = new QLabel("0 B/s");
    m_lblTransferRate->setStyleSheet("font-weight: bold; color: #3FB950;");
    gridLayout->addWidget(m_lblTransferRate, 4, 1);

    gridLayout->addWidget(new QLabel(tr("Time left:")), 5, 0);
    m_lblTimeLeft = new QLabel("-");
    gridLayout->addWidget(m_lblTimeLeft, 5, 1);

    gridLayout->addWidget(new QLabel(tr("Connections:")), 6, 0);
    m_lblConnections = new QLabel(tr("0 active"));
    gridLayout->addWidget(m_lblConnections, 6, 1);

    mainLayout->addWidget(infoGroup);

    // Overall Progress Bar
    m_progressBar = new QProgressBar(this);
    m_progressBar->setRange(0, 1000);
    m_progressBar->setValue(0);
    m_progressBar->setTextVisible(true);
    m_progressBar->setFormat("%p%");
    mainLayout->addWidget(m_progressBar);

    // Tab Widget
    m_tabWidget = new QTabWidget(this);
    createConnectionsTab();
    createSpeedLimiterTab();
    createOnCompletionTab();
    mainLayout->addWidget(m_tabWidget);

    // Bottom Action Buttons
    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch();

    m_btnPauseResume = new QPushButton(tr("Pause"), this);
    m_btnPauseResume->setObjectName("btnPause");
    connect(m_btnPauseResume, &QPushButton::clicked, this, &DownloadStatusDialog::onPauseResumeClicked);
    btnLayout->addWidget(m_btnPauseResume);

    m_btnCancel = new QPushButton(tr("Cancel"), this);
    connect(m_btnCancel, &QPushButton::clicked, this, [this]() {
        if (m_completed) {
            emit openFolderRequested(m_finalPath);
            return;
        }
        emit cancelRequested(m_jobId);
        reject();
    });
    btnLayout->addWidget(m_btnCancel);

    m_btnHide = new QPushButton(tr("Hide"), this);
    connect(m_btnHide, &QPushButton::clicked, this, &QDialog::hide);
    btnLayout->addWidget(m_btnHide);

    mainLayout->addLayout(btnLayout);
}

void DownloadStatusDialog::createConnectionsTab()
{
    auto *tab = new QWidget();
    auto *layout = new QVBoxLayout(tab);

    m_visualizer = new SegmentVisualizerWidget(tab);
    layout->addWidget(m_visualizer);

    m_tabWidget->addTab(tab, tr("Connections"));
}

void DownloadStatusDialog::createSpeedLimiterTab()
{
    auto *tab = new QWidget();
    auto *layout = new QVBoxLayout(tab);

    auto *group = new QGroupBox(tr("Per-Job Speed Limiter"), tab);
    auto *fLayout = new QFormLayout(group);

    m_chkSpeedLimit = new QCheckBox(tr("Enable speed limit for this download"), group);
    connect(m_chkSpeedLimit, &QCheckBox::toggled, this, &DownloadStatusDialog::onSpeedLimitToggled);
    fLayout->addRow(m_chkSpeedLimit);

    m_spinSpeedLimit = new QSpinBox(group);
    m_spinSpeedLimit->setRange(10, 10000000);
    m_spinSpeedLimit->setValue(512);
    m_spinSpeedLimit->setSingleStep(50);
    m_spinSpeedLimit->setSuffix(tr(" KB/s"));
    m_spinSpeedLimit->setEnabled(false);
    connect(m_spinSpeedLimit, QOverload<int>::of(&QSpinBox::valueChanged), this, &DownloadStatusDialog::onSpeedLimitValueChanged);
    fLayout->addRow(tr("Maximum download rate:"), m_spinSpeedLimit);

    auto *lblNote = new QLabel(tr("Throttles transfer bandwidth specifically for this file across all its TCP connections."), group);
    lblNote->setWordWrap(true);
    lblNote->setStyleSheet("color: #8B949E; font-size: 11px;");
    fLayout->addRow(lblNote);

    layout->addWidget(group);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("Speed Limiter"));
}

void DownloadStatusDialog::createOnCompletionTab()
{
    auto *tab = new QWidget();
    auto *layout = new QVBoxLayout(tab);

    auto *group = new QGroupBox(tr("Post-Download Actions"), tab);
    auto *vLayout = new QVBoxLayout(group);

    m_chkOpenFileOnDone = new QCheckBox(tr("Open file when completed"), group);
    m_chkOpenFolderOnDone = new QCheckBox(tr("Open containing folder when completed"), group);
    m_chkTurnOffComputer = new QCheckBox(tr("Turn off computer when done"), group);
    m_chkTurnOffComputer->setObjectName("chkTurnOffComputer");
    m_chkTurnOffComputer->setEnabled(true);

    vLayout->addWidget(m_chkOpenFileOnDone);
    vLayout->addWidget(m_chkOpenFolderOnDone);
    vLayout->addWidget(m_chkTurnOffComputer);
    vLayout->addStretch(1);

    layout->addWidget(group);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("On Completion"));
}

void DownloadStatusDialog::onSpeedLimitToggled(bool enabled)
{
    m_spinSpeedLimit->setEnabled(enabled);
    applySpeedLimit();
}

void DownloadStatusDialog::onSpeedLimitValueChanged(int value)
{
    Q_UNUSED(value);
    if (m_chkSpeedLimit->isChecked()) {
        applySpeedLimit();
    }
}

void DownloadStatusDialog::applySpeedLimit()
{
    if (!m_engineHandle) return;
    uint64_t limit = m_chkSpeedLimit->isChecked() ? static_cast<uint64_t>(m_spinSpeedLimit->value()) : 0;
    df_set_job_speed_limit(m_engineHandle, m_jobId.toUtf8().constData(), limit);
}

void DownloadStatusDialog::setGlobalCompletionActions(bool openFile, bool openFolder)
{
    const QString why = tr("Enabled for every download in Options > Downloads");
    if (openFile) {
        m_chkOpenFileOnDone->setChecked(true);
        m_chkOpenFileOnDone->setEnabled(false);
        m_chkOpenFileOnDone->setToolTip(why);
    }
    if (openFolder) {
        m_chkOpenFolderOnDone->setChecked(true);
        m_chkOpenFolderOnDone->setEnabled(false);
        m_chkOpenFolderOnDone->setToolTip(why);
    }
}

bool DownloadStatusDialog::openFileOnComplete() const
{
    return m_chkOpenFileOnDone && m_chkOpenFileOnDone->isChecked();
}

bool DownloadStatusDialog::openFolderOnComplete() const
{
    return m_chkOpenFolderOnDone && m_chkOpenFolderOnDone->isChecked();
}

bool DownloadStatusDialog::turnOffComputerOnComplete() const
{
    return m_chkTurnOffComputer && m_chkTurnOffComputer->isChecked();
}

void DownloadStatusDialog::onPauseResumeClicked()
{
    if (m_completed) {
        emit openFileRequested(m_finalPath);
        return;
    }
    if (m_isPaused) {
        emit resumeRequested(m_jobId);
        m_btnPauseResume->setText(tr("Pause"));
        m_isPaused = false;
    } else {
        emit pauseRequested(m_jobId);
        m_btnPauseResume->setText(tr("Resume"));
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
    // Update labels
    m_lblFileSize->setText(formatBytes(totalBytes));
    m_lblDownloaded->setText(QString("%1 (%2%)").arg(formatBytes(downloadedBytes)).arg(percent, 0, 'f', 1));
    m_lblTransferRate->setText(formatSpeed(speedBytesPerSec, status));
    m_lblConnections->setText(QString(tr("%1 active")).arg(activeConnections));

    // Progress Bar (0 to 1000 scale for smooth 0.1% resolution)
    m_progressBar->setValue(static_cast<int>(percent * 10));

    // Calculate time left
    if (speedBytesPerSec > 0 && totalBytes > downloadedBytes) {
        uint64_t remainingBytes = totalBytes - downloadedBytes;
        uint64_t secondsLeft = remainingBytes / speedBytesPerSec;
        uint64_t hours = secondsLeft / 3600;
        uint64_t minutes = (secondsLeft % 3600) / 60;
        uint64_t seconds = secondsLeft % 60;
        m_lblTimeLeft->setText(QString("%1:%2:%3")
            .arg(hours, 2, 10, QChar('0'))
            .arg(minutes, 2, 10, QChar('0'))
            .arg(seconds, 2, 10, QChar('0')));
    } else {
        m_lblTimeLeft->setText(status == 5 /* DF_STATUS_COMPLETE */ ? "00:00:00" : "-");
    }

    // Status label mapping
    switch (status) {
        case 0:
            m_lblStatus->setText(tr("Queued"));
            break;
        case 1:
            m_lblStatus->setText(tr("Probing remote server..."));
            break;
        case 2:
            if (m_completed) {
                m_completed = false;
                m_btnCancel->setText(tr("Cancel"));
                m_btnHide->setText(tr("Hide"));
                m_btnPauseResume->setEnabled(true);
            }
            m_lblStatus->setText(tr("Downloading..."));
            m_btnPauseResume->setText(tr("Pause"));
            m_isPaused = false;
            break;
        case 3:
            m_lblStatus->setText(tr("Paused"));
            m_btnPauseResume->setText(tr("Resume"));
            m_isPaused = true;
            break;
        case 4:
            m_lblStatus->setText(tr("Assembling segments..."));
            break;
        case 5:
            m_lblStatus->setText(tr("Complete"));
            m_lblTransferRate->setText("-");
            m_completed = true;
            m_btnPauseResume->setText(tr("Open"));
            m_btnPauseResume->setEnabled(true);
            m_btnCancel->setText(tr("Open folder"));
            m_btnHide->setText(tr("Close"));
            break;
        case 6:
            m_lblStatus->setText(tr("Error encountered"));
            m_lblTransferRate->setText("-");
            m_btnPauseResume->setText(tr("Resume"));
            m_isPaused = true;
            break;
        case 7:
            m_lblStatus->setText(tr("Stopped"));
            m_lblTransferRate->setText("-");
            m_btnPauseResume->setText(tr("Resume"));
            m_isPaused = true;
            break;
        default:
            m_lblStatus->setText(tr("Unknown"));
            break;
    }

    // Update Connection Segment Visualizer
    if (m_visualizer) {
        m_visualizer->updateSegments(totalBytes, segments);
    }
}

QString DownloadStatusDialog::formatBytes(uint64_t bytes) const
{
    if (bytes == 0) return "0 B";
    const double k = 1024.0;
    const double m = k * 1024.0;
    const double g = m * 1024.0;

    if (bytes >= g) return QString("%1 GB").arg(bytes / g, 0, 'f', 2);
    if (bytes >= m) return QString("%1 MB").arg(bytes / m, 0, 'f', 2);
    if (bytes >= k) return QString("%1 KB").arg(bytes / k, 0, 'f', 2);
    return QString("%1 B").arg(bytes);
}

QString DownloadStatusDialog::formatSpeed(uint64_t bytesPerSec, int status) const
{
    if (status != 2 /* DF_STATUS_DOWNLOADING */) {
        return "-";
    }
    const double k = 1024.0;
    const double m = k * 1024.0;

    if (bytesPerSec >= m) return QString("%1 MB/s").arg(bytesPerSec / m, 0, 'f', 2);
    if (bytesPerSec >= k) return QString("%1 KB/s").arg(bytesPerSec / k, 0, 'f', 2);
    return QString("%1 B/s").arg(bytesPerSec);
}

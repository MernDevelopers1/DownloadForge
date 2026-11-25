#include "DownloadStatusDialog.h"
#include "AppTheme.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QDateTime>
#include <QFileInfo>
#include <QFrame>
#include <QStyle>
#include <QUrl>
#include <cmath>

DownloadStatusDialog::DownloadStatusDialog(
    df_engine_handle_t engineHandle,
    const QString& jobId,
    const QString& filename,
    QWidget *parent
)
    : QDialog(parent), m_engineHandle(engineHandle), m_jobId(jobId), m_filename(filename)
{
    setWindowTitle(QString("%1 - Download status").arg(filename));
    resize(560, 640);
    setupUi();
}

namespace {

QLabel* caps(const QString& text, QWidget* parent)
{
    auto* l = new QLabel(text, parent);
    l->setProperty("dfCaps", true);
    return l;
}

// A card from the board: a caps label over a value.
QFrame* card(const QString& caption, QLabel*& value, const char* valueName, QWidget* parent)
{
    auto* f = new QFrame(parent);
    f->setProperty("dfCard", true);
    auto* l = new QVBoxLayout(f);
    l->setContentsMargins(12, 12, 12, 12);
    l->setSpacing(4);
    l->addWidget(caps(caption, f));
    value = new QLabel(QStringLiteral("-"), f);
    value->setObjectName(QLatin1String(valueName));
    value->setProperty("dfValue", true);
    l->addWidget(value);
    return f;
}

} // namespace

void DownloadStatusDialog::setupUi()
{
    auto *mainLayout = new QVBoxLayout(this);
    mainLayout->setContentsMargins(0, 0, 0, 0);
    mainLayout->setSpacing(0);
    mainLayout->addWidget(createHeader());
    mainLayout->addWidget(createBody(), 1);
    mainLayout->addWidget(createFooter());
}

QWidget* DownloadStatusDialog::createHeader()
{
    auto* header = new QFrame(this);
    header->setProperty("dfHeader", true);
    auto* row = new QHBoxLayout(header);
    row->setContentsMargins(22, 20, 22, 20);
    row->setSpacing(14);

    const QString ext = QFileInfo(m_filename).suffix().toUpper();
    m_lblFileType = new QLabel(ext.isEmpty() ? QStringLiteral("FILE") : ext.left(4), header);
    m_lblFileType->setObjectName("lblFileType");
    m_lblFileType->setProperty("dfBadge", true);
    m_lblFileType->setAlignment(Qt::AlignCenter);
    m_lblFileType->setFixedSize(48, 48);
    row->addWidget(m_lblFileType);

    auto* names = new QVBoxLayout();
    names->setSpacing(2);
    m_lblFileName = new QLabel(m_filename, header);
    m_lblFileName->setObjectName("lblFileName");
    m_lblFileName->setProperty("dfTitle", true);
    m_lblFileName->setTextInteractionFlags(Qt::TextSelectableByMouse);
    m_lblFileName->setMinimumWidth(1); // long names elide by clipping instead of widening the dialog
    names->addWidget(m_lblFileName);
    m_lblHost = new QLabel(header);
    m_lblHost->setObjectName("lblHost");
    m_lblHost->setProperty("dfCaps", true);
    m_lblHost->setVisible(false);
    names->addWidget(m_lblHost);
    row->addLayout(names, 1);
    return header;
}

QWidget* DownloadStatusDialog::createBody()
{
    auto* body = new QWidget(this);
    auto* col = new QVBoxLayout(body);
    col->setContentsMargins(22, 22, 22, 16);
    col->setSpacing(16);

    // 62% ... 12.4 MB/s / 00:12 LEFT
    auto* readout = new QHBoxLayout();
    readout->setSpacing(4);
    m_lblPercent = new QLabel(QStringLiteral("0"), body);
    m_lblPercent->setObjectName("lblPercent");
    m_lblPercent->setProperty("dfHero", true);
    readout->addWidget(m_lblPercent, 0, Qt::AlignBottom);
    auto* unit = new QLabel(QStringLiteral("%"), body);
    unit->setProperty("dfHeroUnit", true);
    readout->addWidget(unit, 0, Qt::AlignBottom);
    readout->addStretch(1);
    auto* rate = new QVBoxLayout();
    rate->setSpacing(2);
    m_lblTransferRate = new QLabel(QStringLiteral("-"), body);
    m_lblTransferRate->setObjectName("lblTransferRate");
    setThemeRole(m_lblTransferRate, "accent");
    m_lblTransferRate->setProperty("dfValue", true);
    m_lblTransferRate->setStyleSheet(QStringLiteral("font-size: 22px;"));
    m_lblTransferRate->setAlignment(Qt::AlignRight);
    rate->addWidget(m_lblTransferRate);
    m_lblTimeLeft = caps(QStringLiteral("--:-- LEFT"), body);
    m_lblTimeLeft->setObjectName("lblTimeLeft");
    m_lblTimeLeft->setAlignment(Qt::AlignRight);
    rate->addWidget(m_lblTimeLeft);
    readout->addLayout(rate);
    col->addLayout(readout);

    // One bar per connection.
    auto* conns = new QVBoxLayout();
    conns->setSpacing(8);
    m_lblConnections = caps(tr("CONNECTING"), body);
    m_lblConnections->setObjectName("lblConnectionsCaption");
    conns->addWidget(m_lblConnections);
    m_bars = new ConnectionBarsWidget(body);
    conns->addWidget(m_bars);
    col->addLayout(conns);

    // Downloaded | Total | Status
    auto* cards = new QHBoxLayout();
    cards->setSpacing(12);
    cards->addWidget(card(tr("DOWNLOADED"), m_lblDownloaded, "valDownloaded", body), 1);
    cards->addWidget(card(tr("TOTAL"), m_lblFileSize, "valTotal", body), 1);
    cards->addWidget(card(tr("STATUS"), m_lblStatus, "valStatus", body), 1);
    m_lblStatus->setText(tr("Connecting"));
    col->addLayout(cards);

    // Live speed.
    auto* live = new QVBoxLayout();
    live->setSpacing(6);
    live->addWidget(caps(tr("LIVE SPEED, LAST 60 SECONDS"), body));
    m_chart = new SpeedChartWidget(body);
    live->addWidget(m_chart);
    col->addLayout(live);

    // Limit this download to [N] KB/s
    auto* limitRow = new QHBoxLayout();
    limitRow->setSpacing(10);
    m_chkSpeedLimit = new QCheckBox(tr("Limit this download to"), body);
    m_chkSpeedLimit->setObjectName("chkSpeedLimit");
    m_chkSpeedLimit->setToolTip(tr("Throttles this file across all its connections."));
    connect(m_chkSpeedLimit, &QCheckBox::toggled, this, &DownloadStatusDialog::onSpeedLimitToggled);
    limitRow->addWidget(m_chkSpeedLimit);
    m_spinSpeedLimit = new QSpinBox(body);
    m_spinSpeedLimit->setObjectName("spinSpeedLimit");
    m_spinSpeedLimit->setRange(10, 10000000);
    m_spinSpeedLimit->setValue(2048);
    m_spinSpeedLimit->setSingleStep(256);
    m_spinSpeedLimit->setSuffix(tr(" KB/s"));
    m_spinSpeedLimit->setEnabled(false);
    m_spinSpeedLimit->setAccessibleName(tr("Speed limit for this download"));
    connect(m_spinSpeedLimit, QOverload<int>::of(&QSpinBox::valueChanged), this, &DownloadStatusDialog::onSpeedLimitValueChanged);
    limitRow->addWidget(m_spinSpeedLimit);
    limitRow->addStretch(1);
    col->addLayout(limitRow);

    // When done: open file / open folder / turn off computer.
    auto* doneRow = new QHBoxLayout();
    doneRow->setSpacing(14);
    doneRow->addWidget(caps(tr("WHEN DONE"), body));
    m_chkOpenFileOnDone = new QCheckBox(tr("Open file"), body);
    m_chkOpenFileOnDone->setObjectName("chkOpenFileOnDone");
    m_chkOpenFolderOnDone = new QCheckBox(tr("Open folder"), body);
    m_chkOpenFolderOnDone->setObjectName("chkOpenFolderOnDone");
    m_chkTurnOffComputer = new QCheckBox(tr("Turn off computer"), body);
    m_chkTurnOffComputer->setObjectName("chkTurnOffComputer");
    doneRow->addWidget(m_chkOpenFileOnDone);
    doneRow->addWidget(m_chkOpenFolderOnDone);
    doneRow->addWidget(m_chkTurnOffComputer);
    doneRow->addStretch(1);
    col->addLayout(doneRow);
    col->addStretch(1);
    return body;
}

QWidget* DownloadStatusDialog::createFooter()
{
    auto* footer = new QFrame(this);
    footer->setProperty("dfFooter", true);
    auto* row = new QHBoxLayout(footer);
    row->setContentsMargins(22, 16, 22, 16);
    row->setSpacing(10);

    m_btnHide = new QPushButton(tr("Hide"), footer);
    m_btnHide->setObjectName("btnHide");
    connect(m_btnHide, &QPushButton::clicked, this, &QDialog::hide);
    row->addWidget(m_btnHide);
    row->addStretch(1);

    m_btnCancel = new QPushButton(tr("Cancel"), footer);
    m_btnCancel->setObjectName("btnCancel");
    setCancelIsDanger(true);
    connect(m_btnCancel, &QPushButton::clicked, this, [this]() {
        if (m_completed) {
            emit openFolderRequested(m_finalPath);
            return;
        }
        emit cancelRequested(m_jobId);
        reject();
    });
    row->addWidget(m_btnCancel);

    m_btnPauseResume = new QPushButton(tr("Pause"), footer);
    m_btnPauseResume->setObjectName("btnPause");
    m_btnPauseResume->setProperty("accent", true); // the dialog's main action (P13-3)
    m_btnPauseResume->setDefault(true);
    connect(m_btnPauseResume, &QPushButton::clicked, this, &DownloadStatusDialog::onPauseResumeClicked);
    row->addWidget(m_btnPauseResume);
    return footer;
}

void DownloadStatusDialog::setCancelIsDanger(bool danger)
{
    m_btnCancel->setProperty("danger", danger);
    m_btnCancel->style()->unpolish(m_btnCancel);
    m_btnCancel->style()->polish(m_btnCancel);
}

void DownloadStatusDialog::setSourceUrl(const QString& url)
{
    const QString host = QUrl(url).host();
    m_lblHost->setText(host);
    m_lblHost->setVisible(!host.isEmpty());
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
    m_lblPercent->setText(QString::number(qBound(0, static_cast<int>(std::lround(percent)), 100)));
    m_lblFileSize->setText(totalBytes ? formatBytes(totalBytes) : tr("Unknown"));
    m_lblDownloaded->setText(formatBytes(downloadedBytes));
    m_lblTransferRate->setText(formatSpeed(speedBytesPerSec, status));
    const int conns = segments.empty() ? static_cast<int>(activeConnections) : static_cast<int>(segments.size());
    m_lblConnections->setText(conns == 1 ? tr("1 CONNECTION") : tr("%1 CONNECTIONS, ONE SEGMENT EACH").arg(conns));
    if (status == 2) m_chart->addSample(QDateTime::currentMSecsSinceEpoch(), speedBytesPerSec);

    // Time left: mm:ss, or h:mm:ss past an hour.
    if (status == 5 /* DF_STATUS_COMPLETE */) {
        m_lblTimeLeft->setText(tr("DONE"));
    } else if (speedBytesPerSec > 0 && totalBytes > downloadedBytes) {
        const uint64_t secs = (totalBytes - downloadedBytes) / speedBytesPerSec;
        const QString t = secs >= 3600
            ? QStringLiteral("%1:%2:%3").arg(secs / 3600).arg((secs % 3600) / 60, 2, 10, QChar('0')).arg(secs % 60, 2, 10, QChar('0'))
            : QStringLiteral("%1:%2").arg(secs / 60, 2, 10, QChar('0')).arg(secs % 60, 2, 10, QChar('0'));
        m_lblTimeLeft->setText(tr("%1 LEFT").arg(t));
    } else {
        m_lblTimeLeft->setText(tr("--:-- LEFT"));
    }

    const char* role = "";
    switch (status) {
        case 0:
            m_lblStatus->setText(tr("Queued"));
            break;
        case 1:
            m_lblStatus->setText(tr("Connecting"));
            break;
        case 2:
            if (m_completed) {
                m_completed = false;
                m_btnCancel->setText(tr("Cancel"));
                setCancelIsDanger(true);
                m_btnHide->setText(tr("Hide"));
                m_btnPauseResume->setEnabled(true);
            }
            m_lblStatus->setText(tr("Downloading"));
            m_btnPauseResume->setText(tr("Pause"));
            m_isPaused = false;
            break;
        case 3:
            m_lblStatus->setText(tr("Paused"));
            role = "warning";
            m_btnPauseResume->setText(tr("Resume"));
            m_isPaused = true;
            break;
        case 4:
            m_lblStatus->setText(tr("Assembling"));
            break;
        case 5:
            m_lblStatus->setText(tr("Complete"));
            role = "success";
            m_completed = true;
            m_btnPauseResume->setText(tr("Open"));
            m_btnPauseResume->setEnabled(true);
            m_btnCancel->setText(tr("Open folder"));
            setCancelIsDanger(false);
            m_btnHide->setText(tr("Close"));
            break;
        case 6:
            m_lblStatus->setText(tr("Error"));
            role = "danger";
            m_btnPauseResume->setText(tr("Resume"));
            m_isPaused = true;
            break;
        case 7:
            m_lblStatus->setText(tr("Stopped"));
            role = "danger";
            m_btnPauseResume->setText(tr("Resume"));
            m_isPaused = true;
            break;
        default:
            m_lblStatus->setText(tr("Unknown"));
            break;
    }
    if (m_lblStatus->property("dfRole").toString() != QLatin1String(role)) setThemeRole(m_lblStatus, role);

    m_bars->updateSegments(totalBytes, segments);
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


#include "SchedulerDialog.h"

// In MERN terms:
// QVBoxLayout = <div style={{ display: 'flex', flexDirection: 'column' }} />
// QHBoxLayout = <div style={{ display: 'flex', flexDirection: 'row' }} />
// QGridLayout = <div style={{ display: 'grid' }} />
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QGroupBox>
#include <QMessageBox>
#include <QTime>

SchedulerDialog::SchedulerDialog(df_engine_handle_t engineHandle, QWidget *parent)
    : QDialog(parent), m_engineHandle(engineHandle)
{
    // In React terms: Setting modal window title and initial width/height
    setWindowTitle("Scheduler - DownloadForge");
    resize(580, 440);
    setupUi();
    reloadQueues();
}

void SchedulerDialog::setupUi()
{
    // Main vertical layout (flex column)
    auto *mainLayout = new QVBoxLayout(this);

    // Queue Selector Row (like a dropdown `<select><option>Main queue</option></select>`)
    auto *queueRow = new QHBoxLayout();
    queueRow->addWidget(new QLabel("Select Queue:"));
    m_comboQueues = new QComboBox(this);
    m_comboQueues->setObjectName("comboQueues");
    connect(m_comboQueues, &QComboBox::currentTextChanged, this, &SchedulerDialog::onQueueSelectionChanged);
    queueRow->addWidget(m_comboQueues, 1);
    mainLayout->addLayout(queueRow);

    m_lblQueueStatus = new QLabel(this);
    m_lblQueueStatus->setObjectName("lblQueueStatus");
    m_lblQueueStatus->setStyleSheet("color: #8B949E; font-size: 11px;");
    mainLayout->addWidget(m_lblQueueStatus);

    // Tab Widget (like a React Tabs component `<Tabs><Tab title="Schedule">...</Tab></Tabs>`)
    m_tabWidget = new QTabWidget(this);

    // -------------------------------------------------------------
    // Tab 1: Schedule Configuration
    // -------------------------------------------------------------
    auto *tabSchedule = new QWidget(this);
    auto *scheduleLayout = new QVBoxLayout(tabSchedule);

    auto *timeGroup = new QGroupBox("Time schedule", tabSchedule);
    auto *timeGrid = new QGridLayout(timeGroup);

    // Start At: Checkbox + Time input (e.g. 02:00)
    m_chkStartAt = new QCheckBox("Start download at:", this);
    m_timeStartAt = new QTimeEdit(QTime(2, 0), this);
    m_timeStartAt->setDisplayFormat("HH:mm");
    timeGrid->addWidget(m_chkStartAt, 0, 0);
    timeGrid->addWidget(m_timeStartAt, 0, 1);

    // Stop At: Checkbox + Time input (e.g. 06:00)
    m_chkStopAt = new QCheckBox("Stop download at:", this);
    m_timeStopAt = new QTimeEdit(QTime(6, 0), this);
    m_timeStopAt->setDisplayFormat("HH:mm");
    timeGrid->addWidget(m_chkStopAt, 1, 0);
    timeGrid->addWidget(m_timeStopAt, 1, 1);

    scheduleLayout->addWidget(timeGroup);

    // Concurrency Limit (like setting `workerConcurrency = 2` in Node.js)
    auto *concurrencyGroup = new QGroupBox("Concurrency throttle", tabSchedule);
    auto *concurrencyLayout = new QHBoxLayout(concurrencyGroup);
    concurrencyLayout->addWidget(new QLabel("Download files simultaneously:"));
    m_spinSimultaneous = new QSpinBox(this);
    m_spinSimultaneous->setRange(1, 32);
    m_spinSimultaneous->setValue(1);
    concurrencyLayout->addWidget(m_spinSimultaneous);
    concurrencyLayout->addStretch();
    scheduleLayout->addWidget(concurrencyGroup);

    scheduleLayout->addStretch();
    m_tabWidget->addTab(tabSchedule, "Schedule");

    // -------------------------------------------------------------
    // Tab 2: Post-completion Power Actions (Shutdown, Sleep, Exit)
    // -------------------------------------------------------------
    auto *tabPower = new QWidget(this);
    auto *powerLayout = new QVBoxLayout(tabPower);

    auto *actionsGroup = new QGroupBox("Actions when complete", tabPower);
    auto *actionsVBox = new QVBoxLayout(actionsGroup);

    m_chkShutdown = new QCheckBox("Turn off computer when done", this);
    m_chkSleep = new QCheckBox("Put computer to sleep when done", this);
    m_chkExitApp = new QCheckBox("Exit DownloadForge when done", this);

    // Ensure only one power action is selected at a time (like radio buttons)
    connect(m_chkShutdown, &QCheckBox::toggled, this, [this](bool checked) {
        if (checked) {
            m_chkSleep->setChecked(false);
            m_chkExitApp->setChecked(false);
        }
    });
    connect(m_chkSleep, &QCheckBox::toggled, this, [this](bool checked) {
        if (checked) {
            m_chkShutdown->setChecked(false);
            m_chkExitApp->setChecked(false);
        }
    });
    connect(m_chkExitApp, &QCheckBox::toggled, this, [this](bool checked) {
        if (checked) {
            m_chkShutdown->setChecked(false);
            m_chkSleep->setChecked(false);
        }
    });

    actionsVBox->addWidget(m_chkShutdown);
    actionsVBox->addWidget(m_chkSleep);
    actionsVBox->addWidget(m_chkExitApp);
    powerLayout->addWidget(actionsGroup);
    powerLayout->addStretch();

    m_tabWidget->addTab(tabPower, "Completion Actions");
    mainLayout->addWidget(m_tabWidget);

    // -------------------------------------------------------------
    // Bottom Action Buttons (Apply, Start Now, Stop, Close)
    // -------------------------------------------------------------
    auto *btnRow = new QHBoxLayout();

    m_btnStartNow = new QPushButton("Start Now", this);
    connect(m_btnStartNow, &QPushButton::clicked, this, &SchedulerDialog::onStartNowClicked);
    btnRow->addWidget(m_btnStartNow);

    m_btnStop = new QPushButton("Stop", this);
    connect(m_btnStop, &QPushButton::clicked, this, &SchedulerDialog::onStopClicked);
    btnRow->addWidget(m_btnStop);

    btnRow->addStretch();

    m_btnApply = new QPushButton("Apply", this);
    m_btnApply->setDefault(true);
    connect(m_btnApply, &QPushButton::clicked, this, &SchedulerDialog::onApplyClicked);
    btnRow->addWidget(m_btnApply);

    m_btnClose = new QPushButton("Close", this);
    connect(m_btnClose, &QPushButton::clicked, this, &QDialog::accept);
    btnRow->addWidget(m_btnClose);

    mainLayout->addLayout(btnRow);
}

void SchedulerDialog::reloadQueues()
{
    const QString current = m_comboQueues->currentText();
    m_comboQueues->blockSignals(true);
    m_comboQueues->clear();
    m_comboQueues->addItem("Main download queue");
    m_comboQueues->addItem("Synchronization queue");

    if (m_engineHandle) {
        df_queue_info_t* qlist = nullptr;
        uint32_t count = 0;
        if (df_queue_list(m_engineHandle, &qlist, &count) == DF_OK && qlist) {
            for (uint32_t i = 0; i < count; ++i) {
                QString name = QString::fromUtf8(qlist[i].name);
                if (m_comboQueues->findText(name) < 0) {
                    m_comboQueues->addItem(name);
                }
            }
            df_queue_list_free(qlist, count);
        }
    }
    int idx = m_comboQueues->findText(current);
    if (idx >= 0) m_comboQueues->setCurrentIndex(idx);
    else m_comboQueues->setCurrentIndex(0);
    m_comboQueues->blockSignals(false);
    onQueueSelectionChanged(m_comboQueues->currentText());
}

void SchedulerDialog::onQueueSelectionChanged(const QString& queueName)
{
    if (queueName.isEmpty() || !m_engineHandle) return;
    df_queue_info_t* qlist = nullptr;
    uint32_t count = 0;
    if (df_queue_list(m_engineHandle, &qlist, &count) == DF_OK && qlist) {
        for (uint32_t i = 0; i < count; ++i) {
            if (QString::fromUtf8(qlist[i].name) == queueName) {
                const auto& info = qlist[i];
                m_spinSimultaneous->setValue(info.max_simultaneous > 0 ? info.max_simultaneous : 1);
                if (info.start_time_secs > 0) {
                    m_chkStartAt->setChecked(true);
                    uint32_t s = info.start_time_secs % 86400;
                    m_timeStartAt->setTime(QTime(s / 3600, (s % 3600) / 60));
                } else {
                    m_chkStartAt->setChecked(false);
                }
                if (info.stop_time_secs > 0) {
                    m_chkStopAt->setChecked(true);
                    uint32_t s = info.stop_time_secs % 86400;
                    m_timeStopAt->setTime(QTime(s / 3600, (s % 3600) / 60));
                } else {
                    m_chkStopAt->setChecked(false);
                }
                m_chkShutdown->setChecked(info.power_action == DF_POWER_SHUTDOWN);
                m_chkSleep->setChecked(info.power_action == DF_POWER_SLEEP);
                m_chkExitApp->setChecked(info.power_action == DF_POWER_EXIT_APP);

                QString statusText = tr("Status: %1 • Queued: %2 • Active: %3 • Completed: %4")
                    .arg(info.is_running ? tr("Running") : tr("Idle"))
                    .arg(info.queued_count)
                    .arg(info.active_count)
                    .arg(info.completed_count);
                if (m_lblQueueStatus) m_lblQueueStatus->setText(statusText);
                break;
            }
        }
        df_queue_list_free(qlist, count);
    }
}

void SchedulerDialog::onApplyClicked()
{
    QString queue = m_comboQueues->currentText();
    uint32_t concurrency = static_cast<uint32_t>(m_spinSimultaneous->value());

    if (m_engineHandle) {
        df_queue_create(m_engineHandle, queue.toUtf8().constData(), concurrency);

        uint64_t startSec = 0;
        if (m_chkStartAt->isChecked()) {
            QTime t = m_timeStartAt->time();
            startSec = t.hour() * 3600 + t.minute() * 60;
        }

        uint32_t stopSec = 0;
        if (m_chkStopAt->isChecked()) {
            QTime t = m_timeStopAt->time();
            stopSec = t.hour() * 3600 + t.minute() * 60;
        }

        int32_t action = DF_POWER_NONE;
        if (m_chkShutdown->isChecked()) action = DF_POWER_SHUTDOWN;
        else if (m_chkSleep->isChecked()) action = DF_POWER_SLEEP;
        else if (m_chkExitApp->isChecked()) action = DF_POWER_EXIT_APP;

        int schedType = 0; // Manual
        if (startSec > 0 || stopSec > 0) schedType = 2; // Daily

        df_queue_configure_full(
            m_engineHandle,
            queue.toUtf8().constData(),
            schedType,
            startSec,
            stopSec,
            127,
            concurrency,
            0,
            action
        );

        onQueueSelectionChanged(queue);
    }
}

void SchedulerDialog::onStartNowClicked()
{
    QString queue = m_comboQueues->currentText();
    if (m_engineHandle) {
        df_queue_start(m_engineHandle, queue.toUtf8().constData());
        emit queueStarted(queue);
        QMessageBox::information(this, "Queue Started", QString("Processing queue '%1'").arg(queue));
    }
}

void SchedulerDialog::onStopClicked()
{
    QString queue = m_comboQueues->currentText();
    if (m_engineHandle) {
        df_queue_stop(m_engineHandle, queue.toUtf8().constData());
        emit queueStopped(queue);
        QMessageBox::information(this, "Queue Stopped", QString("Queue '%1' paused").arg(queue));
    }
}

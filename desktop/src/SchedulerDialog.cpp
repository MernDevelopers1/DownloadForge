#include "SchedulerDialog.h"
#include "AppTheme.h"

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
    setThemeRole(m_lblQueueStatus, "muted");
    m_lblQueueStatus->setStyleSheet(QStringLiteral("font-size: 11px;"));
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
    m_chkStartAt->setObjectName("chkStartAt");
    m_timeStartAt->setObjectName("timeStartAt");
    m_chkStopAt->setObjectName("chkStopAt");
    m_timeStopAt->setObjectName("timeStopAt");

    // Times are local; the engine is told the UTC offset (MainWindow). A stop time earlier than
    // the start time runs past midnight and belongs to the day it starts on.
    auto *daysRow = new QHBoxLayout();
    const char* dayNames[7] = {"Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"};
    for (int d = 0; d < 7; ++d) {
        m_chkDays[d] = new QCheckBox(tr(dayNames[d]), this);
        m_chkDays[d]->setObjectName(QString("chkDay%1").arg(d));
        m_chkDays[d]->setChecked(true);
        daysRow->addWidget(m_chkDays[d]);
    }
    timeGrid->addWidget(new QLabel(tr("On days:"), this), 2, 0);
    timeGrid->addLayout(daysRow, 2, 1);

    scheduleLayout->addWidget(timeGroup);

    // Concurrency Limit (like setting `workerConcurrency = 2` in Node.js)
    auto *concurrencyGroup = new QGroupBox("Concurrency throttle", tabSchedule);
    auto *concurrencyLayout = new QHBoxLayout(concurrencyGroup);
    concurrencyLayout->addWidget(new QLabel("Download files simultaneously:"));
    m_spinSimultaneous = new QSpinBox(this);
    m_spinSimultaneous->setRange(1, 32);
    m_spinSimultaneous->setValue(1);
    concurrencyLayout->addWidget(m_spinSimultaneous);
    m_spinSimultaneous->setObjectName("spinSimultaneous");
    concurrencyLayout->addWidget(new QLabel(tr("Retries for failed files:")));
    m_spinRetries = new QSpinBox(this);
    m_spinRetries->setObjectName("spinRetries");
    m_spinRetries->setRange(0, 10);
    concurrencyLayout->addWidget(m_spinRetries);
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
    m_chkHibernate = new QCheckBox("Hibernate computer when done", this);
    m_chkShutdown->setObjectName("chkShutdown");
    m_chkSleep->setObjectName("chkSleep");
    m_chkExitApp->setObjectName("chkExitApp");
    m_chkHibernate->setObjectName("chkHibernate");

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
            m_chkHibernate->setChecked(false);
        }
    });
    connect(m_chkHibernate, &QCheckBox::toggled, this, [this](bool checked) {
        if (checked) {
            m_chkShutdown->setChecked(false);
            m_chkSleep->setChecked(false);
            m_chkExitApp->setChecked(false);
        }
    });
    for (QCheckBox* other : {m_chkShutdown, m_chkSleep}) {
        connect(other, &QCheckBox::toggled, this, [this](bool checked) {
            if (checked) m_chkHibernate->setChecked(false);
        });
    }

    actionsVBox->addWidget(m_chkShutdown);
    actionsVBox->addWidget(m_chkSleep);
    actionsVBox->addWidget(m_chkExitApp);
    actionsVBox->addWidget(m_chkHibernate);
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

    m_btnApply->setProperty("accent", true); // the dialog's main action (P13-3)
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
                m_spinRetries->setValue(static_cast<int>(info.retry_count));
                for (int d = 0; d < 7; ++d) {
                    m_chkDays[d]->setChecked(info.schedule_type != DF_SCHEDULE_WEEKLY || (info.days_mask & (1u << d)));
                }
                if (info.start_time_secs != DF_TIME_NONE) {
                    m_chkStartAt->setChecked(true);
                    uint32_t s = info.start_time_secs % 86400;
                    m_timeStartAt->setTime(QTime(s / 3600, (s % 3600) / 60));
                } else {
                    m_chkStartAt->setChecked(false);
                }
                if (info.stop_time_secs != DF_TIME_NONE32) {
                    m_chkStopAt->setChecked(true);
                    uint32_t s = info.stop_time_secs % 86400;
                    m_timeStopAt->setTime(QTime(s / 3600, (s % 3600) / 60));
                } else {
                    m_chkStopAt->setChecked(false);
                }
                m_chkShutdown->setChecked(info.power_action == DF_POWER_SHUTDOWN);
                m_chkSleep->setChecked(info.power_action == DF_POWER_SLEEP);
                m_chkExitApp->setChecked(info.power_action == DF_POWER_EXIT_APP);
                m_chkHibernate->setChecked(info.power_action == DF_POWER_HIBERNATE);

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

        // 00:00 is a valid time; "not set" is DF_TIME_NONE.
        uint64_t startSec = DF_TIME_NONE;
        if (m_chkStartAt->isChecked()) {
            QTime t = m_timeStartAt->time();
            startSec = t.hour() * 3600 + t.minute() * 60;
        }

        uint32_t stopSec = DF_TIME_NONE32;
        if (m_chkStopAt->isChecked()) {
            QTime t = m_timeStopAt->time();
            stopSec = t.hour() * 3600 + t.minute() * 60;
        }
        uint32_t mask = 0;
        for (int d = 0; d < 7; ++d) {
            if (m_chkDays[d]->isChecked()) mask |= (1u << d);
        }

        int32_t action = DF_POWER_NONE;
        if (m_chkShutdown->isChecked()) action = DF_POWER_SHUTDOWN;
        else if (m_chkSleep->isChecked()) action = DF_POWER_SLEEP;
        else if (m_chkExitApp->isChecked()) action = DF_POWER_EXIT_APP;
        else if (m_chkHibernate->isChecked()) action = DF_POWER_HIBERNATE;

        // A stop time alone cannot open a window: without a start time the queue is manual.
        int schedType = DF_SCHEDULE_MANUAL;
        if (startSec != DF_TIME_NONE) {
            schedType = mask == 0x7F ? DF_SCHEDULE_DAILY : DF_SCHEDULE_WEEKLY;
        }

        df_queue_configure_full(
            m_engineHandle,
            queue.toUtf8().constData(),
            schedType,
            startSec,
            stopSec,
            mask == 0 ? 0x7F : mask,
            concurrency,
            static_cast<uint32_t>(m_spinRetries->value()),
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

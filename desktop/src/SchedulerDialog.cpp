#include "SchedulerDialog.h"
#include "AppTheme.h"
#include "DialogParts.h"

#include <QFrame>
#include <QHBoxLayout>
#include <QInputDialog>
#include <QTime>
#include <QToolButton>
#include <QVBoxLayout>

namespace {

const char* const kDefaultQueues[] = {"Main download queue", "Synchronization queue"};

// Repeat presets (board "Scheduler"); the day chips are the real setting.
constexpr uint32_t kEveryDay = 0x7F;
constexpr uint32_t kWeekdays = 0x3E; // Mon..Fri (bit 0 = Sunday)
constexpr uint32_t kWeekends = 0x41;

QString filesText(uint32_t n)
{
    return n == 1 ? QObject::tr("1 file") : QObject::tr("%1 files").arg(n);
}

// The second line of a queue row: "Off", "Daily · 02:00", "Weekdays · 02:00 · 4 files".
QString queueSummary(const df_queue_info_t& q)
{
    if (q.schedule_type == DF_SCHEDULE_MANUAL || q.start_time_secs == DF_TIME_NONE) {
        return q.queued_count > 0 ? QObject::tr("Off · %1").arg(filesText(q.queued_count)) : QObject::tr("Off");
    }
    QString when;
    const uint32_t mask = q.schedule_type == DF_SCHEDULE_WEEKLY ? (q.days_mask & kEveryDay) : kEveryDay;
    if (mask == kEveryDay) {
        when = QObject::tr("Daily");
    } else if (mask == kWeekdays) {
        when = QObject::tr("Weekdays");
    } else if (mask == kWeekends) {
        when = QObject::tr("Weekends");
    } else {
        static const char* const names[7] = {"Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"};
        QStringList on;
        for (int i = 1; i <= 7; ++i) // Monday first
            if (mask & (1u << (i % 7))) on << QObject::tr(names[i % 7]);
        when = on.join(QLatin1Char(' '));
    }
    const uint32_t s = uint32_t(q.start_time_secs % 86400);
    QString text = QStringLiteral("%1 · %2").arg(when, QTime(int(s / 3600), int((s % 3600) / 60)).toString(QStringLiteral("HH:mm")));
    if (q.queued_count > 0) text += QStringLiteral(" · ") + filesText(q.queued_count);
    return text;
}

} // namespace

SchedulerDialog::SchedulerDialog(df_engine_handle_t engineHandle, QWidget *parent)
    : QDialog(parent), m_engineHandle(engineHandle)
{
    setWindowTitle(tr("Scheduler - DownloadForge"));
    resize(700, 560);
    setupUi();
    reloadQueues();
}

void SchedulerDialog::setupUi()
{
    using namespace DialogParts;
    auto *outer = new QVBoxLayout(this);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(0);
    outer->addWidget(header(this, tr("Scheduler")));

    auto *body = new QHBoxLayout();
    body->setContentsMargins(0, 0, 0, 0);
    body->setSpacing(0);

    // Side list of queues on the deep background (board "Scheduler").
    auto *side = new QFrame(this);
    side->setObjectName(QStringLiteral("schedulerSide"));
    side->setProperty("dfSide", true);
    side->setFixedWidth(230);
    auto *sideCol = new QVBoxLayout(side);
    sideCol->setContentsMargins(12, 12, 12, 12);
    sideCol->setSpacing(6);
    m_listQueues = new QListWidget(side);
    m_listQueues->setObjectName(QStringLiteral("listQueues"));
    m_listQueues->setProperty("dfSideList", true);
    m_listQueues->setAccessibleName(tr("Queues")); // a buddy label does not name an item view
    m_listQueues->setItemDelegate(new TwoLineDelegate(false, m_listQueues));
    m_listQueues->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_listQueues->setMouseTracking(true);
    auto *lblQueues = caps(tr("&QUEUES"), m_listQueues, side);
    lblQueues->setContentsMargins(8, 4, 8, 4);
    sideCol->addWidget(lblQueues);
    sideCol->addWidget(m_listQueues, 1);
    m_btnNewQueue = new QPushButton(tr("New queue"), side);
    m_btnNewQueue->setObjectName(QStringLiteral("btnNewQueue"));
    m_btnNewQueue->setProperty("dfDashed", true);
    m_btnNewQueue->setMinimumHeight(40);
    sideCol->addWidget(m_btnNewQueue);
    body->addWidget(side);
    connect(m_listQueues, &QListWidget::currentTextChanged, this, &SchedulerDialog::onQueueSelectionChanged);
    connect(m_btnNewQueue, &QPushButton::clicked, this, &SchedulerDialog::onNewQueueClicked);

    // The selected queue's schedule.
    auto *pane = new QWidget(this);
    auto *col = new QVBoxLayout(pane);
    col->setContentsMargins(26, 18, 26, 18);
    col->setSpacing(10);

    m_lblQueueStatus = new QLabel(pane);
    m_lblQueueStatus->setObjectName(QStringLiteral("lblQueueStatus"));
    setThemeRole(m_lblQueueStatus, "muted");
    m_lblQueueStatus->setStyleSheet(QStringLiteral("font-size: 12px;"));
    col->addWidget(m_lblQueueStatus);

    // Times are local; the engine is told the UTC offset (MainWindow). A stop time earlier than
    // the start time runs past midnight and belongs to the day it starts on.
    m_chkStartAt = new QCheckBox(tr("Start this queue &at"), pane);
    m_chkStartAt->setObjectName(QStringLiteral("chkStartAt"));
    col->addWidget(m_chkStartAt);
    constexpr int kIndent = 28;
    auto *startRow = new QHBoxLayout();
    startRow->setContentsMargins(kIndent, 0, 0, 0);
    startRow->setSpacing(12);
    m_timeStartAt = new QTimeEdit(QTime(2, 0), pane);
    m_timeStartAt->setObjectName(QStringLiteral("timeStartAt"));
    m_timeStartAt->setDisplayFormat(QStringLiteral("HH:mm"));
    m_timeStartAt->setAccessibleName(tr("Start time"));
    m_timeStartAt->setFixedWidth(110);
    m_comboRepeat = new QComboBox(pane);
    m_comboRepeat->setObjectName(QStringLiteral("comboRepeat"));
    m_comboRepeat->setAccessibleName(tr("Repeat"));
    m_comboRepeat->addItem(tr("Every day"), kEveryDay);
    m_comboRepeat->addItem(tr("Weekdays"), kWeekdays);
    m_comboRepeat->addItem(tr("Weekends"), kWeekends);
    m_comboRepeat->addItem(tr("Chosen days"), 0u);
    startRow->addWidget(m_timeStartAt);
    startRow->addWidget(m_comboRepeat, 1);
    col->addLayout(startRow);

    auto *daysRow = new QHBoxLayout();
    daysRow->setContentsMargins(kIndent, 0, 0, 0);
    daysRow->setSpacing(8);
    static const char* const initials[7] = {"S", "M", "T", "W", "T", "F", "S"};
    static const char* const fullNames[7] = {"Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"};
    for (int d = 0; d < 7; ++d) {
        auto *chip = new QToolButton(pane);
        chip->setObjectName(QStringLiteral("chkDay%1").arg(d));
        chip->setProperty("dfDay", true);
        chip->setCheckable(true);
        chip->setChecked(true);
        chip->setText(tr(initials[d]));
        chip->setAccessibleName(tr(fullNames[d]));
        chip->setToolTip(tr(fullNames[d]));
        chip->setFocusPolicy(Qt::StrongFocus);
        m_chkDays[d] = chip;
        connect(chip, &QToolButton::toggled, this, [this]() { syncRepeatFromDays(); });
    }
    for (int i = 1; i <= 7; ++i) daysRow->addWidget(m_chkDays[i % 7]); // Monday first
    daysRow->addStretch(1);
    auto *lblDays = caps(tr("ON DAYS"), nullptr, pane);
    lblDays->setContentsMargins(kIndent, 4, 0, 0);
    col->addWidget(lblDays);
    col->addLayout(daysRow);
    // A preset sets the chips; "Chosen days" (mask 0) leaves them as they are.
    connect(m_comboRepeat, &QComboBox::currentIndexChanged, this, [this](int index) {
        const uint32_t mask = m_comboRepeat->itemData(index).toUInt();
        if (mask == 0) return;
        for (int d = 0; d < 7; ++d) {
            const QSignalBlocker block(m_chkDays[d]);
            m_chkDays[d]->setChecked(mask & (1u << d));
        }
    });

    auto *stopRow = new QHBoxLayout();
    stopRow->setSpacing(12);
    m_chkStopAt = new QCheckBox(tr("Sto&p at"), pane);
    m_chkStopAt->setObjectName(QStringLiteral("chkStopAt"));
    m_timeStopAt = new QTimeEdit(QTime(6, 0), pane);
    m_timeStopAt->setObjectName(QStringLiteral("timeStopAt"));
    m_timeStopAt->setDisplayFormat(QStringLiteral("HH:mm"));
    m_timeStopAt->setAccessibleName(tr("Stop time"));
    m_timeStopAt->setFixedWidth(110);
    stopRow->addWidget(m_chkStopAt);
    stopRow->addWidget(m_timeStopAt);
    stopRow->addStretch(1);
    col->addLayout(stopRow);

    auto *rule = new QFrame(pane);
    rule->setProperty("dfRule", true);
    col->addWidget(rule);

    // Concurrency and retries (not on the board; kept: real queue settings).
    auto *limits = new QHBoxLayout();
    limits->setSpacing(16);
    m_spinSimultaneous = new QSpinBox(pane);
    m_spinSimultaneous->setObjectName(QStringLiteral("spinSimultaneous"));
    m_spinSimultaneous->setRange(1, 32);
    m_spinSimultaneous->setValue(1);
    m_spinSimultaneous->setSuffix(tr(" files"));
    m_spinRetries = new QSpinBox(pane);
    m_spinRetries->setObjectName(QStringLiteral("spinRetries"));
    m_spinRetries->setRange(0, 10);
    auto *colOnce = new QVBoxLayout();
    field(colOnce, tr("AT &ONCE"), m_spinSimultaneous);
    auto *colRetries = new QVBoxLayout();
    field(colRetries, tr("&RETRIES"), m_spinRetries);
    limits->addLayout(colOnce, 1);
    limits->addLayout(colRetries, 1);
    col->addLayout(limits);

    m_comboWhenDone = new QComboBox(pane);
    m_comboWhenDone->setObjectName(QStringLiteral("comboWhenDone"));
    m_comboWhenDone->addItem(tr("Do nothing"), int(DF_POWER_NONE));
    m_comboWhenDone->addItem(tr("Turn off computer"), int(DF_POWER_SHUTDOWN));
    m_comboWhenDone->addItem(tr("Sleep"), int(DF_POWER_SLEEP));
    m_comboWhenDone->addItem(tr("Hibernate"), int(DF_POWER_HIBERNATE));
    m_comboWhenDone->addItem(tr("Exit DownloadForge"), int(DF_POWER_EXIT_APP));
    field(col, tr("WHEN THE QUEUE &FINISHES"), m_comboWhenDone);
    col->addStretch(1);
    body->addWidget(pane, 1);
    outer->addLayout(body, 1);

    // Footer: Start now | Stop ... Close | Apply.
    QHBoxLayout *btnRow = nullptr;
    outer->addWidget(footer(this, &btnRow));
    m_btnStartNow = new QPushButton(tr("Start now"), this);
    m_btnStartNow->setObjectName(QStringLiteral("btnStartNow"));
    connect(m_btnStartNow, &QPushButton::clicked, this, &SchedulerDialog::onStartNowClicked);
    m_btnStop = new QPushButton(tr("Stop"), this);
    m_btnStop->setObjectName(QStringLiteral("btnStop"));
    connect(m_btnStop, &QPushButton::clicked, this, &SchedulerDialog::onStopClicked);
    m_btnClose = new QPushButton(tr("Close"), this);
    m_btnClose->setObjectName(QStringLiteral("btnClose"));
    connect(m_btnClose, &QPushButton::clicked, this, &QDialog::accept);
    m_btnApply = new QPushButton(tr("Apply"), this);
    m_btnApply->setObjectName(QStringLiteral("btnApply"));
    m_btnApply->setProperty("accent", true); // the dialog's main action (P13-3)
    m_btnApply->setDefault(true);
    connect(m_btnApply, &QPushButton::clicked, this, &SchedulerDialog::onApplyClicked);
    btnRow->addWidget(m_btnStartNow);
    btnRow->addWidget(m_btnStop);
    btnRow->addStretch(1);
    btnRow->addWidget(m_btnClose);
    btnRow->addWidget(m_btnApply);
}

QString SchedulerDialog::currentQueue() const
{
    return m_listQueues->currentItem() ? m_listQueues->currentItem()->text() : QString();
}

void SchedulerDialog::syncRepeatFromDays()
{
    uint32_t mask = 0;
    for (int d = 0; d < 7; ++d)
        if (m_chkDays[d]->isChecked()) mask |= (1u << d);
    int index = m_comboRepeat->findData(mask);
    if (index < 0) index = m_comboRepeat->findData(0u);
    const QSignalBlocker block(m_comboRepeat);
    m_comboRepeat->setCurrentIndex(index);
}

void SchedulerDialog::refreshSummaries()
{
    df_queue_info_t* qlist = nullptr;
    uint32_t count = 0;
    const bool listed = m_engineHandle && df_queue_list(m_engineHandle, &qlist, &count) == DF_OK && qlist;
    for (int row = 0; row < m_listQueues->count(); ++row) {
        QListWidgetItem* item = m_listQueues->item(row);
        QString summary = tr("Off");
        for (uint32_t i = 0; listed && i < count; ++i)
            if (QString::fromUtf8(qlist[i].name) == item->text()) summary = queueSummary(qlist[i]);
        item->setData(TwoLineDelegate::SubtitleRole, summary);
    }
    if (listed) df_queue_list_free(qlist, count);
}

void SchedulerDialog::reloadQueues()
{
    const QString current = currentQueue();
    QStringList names;
    for (const char* n : kDefaultQueues) names << QString::fromLatin1(n);
    if (m_engineHandle) {
        df_queue_info_t* qlist = nullptr;
        uint32_t count = 0;
        if (df_queue_list(m_engineHandle, &qlist, &count) == DF_OK && qlist) {
            for (uint32_t i = 0; i < count; ++i) {
                const QString name = QString::fromUtf8(qlist[i].name);
                if (!names.contains(name)) names << name;
            }
            df_queue_list_free(qlist, count);
        }
    }
    {
        const QSignalBlocker block(m_listQueues);
        m_listQueues->clear();
        m_listQueues->addItems(names);
        const auto found = m_listQueues->findItems(current, Qt::MatchExactly);
        m_listQueues->setCurrentItem(found.isEmpty() ? m_listQueues->item(0) : found.first());
    }
    refreshSummaries();
    onQueueSelectionChanged(currentQueue());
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
                    const QSignalBlocker block(m_chkDays[d]);
                    m_chkDays[d]->setChecked(info.schedule_type != DF_SCHEDULE_WEEKLY || (info.days_mask & (1u << d)));
                }
                syncRepeatFromDays();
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
                const int action = m_comboWhenDone->findData(int(info.power_action));
                m_comboWhenDone->setCurrentIndex(action >= 0 ? action : 0);

                m_lblQueueStatus->setText(tr("%1 · %2 queued · %3 active · %4 done")
                    .arg(info.is_running ? tr("Running") : tr("Idle"))
                    .arg(info.queued_count)
                    .arg(info.active_count)
                    .arg(info.completed_count));
                break;
            }
        }
        df_queue_list_free(qlist, count);
    }
}

void SchedulerDialog::onNewQueueClicked()
{
    bool ok = false;
    const QString name = QInputDialog::getText(this, tr("New queue"), tr("Queue name:"), QLineEdit::Normal,
                                               QString(), &ok).trimmed();
    if (!ok || name.isEmpty() || !m_engineHandle) return;
    if (m_listQueues->findItems(name, Qt::MatchExactly).isEmpty())
        df_queue_create(m_engineHandle, name.toUtf8().constData(), 1);
    reloadQueues();
    const auto found = m_listQueues->findItems(name, Qt::MatchExactly);
    if (!found.isEmpty()) m_listQueues->setCurrentItem(found.first());
}

void SchedulerDialog::onApplyClicked()
{
    const QString queue = currentQueue();
    uint32_t concurrency = static_cast<uint32_t>(m_spinSimultaneous->value());

    if (m_engineHandle && !queue.isEmpty()) {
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

        const int32_t action = m_comboWhenDone->currentData().toInt();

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

        refreshSummaries();
        onQueueSelectionChanged(queue);
    }
}

void SchedulerDialog::onStartNowClicked()
{
    const QString queue = currentQueue();
    if (m_engineHandle && !queue.isEmpty()) {
        df_queue_start(m_engineHandle, queue.toUtf8().constData());
        emit queueStarted(queue);
        refreshSummaries();
        onQueueSelectionChanged(queue); // the status line shows "Running"
    }
}

void SchedulerDialog::onStopClicked()
{
    const QString queue = currentQueue();
    if (m_engineHandle && !queue.isEmpty()) {
        df_queue_stop(m_engineHandle, queue.toUtf8().constData());
        emit queueStopped(queue);
        refreshSummaries();
        onQueueSelectionChanged(queue);
    }
}

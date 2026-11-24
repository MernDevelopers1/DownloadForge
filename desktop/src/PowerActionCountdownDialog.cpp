#include "PowerActionCountdownDialog.h"
#include <QVBoxLayout>
#include <QHBoxLayout>

PowerActionCountdownDialog::PowerActionCountdownDialog(
    int32_t powerAction,
    int timeoutSeconds,
    QWidget *parent
)
    : QDialog(parent),
      m_powerAction(powerAction),
      m_totalSeconds(timeoutSeconds > 0 ? timeoutSeconds : 30),
      m_remainingSeconds(m_totalSeconds),
      m_cancelled(false)
{
    setWindowTitle("Download Completed - Power Action");
    resize(420, 160);
    setupUi();

    m_timer = new QTimer(this);
    m_timer->setInterval(1000);
    connect(m_timer, &QTimer::timeout, this, &PowerActionCountdownDialog::onTick);
    m_timer->start();
}

void PowerActionCountdownDialog::setupUi()
{
    auto *mainLayout = new QVBoxLayout(this);

    m_lblMessage = new QLabel(this);
    m_lblMessage->setWordWrap(true);
    updateMessage();
    mainLayout->addWidget(m_lblMessage);

    m_progressBar = new QProgressBar(this);
    m_progressBar->setRange(0, m_totalSeconds);
    m_progressBar->setValue(m_remainingSeconds);
    m_progressBar->setTextVisible(false);
    mainLayout->addWidget(m_progressBar);

    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch();

    m_btnNow = new QPushButton("Execute Now", this);
    connect(m_btnNow, &QPushButton::clicked, this, &PowerActionCountdownDialog::onNowClicked);
    btnLayout->addWidget(m_btnNow);

    m_btnCancel = new QPushButton("Cancel", this);

    m_btnCancel->setProperty("accent", true); // the dialog's main action (P13-3)
    m_btnCancel->setDefault(true);
    connect(m_btnCancel, &QPushButton::clicked, this, &PowerActionCountdownDialog::onCancelClicked);
    btnLayout->addWidget(m_btnCancel);

    mainLayout->addLayout(btnLayout);
}

void PowerActionCountdownDialog::updateMessage()
{
    QString actionName;
    switch (m_powerAction) {
    case DF_POWER_SHUTDOWN:
        actionName = "shut down";
        break;
    case DF_POWER_SLEEP:
        actionName = "go to sleep";
        break;
    case DF_POWER_HIBERNATE:
        actionName = "hibernate";
        break;
    case DF_POWER_EXIT:
        actionName = "exit";
        break;
    default:
        actionName = "perform completion action";
        break;
    }

    m_lblMessage->setText(
        QString("All downloads in queue finished.\nThe computer will %1 in %2 seconds.")
            .arg(actionName)
            .arg(m_remainingSeconds)
    );
}

void PowerActionCountdownDialog::onTick()
{
    if (m_remainingSeconds > 0) {
        m_remainingSeconds--;
        m_progressBar->setValue(m_remainingSeconds);
        updateMessage();
    }

    if (m_remainingSeconds <= 0) {
        if (m_timer) {
            m_timer->stop();
        }
        emit countdownExpired(m_powerAction);
        accept();
    }
}

void PowerActionCountdownDialog::tickCountdown()
{
    onTick();
}

void PowerActionCountdownDialog::onNowClicked()
{
    if (m_timer) {
        m_timer->stop();
    }
    m_remainingSeconds = 0;
    emit countdownExpired(m_powerAction);
    accept();
}

void PowerActionCountdownDialog::reject()
{
    if (m_timer) {
        m_timer->stop();
    }
    m_cancelled = true;
    emit countdownCancelled();
    QDialog::reject();
}

void PowerActionCountdownDialog::onCancelClicked()
{
    reject();
}

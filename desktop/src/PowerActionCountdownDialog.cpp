#include "PowerActionCountdownDialog.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QPainter>
#include "AppTheme.h"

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
    setWindowTitle(tr("Download Completed - Power Action"));
    resize(440, 300);
    setupUi();

    m_timer = new QTimer(this);
    m_timer->setInterval(1000);
    connect(m_timer, &QTimer::timeout, this, &PowerActionCountdownDialog::onTick);
    m_timer->start();
}

namespace {

// The board's countdown ring: a `border` track, a `secondary` arc for the share of time left
// (clockwise from the top), and the seconds in the middle.
class CountdownRing : public QWidget {
public:
    CountdownRing(int total, QWidget* parent) : QWidget(parent), m_total(total), m_left(total)
    {
        setObjectName("countdownRing");
        setFixedSize(96, 96);
        setLeft(total);
    }
    void setLeft(int left)
    {
        m_left = left;
        setAccessibleName(QObject::tr("%1 seconds remaining").arg(left));
        update();
    }

protected:
    void paintEvent(QPaintEvent*) override
    {
        const ThemeTokens::Colours& c = currentThemeColours();
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        const QRectF ring(6, 6, 84, 84); // radius 42, stroke 6, as on the board
        p.setBrush(Qt::NoBrush);
        p.setPen(QPen(QColor(c.border), 6));
        p.drawEllipse(ring);
        if (m_total > 0 && m_left > 0) {
            p.setPen(QPen(QColor(c.secondary), 6, Qt::SolidLine, Qt::FlatCap));
            // Qt angles: 1/16 degree, counter-clockwise from 3 o'clock; start at 12, go clockwise.
            p.drawArc(ring, 90 * 16, -static_cast<int>(360.0 * 16 * m_left / m_total));
        }
        QFont f = font();
        f.setPixelSize(30);
        f.setBold(true);
        p.setFont(f);
        p.setPen(QColor(c.text));
        p.drawText(rect(), Qt::AlignCenter, QString::number(m_left));
    }

private:
    int m_total;
    int m_left;
};

} // namespace

void PowerActionCountdownDialog::setupUi()
{
    auto *mainLayout = new QVBoxLayout(this);
    mainLayout->setContentsMargins(28, 28, 28, 22);
    mainLayout->setSpacing(10);

    auto *title = new QLabel(tr("All downloads finished"), this);
    title->setObjectName("lblTitle");
    title->setProperty("dfTitle", true);
    title->setStyleSheet(QStringLiteral("font-size: 20px;"));
    title->setAlignment(Qt::AlignCenter);
    mainLayout->addWidget(title);

    m_lblMessage = new QLabel(this);
    m_lblMessage->setObjectName("lblMessage");
    m_lblMessage->setAlignment(Qt::AlignCenter);
    m_lblMessage->setWordWrap(true);
    setThemeRole(m_lblMessage, "muted");
    m_lblMessage->setStyleSheet(QStringLiteral("font-size: 14px;"));
    mainLayout->addWidget(m_lblMessage);

    auto *ring = new CountdownRing(m_totalSeconds, this);
    m_ring = ring;
    mainLayout->addWidget(ring, 0, Qt::AlignHCenter);
    mainLayout->addStretch(1);

    m_btnCancel = new QPushButton(this);
    m_btnCancel->setObjectName("btnCancelAction");
    m_btnCancel->setProperty("accent", true); // the dialog's main action (P13-3): the safe one
    m_btnCancel->setDefault(true);
    connect(m_btnCancel, &QPushButton::clicked, this, &PowerActionCountdownDialog::onCancelClicked);
    mainLayout->addWidget(m_btnCancel);

    m_btnNow = new QPushButton(this);
    m_btnNow->setObjectName("btnActNow");
    connect(m_btnNow, &QPushButton::clicked, this, &PowerActionCountdownDialog::onNowClicked);
    mainLayout->addWidget(m_btnNow);

    updateMessage();
}

void PowerActionCountdownDialog::updateMessage()
{
    QString message, cancel, now;
    switch (m_powerAction) {
    case DF_POWER_SHUTDOWN:
        message = tr("Your computer will turn off in");
        cancel = tr("Cancel shutdown");
        now = tr("Turn off now");
        break;
    case DF_POWER_SLEEP:
        message = tr("Your computer will go to sleep in");
        cancel = tr("Cancel sleep");
        now = tr("Sleep now");
        break;
    case DF_POWER_HIBERNATE:
        message = tr("Your computer will hibernate in");
        cancel = tr("Cancel hibernation");
        now = tr("Hibernate now");
        break;
    case DF_POWER_EXIT:
        message = tr("DownloadForge will close in");
        cancel = tr("Keep DownloadForge open");
        now = tr("Close now");
        break;
    default:
        message = tr("The completion action runs in");
        cancel = tr("Cancel");
        now = tr("Run now");
        break;
    }
    m_lblMessage->setText(message);
    m_btnCancel->setText(cancel);
    m_btnNow->setText(now);
    static_cast<CountdownRing*>(m_ring)->setLeft(m_remainingSeconds);
}

void PowerActionCountdownDialog::onTick()
{
    if (m_remainingSeconds > 0) {
        m_remainingSeconds--;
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

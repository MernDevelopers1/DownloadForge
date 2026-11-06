#pragma once

#include <QDialog>
#include <QLabel>
#include <QPushButton>
#include <QProgressBar>
#include <QTimer>
#include "downloadforge.h"

class PowerActionCountdownDialog : public QDialog {
    Q_OBJECT

public:
    explicit PowerActionCountdownDialog(
        int32_t powerAction,
        int timeoutSeconds = 30,
        QWidget *parent = nullptr
    );
    ~PowerActionCountdownDialog() override = default;

    int remainingSeconds() const { return m_remainingSeconds; }
    int32_t powerAction() const { return m_powerAction; }
    bool wasCancelled() const { return m_cancelled; }

    void reject() override;

    // Test hook: advance countdown without wall-clock sleep
    void tickCountdown();

signals:
    void countdownExpired(int32_t powerAction);
    void countdownCancelled();

private slots:
    void onTick();
    void onNowClicked();
    void onCancelClicked();

private:
    void setupUi();
    void updateMessage();

    int32_t m_powerAction;
    int m_totalSeconds;
    int m_remainingSeconds;
    bool m_cancelled{false};

    QLabel *m_lblMessage{nullptr};
    QProgressBar *m_progressBar{nullptr};
    QPushButton *m_btnNow{nullptr};
    QPushButton *m_btnCancel{nullptr};
    QTimer *m_timer{nullptr};
};

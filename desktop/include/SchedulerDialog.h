#ifndef SCHEDULERDIALOG_H
#define SCHEDULERDIALOG_H

// In MERN stack terms:
// This is like creating a React Modal Component: `<SchedulerModal isOpen={isOpen} onClose={handleClose} />`
// QDialog is the base modal window class in Qt.
#include <QDialog>
#include <QTabWidget>
#include <QCheckBox>
#include <QTimeEdit>
#include <QSpinBox>
#include <QComboBox>
#include <QPushButton>
#include <QListWidget>
#include <QLabel>
#include "downloadforge.h"

class SchedulerDialog : public QDialog {
    Q_OBJECT

public:
    // In React terms: Constructor is like the initial component mount: `useEffect(() => { ... }, [])`
    explicit SchedulerDialog(df_engine_handle_t engineHandle, QWidget *parent = nullptr);
    ~SchedulerDialog() override = default;

signals:
    // In React/Node terms: Signals are custom events (like `onQueueStarted(queueName)`)
    void queueStarted(const QString& queueName);
    void queueStopped(const QString& queueName);

private slots:
    // In React terms: Slots are your `onClick` or `onChange` event handler functions
    void onApplyClicked();
    void onStartNowClicked();
    void onStopClicked();
    void onQueueSelectionChanged(const QString& queueName);

private:
    void setupUi();

    // Engine handle pointer from Rust C-ABI
    df_engine_handle_t m_engineHandle{nullptr};

    // UI elements (like form inputs in React: `<input type="time" />`, `<input type="checkbox" />`)
    QComboBox *m_comboQueues{nullptr};
    QTabWidget *m_tabWidget{nullptr};

    // Schedule Tab Controls
    QCheckBox *m_chkStartAt{nullptr};
    QTimeEdit *m_timeStartAt{nullptr};
    QCheckBox *m_chkStopAt{nullptr};
    QTimeEdit *m_timeStopAt{nullptr};
    QSpinBox *m_spinSimultaneous{nullptr};
    QSpinBox *m_spinRetries{nullptr};
    // Days the window may open on (bit 0 = Sunday); all seven = daily.
    QCheckBox *m_chkDays[7]{};

    // Post-completion Power Action Controls
    QCheckBox *m_chkShutdown{nullptr};
    QCheckBox *m_chkSleep{nullptr};
    QCheckBox *m_chkExitApp{nullptr};
    QCheckBox *m_chkHibernate{nullptr};

    // Action Buttons
    QPushButton *m_btnApply{nullptr};
    QPushButton *m_btnStartNow{nullptr};
    QPushButton *m_btnStop{nullptr};
    QPushButton *m_btnClose{nullptr};
    QLabel *m_lblQueueStatus{nullptr};

public:
    void reloadQueues();
};

#endif // SCHEDULERDIALOG_H

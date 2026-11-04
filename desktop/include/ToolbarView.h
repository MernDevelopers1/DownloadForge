#ifndef TOOLBARVIEW_H
#define TOOLBARVIEW_H

#include <QToolBar>
#include <QAction>

class ToolbarView : public QToolBar {
    Q_OBJECT

public:
    explicit ToolbarView(QWidget *parent = nullptr);
    ~ToolbarView() override = default;

signals:
    void addUrlRequested();
    void resumeRequested();
    void pauseRequested();
    void stopRequested();
    void stopAllRequested();
    void deleteRequested();
    void deleteCompletedRequested();
    void optionsRequested();
    void schedulerRequested();
    void startQueueRequested();
    void stopQueueRequested();

private:
    void setupActions();

    QAction *m_actionAddUrl{nullptr};
    QAction *m_actionResume{nullptr};
    QAction *m_actionPause{nullptr};
    QAction *m_actionStop{nullptr};
    QAction *m_actionStopAll{nullptr};
    QAction *m_actionDelete{nullptr};
    QAction *m_actionDeleteCompleted{nullptr};
    QAction *m_actionOptions{nullptr};
    QAction *m_actionScheduler{nullptr};
    QAction *m_actionStartQueue{nullptr};
    QAction *m_actionStopQueue{nullptr};
};

#endif // TOOLBARVIEW_H

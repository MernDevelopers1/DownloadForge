#include "ToolbarView.h"
#include "AppTheme.h"
#include <QIcon>
#include <QStyle>
#include <QFile>
#include <QCoreApplication>

ToolbarView::ToolbarView(QWidget *parent)
    : QToolBar("IDM Main Toolbar", parent)
{
    setMovable(false);
    setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
    setIconSize(QSize(28, 28));
    setupActions();
    connect(ThemeNotifier::instance(), &ThemeNotifier::changed, this, [this]() {
        for (QAction* a : actions()) {
            const QString name = a->property("dfIcon").toString();
            if (!name.isEmpty()) a->setIcon(themedIcon(name));
        }
    });
}

// Phase 13 (P13-1): the icons are generated from design/icons and tinted from the tokens; the
// name is kept on the action so a theme switch can re-tint it.
static QIcon toolbarIcon(QAction* action, const char* name)
{
    action->setProperty("dfIcon", QString::fromLatin1(name));
    return themedIcon(QString::fromLatin1(name));
}

void ToolbarView::setupActions()
{
    m_actionAddUrl = addAction(tr("Add URL"));
    m_actionAddUrl->setIcon(toolbarIcon(m_actionAddUrl, "add-url"));
    m_actionAddUrl->setToolTip(tr("Add new download URL (Ctrl+N)"));
    // Ctrl+N belongs to Tasks > Add new download; a second action with it makes it ambiguous.
    connect(m_actionAddUrl, &QAction::triggered, this, &ToolbarView::addUrlRequested);

    m_actionResume = addAction(tr("Resume"));
    m_actionResume->setIcon(toolbarIcon(m_actionResume, "resume"));
    m_actionResume->setToolTip(tr("Resume selected download (F4)"));
    m_actionResume->setShortcut(QKeySequence(Qt::Key_F4));
    connect(m_actionResume, &QAction::triggered, this, &ToolbarView::resumeRequested);

    m_actionPause = addAction(tr("Pause"));
    m_actionPause->setIcon(toolbarIcon(m_actionPause, "pause"));
    m_actionPause->setToolTip(tr("Pause selected download (F5)"));
    m_actionPause->setShortcut(QKeySequence(Qt::Key_F5));
    connect(m_actionPause, &QAction::triggered, this, &ToolbarView::pauseRequested);

    m_actionStop = addAction(tr("Stop"));
    m_actionStop->setIcon(toolbarIcon(m_actionStop, "stop"));
    m_actionStop->setToolTip(tr("Stop selected download (F6)"));
    m_actionStop->setShortcut(QKeySequence(Qt::Key_F6));
    connect(m_actionStop, &QAction::triggered, this, &ToolbarView::stopRequested);

    m_actionStopAll = addAction(tr("Stop All"));
    m_actionStopAll->setIcon(toolbarIcon(m_actionStopAll, "stop-all"));
    m_actionStopAll->setToolTip(tr("Stop all active downloads"));
    connect(m_actionStopAll, &QAction::triggered, this, &ToolbarView::stopAllRequested);

    addSeparator();

    m_actionDelete = addAction(tr("Delete"));
    m_actionDelete->setIcon(toolbarIcon(m_actionDelete, "delete"));
    m_actionDelete->setToolTip(tr("Delete selected download(s) (Delete)"));
    connect(m_actionDelete, &QAction::triggered, this, &ToolbarView::deleteRequested);

    m_actionDeleteCompleted = addAction(tr("Del Complete"));
    m_actionDeleteCompleted->setIcon(toolbarIcon(m_actionDeleteCompleted, "delete-completed"));
    m_actionDeleteCompleted->setToolTip(tr("Remove all completed downloads from list"));
    connect(m_actionDeleteCompleted, &QAction::triggered, this, &ToolbarView::deleteCompletedRequested);

    addSeparator();

    m_actionOptions = addAction(tr("Options"));
    m_actionOptions->setIcon(toolbarIcon(m_actionOptions, "options"));
    m_actionOptions->setToolTip(tr("Options & Configuration (Ctrl+O)"));
    m_actionOptions->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_O));
    connect(m_actionOptions, &QAction::triggered, this, &ToolbarView::optionsRequested);

    m_actionScheduler = addAction(tr("Scheduler"));
    m_actionScheduler->setIcon(toolbarIcon(m_actionScheduler, "schedule"));
    m_actionScheduler->setToolTip(tr("Schedule queues and automated downloads"));
    connect(m_actionScheduler, &QAction::triggered, this, &ToolbarView::schedulerRequested);

    addSeparator();

    m_actionStartQueue = addAction(tr("Start Queue"));
    m_actionStartQueue->setIcon(toolbarIcon(m_actionStartQueue, "start-queue"));
    m_actionStartQueue->setToolTip(tr("Start processing download queues"));
    connect(m_actionStartQueue, &QAction::triggered, this, &ToolbarView::startQueueRequested);

    m_actionStopQueue = addAction(tr("Stop Queue"));
    m_actionStopQueue->setIcon(toolbarIcon(m_actionStopQueue, "stop-queue"));
    m_actionStopQueue->setToolTip(tr("Stop processing download queues"));
    connect(m_actionStopQueue, &QAction::triggered, this, &ToolbarView::stopQueueRequested);
}

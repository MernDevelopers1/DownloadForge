#include "ToolbarView.h"
#include <QIcon>
#include <QStyle>

ToolbarView::ToolbarView(QWidget *parent)
    : QToolBar("IDM Main Toolbar", parent)
{
    setMovable(false);
    setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
    setIconSize(QSize(28, 28));
    setupActions();
}

void ToolbarView::setupActions()
{
    // Use standard style fallback icons until custom Cyber-Industrial GFX-007..017 are loaded
    QStyle *style = this->style();

    m_actionAddUrl = addAction(style->standardIcon(QStyle::SP_FileDialogNewFolder), "Add URL");
    connect(m_actionAddUrl, &QAction::triggered, this, &ToolbarView::addUrlRequested);

    m_actionResume = addAction(style->standardIcon(QStyle::SP_MediaPlay), "Resume");
    connect(m_actionResume, &QAction::triggered, this, &ToolbarView::resumeRequested);

    m_actionStop = addAction(style->standardIcon(QStyle::SP_MediaPause), "Stop");
    connect(m_actionStop, &QAction::triggered, this, &ToolbarView::stopRequested);

    m_actionStopAll = addAction(style->standardIcon(QStyle::SP_MediaStop), "Stop All");
    connect(m_actionStopAll, &QAction::triggered, this, &ToolbarView::stopAllRequested);

    addSeparator();

    m_actionDelete = addAction(style->standardIcon(QStyle::SP_TrashIcon), "Delete");
    connect(m_actionDelete, &QAction::triggered, this, &ToolbarView::deleteRequested);

    m_actionDeleteCompleted = addAction(style->standardIcon(QStyle::SP_DialogDiscardButton), "Del Complete");
    connect(m_actionDeleteCompleted, &QAction::triggered, this, &ToolbarView::deleteCompletedRequested);

    addSeparator();

    m_actionOptions = addAction(style->standardIcon(QStyle::SP_FileDialogDetailedView), "Options");
    connect(m_actionOptions, &QAction::triggered, this, &ToolbarView::optionsRequested);

    m_actionScheduler = addAction(style->standardIcon(QStyle::SP_BrowserReload), "Scheduler");
    connect(m_actionScheduler, &QAction::triggered, this, &ToolbarView::schedulerRequested);

    addSeparator();

    m_actionStartQueue = addAction(style->standardIcon(QStyle::SP_ArrowRight), "Start Queue");
    connect(m_actionStartQueue, &QAction::triggered, this, &ToolbarView::startQueueRequested);

    m_actionStopQueue = addAction(style->standardIcon(QStyle::SP_DialogCancelButton), "Stop Queue");
    connect(m_actionStopQueue, &QAction::triggered, this, &ToolbarView::stopQueueRequested);
}

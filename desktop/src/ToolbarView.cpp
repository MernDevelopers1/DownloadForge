#include "ToolbarView.h"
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
}

// In MERN terms: Helper function to load an image asset (like `import addIcon from '../assets/toolbar/tb-add-url.png'`)
// If the image file exists on disk, use it; otherwise fallback to the default system icon.
static QIcon loadCustomIcon(const QString& relativePath, QStyle::StandardPixmap fallback, QStyle* style) {
    QString fullPath = QString("%1/../assets/%2").arg(QCoreApplication::applicationDirPath(), relativePath);
    if (!QFile::exists(fullPath)) {
        // Also check direct workspace relative path
        fullPath = QString("assets/%1").arg(relativePath);
    }
    if (QFile::exists(fullPath)) {
        return QIcon(fullPath);
    }
    return style->standardIcon(fallback);
}

void ToolbarView::setupActions()
{
    // Load custom Cyber-Industrial icons generated in-house
    QStyle *style = this->style();

    m_actionAddUrl = addAction(loadCustomIcon("toolbar/tb-add-url.png", QStyle::SP_FileDialogNewFolder, style), "Add URL");
    connect(m_actionAddUrl, &QAction::triggered, this, &ToolbarView::addUrlRequested);

    m_actionResume = addAction(loadCustomIcon("toolbar/tb-resume.png", QStyle::SP_MediaPlay, style), "Resume");
    connect(m_actionResume, &QAction::triggered, this, &ToolbarView::resumeRequested);

    m_actionPause = addAction(loadCustomIcon("toolbar/tb-pause.png", QStyle::SP_MediaPause, style), "Pause");
    connect(m_actionPause, &QAction::triggered, this, &ToolbarView::pauseRequested);

    m_actionStop = addAction(loadCustomIcon("toolbar/tb-stop.png", QStyle::SP_MediaStop, style), "Stop");
    connect(m_actionStop, &QAction::triggered, this, &ToolbarView::stopRequested);

    m_actionStopAll = addAction(loadCustomIcon("toolbar/tb-stop-all.png", QStyle::SP_DialogCancelButton, style), "Stop All");
    connect(m_actionStopAll, &QAction::triggered, this, &ToolbarView::stopAllRequested);

    addSeparator();

    m_actionDelete = addAction(loadCustomIcon("toolbar/tb-delete.png", QStyle::SP_TrashIcon, style), "Delete");
    connect(m_actionDelete, &QAction::triggered, this, &ToolbarView::deleteRequested);

    m_actionDeleteCompleted = addAction(loadCustomIcon("toolbar/tb-delete-completed.png", QStyle::SP_DialogDiscardButton, style), "Del Complete");
    connect(m_actionDeleteCompleted, &QAction::triggered, this, &ToolbarView::deleteCompletedRequested);

    addSeparator();

    m_actionOptions = addAction(loadCustomIcon("toolbar/tb-options.png", QStyle::SP_FileDialogDetailedView, style), "Options");
    connect(m_actionOptions, &QAction::triggered, this, &ToolbarView::optionsRequested);

    m_actionScheduler = addAction(loadCustomIcon("toolbar/tb-scheduler.png", QStyle::SP_BrowserReload, style), "Scheduler");
    connect(m_actionScheduler, &QAction::triggered, this, &ToolbarView::schedulerRequested);

    addSeparator();

    m_actionStartQueue = addAction(loadCustomIcon("toolbar/tb-start-queue.png", QStyle::SP_ArrowRight, style), "Start Queue");
    connect(m_actionStartQueue, &QAction::triggered, this, &ToolbarView::startQueueRequested);

    m_actionStopQueue = addAction(loadCustomIcon("toolbar/tb-stop-queue.png", QStyle::SP_DialogCancelButton, style), "Stop Queue");
    connect(m_actionStopQueue, &QAction::triggered, this, &ToolbarView::stopQueueRequested);
}

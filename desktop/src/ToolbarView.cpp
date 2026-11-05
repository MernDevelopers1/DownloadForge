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
    // Icons are compiled into the binary (desktop/resources.qrc), independent of the working directory.
    const QString fullPath = QString(":/%1").arg(relativePath);
    if (QFile::exists(fullPath)) {
        return QIcon(fullPath);
    }
    return style->standardIcon(fallback);
}

void ToolbarView::setupActions()
{
    // Load custom Cyber-Industrial icons generated in-house
    QStyle *style = this->style();

    m_actionAddUrl = addAction(loadCustomIcon("toolbar/tb-add-url.png", QStyle::SP_FileDialogNewFolder, style), tr("Add URL"));
    m_actionAddUrl->setToolTip(tr("Add new download URL (Ctrl+N)"));
    // Ctrl+N belongs to Tasks > Add new download; a second action with it makes it ambiguous.
    connect(m_actionAddUrl, &QAction::triggered, this, &ToolbarView::addUrlRequested);

    m_actionResume = addAction(loadCustomIcon("toolbar/tb-resume.png", QStyle::SP_MediaPlay, style), tr("Resume"));
    m_actionResume->setToolTip(tr("Resume selected download (F4)"));
    m_actionResume->setShortcut(QKeySequence(Qt::Key_F4));
    connect(m_actionResume, &QAction::triggered, this, &ToolbarView::resumeRequested);

    m_actionPause = addAction(loadCustomIcon("toolbar/tb-pause.png", QStyle::SP_MediaPause, style), tr("Pause"));
    m_actionPause->setToolTip(tr("Pause selected download (F5)"));
    m_actionPause->setShortcut(QKeySequence(Qt::Key_F5));
    connect(m_actionPause, &QAction::triggered, this, &ToolbarView::pauseRequested);

    m_actionStop = addAction(loadCustomIcon("toolbar/tb-stop.png", QStyle::SP_MediaStop, style), tr("Stop"));
    m_actionStop->setToolTip(tr("Stop selected download (F6)"));
    m_actionStop->setShortcut(QKeySequence(Qt::Key_F6));
    connect(m_actionStop, &QAction::triggered, this, &ToolbarView::stopRequested);

    m_actionStopAll = addAction(loadCustomIcon("toolbar/tb-stop-all.png", QStyle::SP_DialogCancelButton, style), tr("Stop All"));
    m_actionStopAll->setToolTip(tr("Stop all active downloads"));
    connect(m_actionStopAll, &QAction::triggered, this, &ToolbarView::stopAllRequested);

    addSeparator();

    m_actionDelete = addAction(loadCustomIcon("toolbar/tb-delete.png", QStyle::SP_TrashIcon, style), tr("Delete"));
    m_actionDelete->setToolTip(tr("Delete selected download(s) (Delete)"));
    connect(m_actionDelete, &QAction::triggered, this, &ToolbarView::deleteRequested);

    m_actionDeleteCompleted = addAction(loadCustomIcon("toolbar/tb-delete-completed.png", QStyle::SP_DialogDiscardButton, style), tr("Del Complete"));
    m_actionDeleteCompleted->setToolTip(tr("Remove all completed downloads from list"));
    connect(m_actionDeleteCompleted, &QAction::triggered, this, &ToolbarView::deleteCompletedRequested);

    addSeparator();

    m_actionOptions = addAction(loadCustomIcon("toolbar/tb-options.png", QStyle::SP_FileDialogDetailedView, style), tr("Options"));
    m_actionOptions->setToolTip(tr("Options & Configuration (Ctrl+O)"));
    m_actionOptions->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_O));
    connect(m_actionOptions, &QAction::triggered, this, &ToolbarView::optionsRequested);

    m_actionScheduler = addAction(loadCustomIcon("toolbar/tb-scheduler.png", QStyle::SP_BrowserReload, style), tr("Scheduler"));
    m_actionScheduler->setToolTip(tr("Schedule queues and automated downloads"));
    connect(m_actionScheduler, &QAction::triggered, this, &ToolbarView::schedulerRequested);

    addSeparator();

    m_actionStartQueue = addAction(loadCustomIcon("toolbar/tb-start-queue.png", QStyle::SP_ArrowRight, style), tr("Start Queue"));
    m_actionStartQueue->setToolTip(tr("Start processing download queues"));
    connect(m_actionStartQueue, &QAction::triggered, this, &ToolbarView::startQueueRequested);

    m_actionStopQueue = addAction(loadCustomIcon("toolbar/tb-stop-queue.png", QStyle::SP_DialogCancelButton, style), tr("Stop Queue"));
    m_actionStopQueue->setToolTip(tr("Stop processing download queues"));
    connect(m_actionStopQueue, &QAction::triggered, this, &ToolbarView::stopQueueRequested);
}

#include "CategoryTreeView.h"
#include <QHeaderView>
#include <QStyle>
#include <QFile>
#include <QCoreApplication>

// In MERN terms: Helper function to load an image asset (like `require('../assets/categories/cat-all.png')`)
static QIcon loadCustomCategoryIcon(const QString& filename, QStyle::StandardPixmap fallback, QStyle* style) {
    QString fullPath = QString("%1/../assets/categories/%2").arg(QCoreApplication::applicationDirPath(), filename);
    if (!QFile::exists(fullPath)) {
        fullPath = QString("assets/categories/%1").arg(filename);
    }
    if (QFile::exists(fullPath)) {
        return QIcon(fullPath);
    }
    return style->standardIcon(fallback);
}

CategoryTreeView::CategoryTreeView(QWidget *parent)
    : QTreeWidget(parent)
{
    setHeaderHidden(true);
    setColumnCount(1);
    setAnimated(true);
    populateTree();

    connect(this, &QTreeWidget::itemSelectionChanged, this, &CategoryTreeView::onItemSelectionChanged);
}

void CategoryTreeView::populateTree()
{
    clear();
    QStyle *st = style();

    // 1. All Downloads (Root)
    auto *allDownloads = new QTreeWidgetItem(this, QStringList("All Downloads"));
    allDownloads->setIcon(0, loadCustomCategoryIcon("cat-all.png", QStyle::SP_DirHomeIcon, st));
    allDownloads->setData(0, Qt::UserRole, "all");

    // Sub-categories
    struct CatDef {
        const char* name;
        const char* key;
        const char* assetFile;
        QStyle::StandardPixmap icon;
    } categories[] = {
        {"Compressed", "compressed", "cat-compressed.png", QStyle::SP_DriveCDIcon},
        {"Documents", "documents", "cat-documents.png", QStyle::SP_FileIcon},
        {"Music", "music", "cat-music.png", QStyle::SP_MediaVolume},
        {"Programs", "programs", "cat-programs.png", QStyle::SP_DesktopIcon},
        {"Video", "video", "cat-video.png", QStyle::SP_MediaPlay},
        {"Other", "other", "cat-documents.png", QStyle::SP_FileIcon}
    };

    for (const auto& cat : categories) {
        auto *item = new QTreeWidgetItem(allDownloads, QStringList(cat.name));
        item->setIcon(0, loadCustomCategoryIcon(cat.assetFile, cat.icon, st));
        item->setData(0, Qt::UserRole, cat.key);
    }
    allDownloads->setExpanded(true);

    // 2. Unfinished
    auto *unfinished = new QTreeWidgetItem(this, QStringList("Unfinished"));
    unfinished->setIcon(0, loadCustomCategoryIcon("cat-unfinished.png", QStyle::SP_BrowserReload, st));
    unfinished->setData(0, Qt::UserRole, "unfinished");

    // 3. Finished
    auto *finished = new QTreeWidgetItem(this, QStringList("Finished"));
    finished->setIcon(0, loadCustomCategoryIcon("cat-finished.png", QStyle::SP_DialogApplyButton, st));
    finished->setData(0, Qt::UserRole, "finished");

    // 4. Queues
    auto *queues = new QTreeWidgetItem(this, QStringList("Queues"));
    queues->setIcon(0, st->standardIcon(QStyle::SP_FileDialogListView));
    queues->setData(0, Qt::UserRole, "queues");

    auto *mainQueue = new QTreeWidgetItem(queues, QStringList("Main download queue"));
    mainQueue->setIcon(0, st->standardIcon(QStyle::SP_ArrowRight));
    mainQueue->setData(0, Qt::UserRole, "queue_main");

    auto *syncQueue = new QTreeWidgetItem(queues, QStringList("Synchronization queue"));
    syncQueue->setIcon(0, st->standardIcon(QStyle::SP_BrowserReload));
    syncQueue->setData(0, Qt::UserRole, "queue_sync");

    queues->setExpanded(true);

    // Default selection to "All Downloads"
    setCurrentItem(allDownloads);
}

void CategoryTreeView::onItemSelectionChanged()
{
    auto items = selectedItems();
    if (!items.isEmpty()) {
        QString key = items.first()->data(0, Qt::UserRole).toString();
        emit categorySelected(key);
    }
}

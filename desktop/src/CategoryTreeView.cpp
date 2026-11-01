#include "CategoryTreeView.h"
#include <QHeaderView>
#include <QStyle>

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
    allDownloads->setIcon(0, st->standardIcon(QStyle::SP_DirHomeIcon));
    allDownloads->setData(0, Qt::UserRole, "all");

    // Sub-categories
    struct CatDef {
        const char* name;
        const char* key;
        QStyle::StandardPixmap icon;
    } categories[] = {
        {"Compressed", "compressed", QStyle::SP_DriveCDIcon},
        {"Documents", "documents", QStyle::SP_FileIcon},
        {"Music", "music", QStyle::SP_MediaVolume},
        {"Programs", "programs", QStyle::SP_DesktopIcon},
        {"Video", "video", QStyle::SP_MediaPlay},
        {"Other", "other", QStyle::SP_FileIcon}
    };

    for (const auto& cat : categories) {
        auto *item = new QTreeWidgetItem(allDownloads, QStringList(cat.name));
        item->setIcon(0, st->standardIcon(cat.icon));
        item->setData(0, Qt::UserRole, cat.key);
    }
    allDownloads->setExpanded(true);

    // 2. Unfinished
    auto *unfinished = new QTreeWidgetItem(this, QStringList("Unfinished"));
    unfinished->setIcon(0, st->standardIcon(QStyle::SP_BrowserReload));
    unfinished->setData(0, Qt::UserRole, "unfinished");

    // 3. Finished
    auto *finished = new QTreeWidgetItem(this, QStringList("Finished"));
    finished->setIcon(0, st->standardIcon(QStyle::SP_DialogApplyButton));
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

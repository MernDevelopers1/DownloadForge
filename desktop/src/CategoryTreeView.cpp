#include "CategoryTreeView.h"
#include <QFrame>
#include "AppTheme.h"
#include "EngineSettings.h"
#include <QHeaderView>
#include <QStyle>
#include <QFile>
#include <QMenu>
#include <QDialog>
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QFileDialog>
#include <QMessageBox>
#include <algorithm>

static QIcon loadCustomCategoryIcon(const QString& filename, QStyle::StandardPixmap fallback, QStyle* style) {
    const QString fullPath = QString(":/categories/%1").arg(filename);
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
    setContextMenuPolicy(Qt::CustomContextMenu);
    populateTree();

    connect(this, &QTreeWidget::itemSelectionChanged, this, &CategoryTreeView::onItemSelectionChanged);
    connect(this, &QTreeWidget::customContextMenuRequested, this, &CategoryTreeView::onContextMenu);
}

void CategoryTreeView::setEngineHandle(df_engine_handle_t engine)
{
    m_engineHandle = engine;
    reloadCategories();
}

void CategoryTreeView::reloadCategories()
{
    if (m_engineHandle) {
        // A failed read must not leave an empty list that the next save would write back.
        const QString json = EngineSettings::get(m_engineHandle, "categories.custom", QString());
        if (!json.isNull()) {
            CategoryManager::instance().loadFromJson(json);
        }
    }
    populateTree();
}

void CategoryTreeView::saveCategoriesToSettings()
{
    if (!m_engineHandle) return;
    QString jsonStr = CategoryManager::instance().saveToJson();
    df_setting_set(m_engineHandle, "categories.custom", jsonStr.toUtf8().constData());
}

void CategoryTreeView::populateTree()
{
    QString currentKey;
    if (!selectedItems().isEmpty()) {
        currentKey = selectedItems().first()->data(0, Qt::UserRole).toString();
    }

    clear();
    QStyle *st = style();

    // 1. All Downloads (Root)
    auto *allDownloads = new QTreeWidgetItem(this, QStringList(tr("All Downloads")));
    allDownloads->setIcon(0, loadCustomCategoryIcon("cat-all.png", QStyle::SP_DirHomeIcon, st));
    allDownloads->setData(0, Qt::UserRole, "all");

    // Standard Built-in Categories
    struct CatDef {
        const char* name;
        const char* key;
        const char* assetFile;
        QStyle::StandardPixmap icon;
    } builtins[] = {
        {"Compressed", "compressed", "cat-compressed.png", QStyle::SP_DriveCDIcon},
        {"Documents", "documents", "cat-documents.png", QStyle::SP_FileIcon},
        {"Music", "music", "cat-music.png", QStyle::SP_MediaVolume},
        {"Programs", "programs", "cat-programs.png", QStyle::SP_DesktopIcon},
        {"Video", "video", "cat-video.png", QStyle::SP_MediaPlay},
        {"Other", "other", "cat-documents.png", QStyle::SP_FileIcon}
    };

    QTreeWidgetItem *itemToSelect = allDownloads;

    for (const auto& cat : builtins) {
        auto *item = new QTreeWidgetItem(allDownloads, QStringList(cat.name));
        item->setIcon(0, loadCustomCategoryIcon(cat.assetFile, cat.icon, st));
        item->setData(0, Qt::UserRole, cat.key);
        item->setData(0, Qt::UserRole + 1, false); // isCustom = false
        if (cat.key == currentKey) itemToSelect = item;
    }

    // User-Defined Custom Categories
    const auto& customs = CategoryManager::instance().customCategories();
    for (const auto& c : customs) {
        auto *item = new QTreeWidgetItem(allDownloads, QStringList(c.name));
        item->setIcon(0, st->standardIcon(QStyle::SP_DirIcon));
        item->setData(0, Qt::UserRole, c.name.toLower());
        item->setData(0, Qt::UserRole + 1, true); // isCustom = true
        item->setToolTip(0, tr("Extensions: %1\nFolder: %2").arg(c.extensions.join(", "), c.folder));
        if (c.name.toLower() == currentKey) itemToSelect = item;
    }

    allDownloads->setExpanded(true);

    // 2. Unfinished
    auto *unfinished = new QTreeWidgetItem(this, QStringList(tr("Unfinished")));
    unfinished->setIcon(0, loadCustomCategoryIcon("cat-unfinished.png", QStyle::SP_BrowserReload, st));
    unfinished->setData(0, Qt::UserRole, "unfinished");
    if (currentKey == "unfinished") itemToSelect = unfinished;

    // 3. Finished
    auto *finished = new QTreeWidgetItem(this, QStringList(tr("Finished")));
    finished->setIcon(0, loadCustomCategoryIcon("cat-finished.png", QStyle::SP_DialogApplyButton, st));
    finished->setData(0, Qt::UserRole, "finished");
    if (currentKey == "finished") itemToSelect = finished;

    // 4. Queues
    auto *queues = new QTreeWidgetItem(this, QStringList(tr("Queues")));
    queues->setIcon(0, st->standardIcon(QStyle::SP_FileDialogListView));
    queues->setData(0, Qt::UserRole, "queues");
    if (currentKey == "queues") itemToSelect = queues;

    auto *mainQueue = new QTreeWidgetItem(queues, QStringList(tr("Main download queue")));
    mainQueue->setIcon(0, st->standardIcon(QStyle::SP_ArrowRight));
    mainQueue->setData(0, Qt::UserRole, "queue_main");
    if (currentKey == "queue_main") itemToSelect = mainQueue;

    auto *syncQueue = new QTreeWidgetItem(queues, QStringList(tr("Synchronization queue")));
    syncQueue->setIcon(0, st->standardIcon(QStyle::SP_BrowserReload));
    syncQueue->setData(0, Qt::UserRole, "queue_sync");
    if (currentKey == "queue_sync") itemToSelect = syncQueue;

    queues->setExpanded(true);

    setCurrentItem(itemToSelect);
}

void CategoryTreeView::onItemSelectionChanged()
{
    auto items = selectedItems();
    if (!items.isEmpty()) {
        QString key = items.first()->data(0, Qt::UserRole).toString();
        emit categorySelected(key);
    }
}

void CategoryTreeView::onContextMenu(const QPoint& pos)
{
    QTreeWidgetItem *item = itemAt(pos);
    bool isCustom = item && item->data(0, Qt::UserRole + 1).toBool();

    QMenu menu(this);
    QAction* addAction = menu.addAction(tr("Add Category..."));
    QAction* editAction = nullptr;
    QAction* deleteAction = nullptr;

    if (isCustom) {
        editAction = menu.addAction(tr("Edit Category..."));
        deleteAction = menu.addAction(tr("Delete Category"));
    }

    QAction* selected = menu.exec(viewport()->mapToGlobal(pos));
    if (!selected) return;

    if (selected == addAction) {
        onAddCategory();
    } else if (selected == editAction && isCustom) {
        onEditCategory();
    } else if (selected == deleteAction && isCustom) {
        onDeleteCategory();
    }
}

// Category Dialog
static bool showCategoryDialog(QWidget *parent, const QString& title, CustomCategory& cat)
{
    QDialog dlg(parent);
    dlg.setWindowTitle(title);
    dlg.setMinimumWidth(460);

    auto *outer = new QVBoxLayout(&dlg);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(0);

    // Header (board "Category"): "Add category" / "Edit category".
    auto *header = new QFrame(&dlg);
    header->setProperty("dfHeader", true);
    auto *headerRow = new QHBoxLayout(header);
    headerRow->setContentsMargins(22, 18, 22, 18);
    auto *lblTitle = new QLabel(title.left(1) + title.mid(1).toLower(), header);
    lblTitle->setObjectName(QStringLiteral("lblTitle"));
    lblTitle->setProperty("dfTitle", true);
    lblTitle->setStyleSheet(QStringLiteral("font-size: 20px;"));
    headerRow->addWidget(lblTitle);
    outer->addWidget(header);

    auto *body = new QWidget(&dlg);
    auto *layout = new QVBoxLayout(body);
    layout->setContentsMargins(22, 18, 22, 18);
    layout->setSpacing(14);
    const auto field = [body, layout](const QString& caption, QWidget* buddy, QLayout* row) {
        auto *col = new QVBoxLayout();
        col->setSpacing(6);
        auto *l = new QLabel(caption, body);
        l->setProperty("dfCaps", true);
        l->setBuddy(buddy);
        col->addWidget(l);
        if (row) col->addLayout(row); else col->addWidget(buddy);
        layout->addLayout(col);
    };

    auto *editName = new QLineEdit(body);
    editName->setText(cat.name);
    field(QObject::tr("&NAME"), editName, nullptr);

    auto *editExt = new QLineEdit(body);
    editExt->setPlaceholderText(QObject::tr("e.g. epub mobi pdf"));
    editExt->setToolTip(QObject::tr("File extensions, separated by spaces or commas"));
    editExt->setText(cat.extensions.join(", "));
    field(QObject::tr("&FILE TYPES"), editExt, nullptr);

    auto *folderLayout = new QHBoxLayout();
    folderLayout->setSpacing(8);
    auto *editFolder = new QLineEdit(body);
    editFolder->setPlaceholderText(QObject::tr("Optional"));
    editFolder->setText(cat.folder);
    auto *btnBrowse = new QPushButton(QObject::tr("Browse..."), body);
    QObject::connect(btnBrowse, &QPushButton::clicked, [&dlg, editFolder]() {
        QString dir = QFileDialog::getExistingDirectory(&dlg, QObject::tr("Select Category Folder"), editFolder->text());
        if (!dir.isEmpty()) editFolder->setText(dir);
    });
    folderLayout->addWidget(editFolder, 1);
    folderLayout->addWidget(btnBrowse);
    field(QObject::tr("SAVE &FOLDER"), editFolder, folderLayout);
    layout->addStretch(1);
    outer->addWidget(body, 1);

    auto *footer = new QFrame(&dlg);
    footer->setProperty("dfFooter", true);
    auto *btnLayout = new QHBoxLayout(footer);
    btnLayout->setContentsMargins(22, 14, 22, 14);
    btnLayout->setSpacing(10);
    btnLayout->addStretch();
    auto *btnCancel = new QPushButton(QObject::tr("Cancel"), footer);
    btnCancel->setObjectName(QStringLiteral("btnCancel"));
    auto *btnOk = new QPushButton(QObject::tr("Save category"), footer);
    btnOk->setProperty("accent", true); // the dialog's main action (P13-3)
    btnOk->setObjectName(QStringLiteral("btnSave"));
    btnOk->setDefault(true);
    btnLayout->addWidget(btnCancel);
    btnLayout->addWidget(btnOk);
    outer->addWidget(footer);

    QObject::connect(btnOk, &QPushButton::clicked, &dlg, &QDialog::accept);
    QObject::connect(btnCancel, &QPushButton::clicked, &dlg, &QDialog::reject);

    if (dlg.exec() != QDialog::Accepted) return false;

    QString name = editName->text().trimmed();
    if (name.isEmpty()) {
        QMessageBox::warning(parent, QObject::tr("Invalid Name"), QObject::tr("Category name cannot be empty."));
        return false;
    }

    cat.name = name;
    cat.folder = editFolder->text().trimmed();
    cat.extensions.clear();
    QStringList rawExts = editExt->text().split(QRegularExpression("[,\\s]+"), Qt::SkipEmptyParts);
    for (QString e : rawExts) {
        e = e.trimmed().toLower();
        if (e.startsWith('.')) e = e.mid(1);
        if (!e.isEmpty() && !cat.extensions.contains(e)) {
            cat.extensions.append(e);
        }
    }
    return true;
}

void CategoryTreeView::onAddCategory()
{
    CustomCategory cat;
    if (showCategoryDialog(this, tr("Add Category"), cat)) {
        CategoryManager::instance().addCategory(cat);
        saveCategoriesToSettings();
        populateTree();
    }
}

void CategoryTreeView::onEditCategory()
{
    auto items = selectedItems();
    if (items.isEmpty()) return;
    QString key = items.first()->data(0, Qt::UserRole).toString();

    const auto& customs = CategoryManager::instance().customCategories();
    auto it = std::find_if(customs.begin(), customs.end(), [&](const CustomCategory& c) {
        return c.name.toLower() == key;
    });
    if (it == customs.end()) return;

    CustomCategory cat = *it;
    if (showCategoryDialog(this, tr("Edit Category"), cat)) {
        int idx = static_cast<int>(std::distance(customs.begin(), it));
        CategoryManager::instance().updateCategory(idx, cat);
        saveCategoriesToSettings();
        populateTree();
    }
}

void CategoryTreeView::onDeleteCategory()
{
    auto items = selectedItems();
    if (items.isEmpty()) return;
    QString key = items.first()->data(0, Qt::UserRole).toString();

    auto reply = QMessageBox::question(
        this,
        tr("Delete Category"),
        tr("Are you sure you want to delete this category?"),
        QMessageBox::Yes | QMessageBox::No
    );
    if (reply == QMessageBox::Yes) {
        CategoryManager::instance().removeCategoryByName(key);
        saveCategoriesToSettings();
        populateTree();
    }
}

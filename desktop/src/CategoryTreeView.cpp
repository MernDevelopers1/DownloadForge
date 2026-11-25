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
#include <QTreeWidgetItemIterator>
#include <QPainter>
#include <QStyledItemDelegate>
#include <QMessageBox>
#include <algorithm>

// Phase 13 (P13-1): tree icons from design/icons, tinted from the tokens; the name is kept on the
// item (IconRole) so a theme switch re-tints it.
static constexpr int IconRole = Qt::UserRole + 2;

namespace {
// Paints the row as the style sheet says, then its count on the right in muted mono.
class CountDelegate : public QStyledItemDelegate {
public:
    using QStyledItemDelegate::QStyledItemDelegate;
    void paint(QPainter* p, const QStyleOptionViewItem& option, const QModelIndex& index) const override
    {
        QStyledItemDelegate::paint(p, option, index);
        const QVariant count = index.data(CategoryTreeView::CountRole);
        if (!count.isValid()) return;
        QFont f = option.font;
        f.setFamilies({QString::fromLatin1(ThemeTokens::kFontMono), QStringLiteral("monospace")});
        f.setPixelSize(12);
        p->save();
        p->setFont(f);
        p->setPen(QColor(currentThemeColours().muted));
        p->drawText(option.rect.adjusted(0, 0, -12, 0), Qt::AlignRight | Qt::AlignVCenter, QString::number(count.toInt()));
        p->restore();
    }
};
} // namespace
static void setTreeIcon(QTreeWidgetItem* item, const char* name)
{
    item->setData(0, IconRole, QString::fromLatin1(name));
    item->setIcon(0, themedIcon(QString::fromLatin1(name)));
}

CategoryTreeView::CategoryTreeView(QWidget *parent)
    : QTreeWidget(parent)
{
    setHeaderHidden(true);
    setColumnCount(1);
    setAnimated(true);
    setContextMenuPolicy(Qt::CustomContextMenu);
    setObjectName(QStringLiteral("categoryTree"));
    setItemDelegate(new CountDelegate(this));
    setIndentation(16);
    setRootIsDecorated(false);
    setFrameShape(QFrame::NoFrame);
    setIconSize(QSize(18, 18));
    populateTree();

    connect(this, &QTreeWidget::itemSelectionChanged, this, &CategoryTreeView::onItemSelectionChanged);
    connect(this, &QTreeWidget::customContextMenuRequested, this, &CategoryTreeView::onContextMenu);
    connect(ThemeNotifier::instance(), &ThemeNotifier::changed, this, [this]() {
        for (QTreeWidgetItemIterator it(this); *it; ++it) {
            const QString name = (*it)->data(0, IconRole).toString();
            if (!name.isEmpty()) (*it)->setIcon(0, themedIcon(name));
        }
    });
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

    // 1. All Downloads (Root)
    auto *allDownloads = new QTreeWidgetItem(this, QStringList(tr("All Downloads")));
    setTreeIcon(allDownloads, "all");
    allDownloads->setData(0, Qt::UserRole, "all");

    // Standard Built-in Categories
    struct CatDef {
        const char* name;
        const char* key;
        const char* icon;
    } builtins[] = {
        {"Compressed", "compressed", "compressed"},
        {"Documents", "documents", "documents"},
        {"Music", "music", "music"},
        {"Programs", "programs", "programs"},
        {"Video", "video", "video"},
        {"Other", "other", "file"}
    };

    QTreeWidgetItem *itemToSelect = allDownloads;

    for (const auto& cat : builtins) {
        auto *item = new QTreeWidgetItem(allDownloads, QStringList(cat.name));
        setTreeIcon(item, cat.icon);
        item->setData(0, Qt::UserRole, cat.key);
        item->setData(0, Qt::UserRole + 1, false); // isCustom = false
        if (cat.key == currentKey) itemToSelect = item;
    }

    // User-Defined Custom Categories
    const auto& customs = CategoryManager::instance().customCategories();
    for (const auto& c : customs) {
        auto *item = new QTreeWidgetItem(allDownloads, QStringList(c.name));
        setTreeIcon(item, "folder");
        item->setData(0, Qt::UserRole, c.name.toLower());
        item->setData(0, Qt::UserRole + 1, true); // isCustom = true
        item->setToolTip(0, tr("Extensions: %1\nFolder: %2").arg(c.extensions.join(", "), c.folder));
        if (c.name.toLower() == currentKey) itemToSelect = item;
    }

    allDownloads->setExpanded(true);

    // 2. Unfinished
    auto *unfinished = new QTreeWidgetItem(this, QStringList(tr("Unfinished")));
    setTreeIcon(unfinished, "unfinished");
    unfinished->setData(0, Qt::UserRole, "unfinished");
    if (currentKey == "unfinished") itemToSelect = unfinished;

    // 3. Finished
    auto *finished = new QTreeWidgetItem(this, QStringList(tr("Finished")));
    setTreeIcon(finished, "finished");
    finished->setData(0, Qt::UserRole, "finished");
    if (currentKey == "finished") itemToSelect = finished;

    // 4. Queues
    auto *queues = new QTreeWidgetItem(this, QStringList(tr("Queues")));
    setTreeIcon(queues, "queues");
    queues->setData(0, Qt::UserRole, "queues");
    if (currentKey == "queues") itemToSelect = queues;

    auto *mainQueue = new QTreeWidgetItem(queues, QStringList(tr("Main download queue")));
    setTreeIcon(mainQueue, "download");
    mainQueue->setData(0, Qt::UserRole, "queue_main");
    if (currentKey == "queue_main") itemToSelect = mainQueue;

    auto *syncQueue = new QTreeWidgetItem(queues, QStringList(tr("Synchronization queue")));
    setTreeIcon(syncQueue, "schedule");
    syncQueue->setData(0, Qt::UserRole, "queue_sync");
    if (currentKey == "queue_sync") itemToSelect = syncQueue;

    queues->setExpanded(true);

    setCurrentItem(itemToSelect);
    setCounts(m_counts);
}

void CategoryTreeView::setCounts(const QHash<QString, int>& counts)
{
    m_counts = counts;
    for (QTreeWidgetItemIterator it(this); *it; ++it) {
        const QString key = (*it)->data(0, Qt::UserRole).toString();
        if (key == QLatin1String("queues") || key.startsWith(QLatin1String("queue_"))) continue;
        (*it)->setData(0, CountRole, counts.value(key, 0));
    }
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

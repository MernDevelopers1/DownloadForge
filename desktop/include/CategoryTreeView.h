#ifndef CATEGORYTREEVIEW_H
#define CATEGORYTREEVIEW_H

#include <QHash>
#include <QTreeWidget>
#include <QString>
#include "Categories.h"
#include <downloadforge.h>

class CategoryTreeView : public QTreeWidget {
    Q_OBJECT

public:
    explicit CategoryTreeView(QWidget *parent = nullptr);
    ~CategoryTreeView() override = default;

    void setEngineHandle(df_engine_handle_t engine);
    void reloadCategories();

    // Board "Desktop": each row shows how many downloads it holds (keyed like Qt::UserRole:
    // "all", "video", ..., "unfinished", "finished", a custom category's lower-case name).
    static constexpr int CountRole = Qt::UserRole + 3;
    void setCounts(const QHash<QString, int>& counts);

signals:
    void categorySelected(const QString& category);

private slots:
    void onItemSelectionChanged();
    void onContextMenu(const QPoint& pos);
    void onAddCategory();
    void onEditCategory();
    void onDeleteCategory();

private:
    void populateTree();
    void saveCategoriesToSettings();

    df_engine_handle_t m_engineHandle{nullptr};
    QHash<QString, int> m_counts; // kept so a rebuilt tree shows them again
};

#endif // CATEGORYTREEVIEW_H

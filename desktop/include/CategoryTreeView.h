#ifndef CATEGORYTREEVIEW_H
#define CATEGORYTREEVIEW_H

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
};

#endif // CATEGORYTREEVIEW_H

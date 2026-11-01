#ifndef CATEGORYTREEVIEW_H
#define CATEGORYTREEVIEW_H

#include <QTreeWidget>
#include <QString>

class CategoryTreeView : public QTreeWidget {
    Q_OBJECT

public:
    explicit CategoryTreeView(QWidget *parent = nullptr);
    ~CategoryTreeView() override = default;

signals:
    void categorySelected(const QString& category);

private slots:
    void onItemSelectionChanged();

private:
    void populateTree();
};

#endif // CATEGORYTREEVIEW_H

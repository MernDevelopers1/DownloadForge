#pragma once

#include <QWidget>
#include <QLabel>
#include <QDragEnterEvent>
#include <QDropEvent>

class DropTargetWindow : public QWidget {
    Q_OBJECT

public:
    explicit DropTargetWindow(QWidget* parent = nullptr);

signals:
    void urlsDropped(const QStringList& urls);

protected:
    void dragEnterEvent(QDragEnterEvent* event) override;
    void dragMoveEvent(QDragMoveEvent* event) override;
    void dropEvent(QDropEvent* event) override;
    void mousePressEvent(QMouseEvent* event) override;
    void mouseMoveEvent(QMouseEvent* event) override;

private:
    QPoint m_dragPosition;
    QLabel* m_label = nullptr;
};

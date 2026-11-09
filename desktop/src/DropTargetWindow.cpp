#include <QRegularExpression>
#include "DropTargetWindow.h"
#include <QVBoxLayout>
#include <QMimeData>
#include <QPainter>
#include <QUrl>

DropTargetWindow::DropTargetWindow(QWidget* parent)
    : QWidget(parent, Qt::Window | Qt::FramelessWindowHint | Qt::WindowStaysOnTopHint | Qt::Tool)
{
    setAttribute(Qt::WA_TranslucentBackground);
    setAcceptDrops(true);
    resize(120, 80);

    auto* layout = new QVBoxLayout(this);
    layout->setContentsMargins(4, 4, 4, 4);

    m_label = new QLabel(tr("Drop URLs\nHere"), this);
    m_label->setAlignment(Qt::AlignCenter);
    m_label->setStyleSheet(
        "QLabel {"
        "  background-color: rgba(13, 17, 23, 210);"
        "  color: #00E5FF;"
        "  border: 2px dashed #00E5FF;"
        "  border-radius: 8px;"
        "  font-weight: bold;"
        "  font-size: 11px;"
        "}"
    );
    layout->addWidget(m_label);
}

void DropTargetWindow::dragEnterEvent(QDragEnterEvent* event) {
    if (event->mimeData()->hasUrls() || event->mimeData()->hasText()) {
        event->acceptProposedAction();
        m_label->setStyleSheet(
            "QLabel {"
            "  background-color: rgba(0, 229, 255, 40);"
            "  color: #FF9100;"
            "  border: 2px solid #FF9100;"
            "  border-radius: 8px;"
            "  font-weight: bold;"
            "  font-size: 11px;"
            "}"
        );
    }
}

void DropTargetWindow::dragMoveEvent(QDragMoveEvent* event) {
    if (event->mimeData()->hasUrls() || event->mimeData()->hasText()) {
        event->acceptProposedAction();
    }
}

void DropTargetWindow::dropEvent(QDropEvent* event) {
    QStringList urls;
    if (event->mimeData()->hasUrls()) {
        for (const QUrl& u : event->mimeData()->urls()) {
            urls.append(u.toString());
        }
    } else if (event->mimeData()->hasText()) {
        for (const QString& line : event->mimeData()->text().split(QRegularExpression("[\r\n]+"))) {
            QString t = line.trimmed();
            if (t.startsWith("http://", Qt::CaseInsensitive) ||
                t.startsWith("https://", Qt::CaseInsensitive) ||
                t.startsWith("ftp://", Qt::CaseInsensitive)) {
                urls.append(t);
            }
        }
    }

    m_label->setStyleSheet(
        "QLabel {"
        "  background-color: rgba(13, 17, 23, 210);"
        "  color: #00E5FF;"
        "  border: 2px dashed #00E5FF;"
        "  border-radius: 8px;"
        "  font-weight: bold;"
        "  font-size: 11px;"
        "}"
    );

    if (!urls.isEmpty()) {
        event->acceptProposedAction();
        emit urlsDropped(urls);
    }
}

void DropTargetWindow::mousePressEvent(QMouseEvent* event) {
    if (event->button() == Qt::LeftButton) {
        m_dragPosition = event->globalPosition().toPoint() - frameGeometry().topLeft();
        event->accept();
    }
}

void DropTargetWindow::mouseMoveEvent(QMouseEvent* event) {
    if (event->buttons() & Qt::LeftButton) {
        move(event->globalPosition().toPoint() - m_dragPosition);
        event->accept();
    }
}

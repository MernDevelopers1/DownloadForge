#include <QRegularExpression>
#include "DropTargetWindow.h"
#include <QVBoxLayout>
#include <QMimeData>
#include <QPainter>
#include <QStyle>
#include <QUrl>

namespace {
// The drop label's look comes from the app style sheet (QLabel[dfDrop=...]), P13-3.
void setThemeDrop(QLabel* label, const char* state)
{
    label->setProperty("dfDrop", QString::fromLatin1(state));
    label->style()->unpolish(label);
    label->style()->polish(label);
    label->update();
}
} // namespace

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
    setThemeDrop(m_label, "idle");
    layout->addWidget(m_label);
}

void DropTargetWindow::dragEnterEvent(QDragEnterEvent* event) {
    if (event->mimeData()->hasUrls() || event->mimeData()->hasText()) {
        event->acceptProposedAction();
        setThemeDrop(m_label, "over");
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

    setThemeDrop(m_label, "idle");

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

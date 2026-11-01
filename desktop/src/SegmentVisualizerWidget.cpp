#include "SegmentVisualizerWidget.h"
#include <QPainter>
#include <QPaintEvent>
#include <QLinearGradient>

SegmentVisualizerWidget::SegmentVisualizerWidget(QWidget *parent)
    : QWidget(parent)
{
    setMinimumHeight(44);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
}

void SegmentVisualizerWidget::updateSegments(uint64_t totalBytes, const std::vector<VisualizerSegment>& segments)
{
    m_totalBytes = totalBytes;
    m_segments = segments;
    update();
}

void SegmentVisualizerWidget::reset()
{
    m_totalBytes = 0;
    m_segments.clear();
    update();
}

QSize SegmentVisualizerWidget::sizeHint() const
{
    return QSize(400, 48);
}

void SegmentVisualizerWidget::paintEvent(QPaintEvent *event)
{
    Q_UNUSED(event);

    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing, true);

    const int w = width();
    const int h = height();

    // Dark cyber-industrial track background
    painter.setPen(QColor(48, 54, 61));
    painter.setBrush(QColor(22, 27, 34));
    painter.drawRoundedRect(1, 1, w - 2, h - 2, 4, 4);

    if (m_totalBytes == 0 || m_segments.empty()) {
        // Draw empty idle placeholder
        painter.setPen(QColor(139, 148, 158));
        painter.drawText(rect(), Qt::AlignCenter, "No active connections");
        return;
    }

    const double total = static_cast<double>(m_totalBytes);
    const int barY = 4;
    const int barH = h - 8;
    const int usableW = w - 8;

    for (const auto& seg : m_segments) {
        if (seg.start > seg.end || seg.end >= m_totalBytes) {
            continue;
        }

        // Slot width calculation based on skill specification:
        // SlotWidth = (End - Start + 1) / Total * Width
        const double segSpan = static_cast<double>(seg.end - seg.start + 1);
        const double slotStartX = 4.0 + (static_cast<double>(seg.start) / total) * usableW;
        const double slotWidth = std::max(2.0, (segSpan / total) * usableW);

        // Fill width within slot:
        // FillWidth = Downloaded / Span * slotWidth
        const double fillRatio = std::min(1.0, static_cast<double>(seg.downloaded) / segSpan);
        const double fillWidth = slotWidth * fillRatio;

        // Draw slot boundary container (subtle divider)
        painter.setPen(QColor(56, 139, 253, 60));
        painter.setBrush(QColor(13, 17, 23, 160));
        painter.drawRect(QRectF(slotStartX, barY, slotWidth, barH));

        if (fillWidth > 0.0) {
            // Gradient fill (Electric Cyan to Neon Blue, or Cyber Green when done)
            QLinearGradient grad(slotStartX, barY, slotStartX, barY + barH);
            if (seg.done || fillRatio >= 0.999) {
                grad.setColorAt(0.0, QColor(63, 185, 80));   // Cyber Green
                grad.setColorAt(1.0, QColor(35, 134, 54));
            } else {
                grad.setColorAt(0.0, QColor(0, 229, 255));   // Electric Cyan (#00E5FF)
                grad.setColorAt(1.0, QColor(0, 136, 255));   // Plasma Blue (#0088FF)
            }

            painter.setPen(Qt::NoPen);
            painter.setBrush(grad);
            painter.drawRect(QRectF(slotStartX, barY, fillWidth, barH));
        }

        // Draw small connection index badge if slot is wide enough
        if (slotWidth > 28.0) {
            painter.setPen(QColor(240, 246, 252));
            QFont font = painter.font();
            font.setPointSize(8);
            painter.setFont(font);
            painter.drawText(
                QRectF(slotStartX, barY, slotWidth, barH),
                Qt::AlignCenter,
                QString::number(seg.index + 1)
            );
        }
    }
}

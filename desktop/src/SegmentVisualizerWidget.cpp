#include "SegmentVisualizerWidget.h"
#include <QPainter>
#include <QPaintEvent>
#include "AppTheme.h"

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

    // P13-3: the canvas segment bar. Track = raised, waiting slot = border, a slot in progress
    // fills with `active`, a finished one with `primary`. Colours are read at paint time.
    const ThemeTokens::Colours& c = currentThemeColours();
    painter.setPen(QColor(c.border));
    painter.setBrush(QColor(c.raised));
    painter.drawRoundedRect(1, 1, w - 2, h - 2, 4, 4);

    if (m_totalBytes == 0 || m_segments.empty()) {
        // Draw empty idle placeholder
        painter.setPen(QColor(c.muted));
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
        painter.setPen(QColor(c.raised));
        painter.setBrush(QColor(c.border));
        painter.drawRect(QRectF(slotStartX, barY, slotWidth, barH));

        const bool finished = seg.done || fillRatio >= 0.999;
        const QColor fill(finished ? c.primary : c.active);
        if (fillWidth > 0.0) {
            painter.setPen(Qt::NoPen);
            painter.setBrush(fill);
            painter.drawRect(QRectF(slotStartX, barY, fillWidth, barH));
        }

        // Draw small connection index badge if slot is wide enough
        if (slotWidth > 28.0) {
            // The number sits on the fill once it covers the slot's middle.
            const QColor onFill(fill.lightnessF() > 0.6 ? c.backgroundDeep : c.onPrimary);
            painter.setPen(fillRatio >= 0.5 ? onFill : QColor(c.text));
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

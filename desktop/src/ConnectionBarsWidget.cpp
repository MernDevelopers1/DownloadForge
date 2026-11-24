#include "ConnectionBarsWidget.h"
#include "AppTheme.h"

#include <QPainter>
#include <QPainterPath>
#include <algorithm>

ConnectionBarsWidget::ConnectionBarsWidget(QWidget* parent) : QWidget(parent)
{
    setMinimumHeight(44);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    setAccessibleName(tr("Connections"));
}

void ConnectionBarsWidget::updateSegments(uint64_t, const std::vector<VisualizerSegment>& segments)
{
    m_segments = segments;
    std::sort(m_segments.begin(), m_segments.end(),
              [](const VisualizerSegment& a, const VisualizerSegment& b) { return a.index < b.index; });
    setAccessibleDescription(tr("%n connection(s)", nullptr, columnCount()));
    update();
}

void ConnectionBarsWidget::paintEvent(QPaintEvent*)
{
    const ThemeTokens::Colours& c = currentThemeColours();
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);
    p.setPen(Qt::NoPen);
    const int n = columnCount();
    if (n == 0) {
        p.setBrush(QColor(c.border));
        p.drawRoundedRect(rect(), 4, 4);
        return;
    }
    const double gap = n > 1 ? 3.0 : 0.0;
    const double colW = (width() - gap * (n - 1)) / n;
    for (int i = 0; i < n; ++i) {
        const VisualizerSegment& s = m_segments[static_cast<size_t>(i)];
        const QRectF col(i * (colW + gap), 0, colW, height());
        QPainterPath clip;
        clip.addRoundedRect(col, 4, 4);
        p.save();
        p.setClipPath(clip);
        p.fillRect(col, QColor(c.border));
        const double span = s.end >= s.start ? static_cast<double>(s.end - s.start + 1) : 0.0;
        const double ratio = s.done ? 1.0 : (span > 0 ? std::min(1.0, s.downloaded / span) : 0.0);
        if (ratio > 0.0) {
            const double h = col.height() * ratio;
            p.fillRect(QRectF(col.left(), col.bottom() - h, col.width(), h),
                       QColor(ratio >= 0.999 ? c.primary : c.secondary));
        }
        p.restore();
    }
}

QSize ConnectionBarsWidget::sizeHint() const
{
    return {480, 44};
}

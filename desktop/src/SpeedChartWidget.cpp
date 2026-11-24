#include "SpeedChartWidget.h"
#include "AppTheme.h"

#include <QPainter>
#include <QPainterPath>
#include <algorithm>

SpeedChartWidget::SpeedChartWidget(QWidget* parent) : QWidget(parent)
{
    setMinimumHeight(56);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    setAccessibleName(tr("Speed, last 60 seconds"));
}

void SpeedChartWidget::addSample(qint64 msecs, uint64_t bytesPerSec)
{
    m_samples.emplace_back(msecs, bytesPerSec);
    while (!m_samples.empty() && m_samples.front().first < msecs - kWindowMs) m_samples.pop_front();
    update();
}

void SpeedChartWidget::paintEvent(QPaintEvent*)
{
    const ThemeTokens::Colours& c = currentThemeColours();
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);
    const QRectF area = QRectF(rect()).adjusted(1, 2, -1, -1);
    // Baseline, so an empty chart still reads as a chart.
    p.setPen(QPen(QColor(c.border), 1));
    p.drawLine(area.bottomLeft(), area.bottomRight());
    if (m_samples.empty()) return;

    const qint64 newest = m_samples.back().first;
    uint64_t top = 1;
    for (const auto& s : m_samples) top = std::max(top, s.second);
    const auto point = [&](const std::pair<qint64, uint64_t>& s) {
        const double x = area.right() - (newest - s.first) * area.width() / kWindowMs;
        const double y = area.bottom() - (static_cast<double>(s.second) / top) * area.height() * 0.9;
        return QPointF(x, y);
    };
    QPainterPath line;
    line.moveTo(point(m_samples.front()));
    for (size_t i = 1; i < m_samples.size(); ++i) line.lineTo(point(m_samples[i]));
    if (m_samples.size() == 1) line.lineTo(QPointF(area.right(), point(m_samples.front()).y()));

    QPainterPath fill = line;
    fill.lineTo(QPointF(fill.currentPosition().x(), area.bottom()));
    fill.lineTo(QPointF(point(m_samples.front()).x(), area.bottom()));
    fill.closeSubpath();
    QColor wash(c.primary);
    wash.setAlphaF(0.18);
    p.fillPath(fill, wash);
    p.setPen(QPen(QColor(c.active), 2, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(Qt::NoBrush);
    p.drawPath(line);
}

QSize SpeedChartWidget::sizeHint() const
{
    return {480, 70};
}

#pragma once

#include <QWidget>
#include <cstdint>
#include <deque>
#include <utility>

// P13-3 (board "Progress"): the live speed over the last 60 seconds, an `active` line over a
// light `primary` fill.
class SpeedChartWidget : public QWidget {
    Q_OBJECT

public:
    explicit SpeedChartWidget(QWidget* parent = nullptr);

    // A sample at `msecs` (any monotonic clock in milliseconds); samples older than 60 s before
    // the newest one are dropped.
    void addSample(qint64 msecs, uint64_t bytesPerSec);
    int sampleCount() const { return static_cast<int>(m_samples.size()); }

    static constexpr qint64 kWindowMs = 60'000;

protected:
    void paintEvent(QPaintEvent* event) override;
    QSize sizeHint() const override;

private:
    std::deque<std::pair<qint64, uint64_t>> m_samples;
};

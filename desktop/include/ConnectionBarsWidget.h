#pragma once

#include <QWidget>
#include <vector>
#include "SegmentVisualizerWidget.h"

// P13-3 (board "Progress"): one vertical bar per connection, filled from the bottom by how much
// of its segment is done. Finished = primary, in progress = secondary, empty = border.
class ConnectionBarsWidget : public QWidget {
    Q_OBJECT

public:
    explicit ConnectionBarsWidget(QWidget* parent = nullptr);

    void updateSegments(uint64_t totalBytes, const std::vector<VisualizerSegment>& segments);
    int columnCount() const { return static_cast<int>(m_segments.size()); }

protected:
    void paintEvent(QPaintEvent* event) override;
    QSize sizeHint() const override;

private:
    std::vector<VisualizerSegment> m_segments;
};

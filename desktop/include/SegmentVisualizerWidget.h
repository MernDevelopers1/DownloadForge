#ifndef SEGMENTVISUALIZERWIDGET_H
#define SEGMENTVISUALIZERWIDGET_H

#include <QWidget>
#include <vector>
#include <cstdint>
#include "downloadforge.h"

struct VisualizerSegment {
    uint32_t index;
    uint64_t start;
    uint64_t end;
    uint64_t downloaded;
    bool done;
};

class SegmentVisualizerWidget : public QWidget {
    Q_OBJECT

public:
    explicit SegmentVisualizerWidget(QWidget *parent = nullptr);
    ~SegmentVisualizerWidget() override = default;

    void updateSegments(uint64_t totalBytes, const std::vector<VisualizerSegment>& segments);
    void reset();

protected:
    void paintEvent(QPaintEvent *event) override;
    QSize sizeHint() const override;

private:
    uint64_t m_totalBytes{0};
    std::vector<VisualizerSegment> m_segments;
};

#endif // SEGMENTVISUALIZERWIDGET_H

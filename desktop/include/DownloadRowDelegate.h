#ifndef DOWNLOADROWDELEGATE_H
#define DOWNLOADROWDELEGATE_H

// Phase 13 (P13-2, board "Desktop"): paints every cell of the downloads list. A row is one rounded
// band (selection = `selection`, hover = `raised`); the name cell starts with a checkbox (the row's
// selection) and the category icon, then the name over its category; the status cell shows the
// status text over a 16-block mini segment bar (finished = primary, in progress = secondary,
// waiting = border); sizes, rates and dates are muted mono. Colours are read at paint time.

#include <QStyledItemDelegate>

class DownloadRowDelegate : public QStyledItemDelegate {
    Q_OBJECT

public:
    using QStyledItemDelegate::QStyledItemDelegate;
    static constexpr int kRowHeight = 60;
    static constexpr int kCheckboxWidth = 34; // the click area that toggles the row (DownloadsTableView)

    // Where the mini segment bar sits inside a status cell.
    static QRect segmentBarRect(const QRect& cell);

    void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override;
    QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override;
};

#endif // DOWNLOADROWDELEGATE_H

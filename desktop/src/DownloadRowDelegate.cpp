#include "DownloadRowDelegate.h"
#include "AppTheme.h"
#include "Categories.h"
#include "DownloadsTableModel.h"

#include <QAbstractItemView>
#include <QHeaderView>
#include <QPainter>
#include <QPainterPath>
#include <QTableView>

namespace {

QFont monoFont(const QFont& base, int px)
{
    QFont f = base;
    f.setFamilies({QString::fromLatin1(ThemeTokens::kFontMono), QStringLiteral("monospace")});
    f.setPixelSize(px);
    f.setWeight(QFont::Medium);
    return f;
}

} // namespace

QRect DownloadRowDelegate::segmentBarRect(const QRect& cell)
{
    // 16 blocks of equal width under the status text.
    const int w = qMax(32, qMin(cell.width() - 16, 160)) / 16 * 16;
    return QRect(cell.left() + 8, cell.center().y() + 6, w, 6);
}

QSize DownloadRowDelegate::sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const
{
    QSize s = QStyledItemDelegate::sizeHint(option, index);
    s.setHeight(kRowHeight);
    return s;
}

void DownloadRowDelegate::paint(QPainter* p, const QStyleOptionViewItem& option, const QModelIndex& index) const
{
    const ThemeTokens::Colours& c = currentThemeColours();
    const auto* table = qobject_cast<const QTableView*>(option.widget);
    p->save();
    p->setRenderHint(QPainter::Antialiasing, true);

    // The row band: rounded at the first and last visible columns.
    const bool selected = option.state & QStyle::State_Selected;
    const bool hover = option.state & QStyle::State_MouseOver;
    if (selected || hover) {
        QRectF band = QRectF(option.rect).adjusted(0, 3, 0, -3);
        bool first = true, last = true;
        if (table) {
            const QHeaderView* h = table->horizontalHeader();
            const int visual = h->visualIndex(index.column());
            for (int v = 0; v < visual; ++v) if (!h->isSectionHidden(h->logicalIndex(v))) first = false;
            for (int v = visual + 1; v < h->count(); ++v) if (!h->isSectionHidden(h->logicalIndex(v))) last = false;
        }
        const qreal r = ThemeTokens::kRadiusControl;
        QPainterPath path;
        path.addRoundedRect(band.adjusted(first ? 6 : -r, 0, last ? -6 : r, 0), r, r);
        p->setClipRect(option.rect);
        p->fillPath(path, QColor(selected ? c.selection : c.raised));
        p->setClipping(false);
    }

    const int column = index.column();
    const QString text = index.data(Qt::DisplayRole).toString();
    QRect r = option.rect.adjusted(8, 0, -8, 0);

    if (column == DownloadsTableModel::ColFileName) {
        // Checkbox (the row's selection), category icon, name over category.
        const QRectF box(r.left() + 6, r.center().y() - 9, 18, 18);
        QPainterPath boxPath;
        boxPath.addRoundedRect(box, 4, 4);
        if (selected) {
            p->fillPath(boxPath, QColor(c.primary));
            p->setPen(QPen(QColor(c.onPrimary), 2.2, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
            p->drawPolyline(QPolygonF{{box.left() + 4.5, box.center().y() + 0.5}, {box.left() + 8, box.bottom() - 4.5}, {box.right() - 4, box.top() + 5}});
        } else {
            p->setPen(QPen(QColor(c.muted), 1.2));
            p->drawPath(boxPath);
        }
        r.setLeft(r.left() + kCheckboxWidth);
        const QIcon icon = index.data(Qt::DecorationRole).value<QIcon>();
        if (!icon.isNull()) icon.paint(p, QRect(r.left(), r.center().y() - 10, 20, 20));
        r.setLeft(r.left() + 32);
        QFont nameFont = option.font;
        nameFont.setPixelSize(14);
        QFont catFont = option.font;
        catFont.setPixelSize(11);
        const QString category = categoryForFilename(text);
        p->setFont(nameFont);
        p->setPen(QColor(c.text));
        const int nameH = QFontMetrics(nameFont).height();
        p->drawText(QRect(r.left(), r.center().y() - nameH, r.width(), nameH), Qt::AlignLeft | Qt::AlignBottom,
                    QFontMetrics(nameFont).elidedText(text, Qt::ElideMiddle, r.width()));
        p->setFont(catFont);
        p->setPen(QColor(c.muted));
        p->drawText(QRect(r.left(), r.center().y() + 1, r.width(), QFontMetrics(catFont).height()), Qt::AlignLeft | Qt::AlignTop, category);
    } else if (column == DownloadsTableModel::ColStatus) {
        // Status text (its role colour), then the mini segment bar.
        QFont f = option.font;
        f.setPixelSize(13);
        p->setFont(f);
        const QVariant fg = index.data(Qt::ForegroundRole);
        p->setPen(fg.isValid() ? fg.value<QBrush>().color() : QColor(c.text));
        p->drawText(QRect(r.left(), r.top(), r.width(), r.height() / 2 + 2), Qt::AlignLeft | Qt::AlignBottom,
                    QFontMetrics(f).elidedText(text, Qt::ElideRight, r.width()));
        const QVariant raw = index.data(DownloadsTableModel::PercentRole);
        const double percent = raw.isValid() ? raw.toDouble() : 0.0;
        const int status = index.data(DownloadsTableModel::StatusRole).toInt();
        const QRect bar = segmentBarRect(option.rect);
        const int blockW = bar.width() / 16;
        const int full = status == 5 ? 16 : int(percent / 100.0 * 16);
        const bool active = status == 1 || status == 2 || status == 4 || status == 9;
        p->setPen(Qt::NoPen);
        for (int i = 0; i < 16; ++i) {
            const char* colour = i < full ? c.primary : (active && i < full + 2 ? c.secondary : c.border);
            p->setBrush(QColor(colour));
            p->drawRoundedRect(QRectF(bar.left() + i * blockW, bar.top(), blockW - 2, bar.height()), 2, 2);
        }
    } else {
        // Sizes, rates, time left, dates: muted mono; the description in the muted text font.
        const bool mono = column != DownloadsTableModel::ColDescription;
        p->setFont(mono ? monoFont(option.font, 12) : option.font);
        const QVariant fg = index.data(Qt::ForegroundRole);
        p->setPen(fg.isValid() ? fg.value<QBrush>().color() : QColor(column == DownloadsTableModel::ColSize ? c.text : c.muted));
        p->drawText(r, Qt::AlignLeft | Qt::AlignVCenter, QFontMetrics(p->font()).elidedText(text, Qt::ElideRight, r.width()));
    }
    p->restore();
}

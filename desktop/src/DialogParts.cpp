#include "DialogParts.h"
#include "AppTheme.h"

#include <QFrame>
#include <QHBoxLayout>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QVBoxLayout>

namespace DialogParts {

QFrame* header(QWidget* dialog, const QString& title, QHBoxLayout** row)
{
    auto* frame = new QFrame(dialog);
    frame->setProperty("dfHeader", true);
    auto* layout = new QHBoxLayout(frame);
    layout->setContentsMargins(22, 16, 22, 16);
    layout->setSpacing(12);
    auto* label = new QLabel(title, frame);
    label->setObjectName(QStringLiteral("lblTitle"));
    label->setProperty("dfTitle", true);
    label->setStyleSheet(QStringLiteral("font-size: 20px;"));
    layout->addWidget(label, 1);
    if (row) *row = layout;
    return frame;
}

QFrame* footer(QWidget* dialog, QHBoxLayout** row)
{
    auto* frame = new QFrame(dialog);
    frame->setProperty("dfFooter", true);
    auto* layout = new QHBoxLayout(frame);
    layout->setContentsMargins(22, 14, 22, 14);
    layout->setSpacing(10);
    *row = layout;
    return frame;
}

QLabel* caps(const QString& text, QWidget* buddy, QWidget* parent)
{
    auto* label = new QLabel(text, parent);
    label->setProperty("dfCaps", true);
    if (buddy) label->setBuddy(buddy);
    return label;
}

void field(QVBoxLayout* into, const QString& caption, QWidget* buddy, QLayout* row)
{
    auto* col = new QVBoxLayout();
    col->setSpacing(6);
    col->addWidget(caps(caption, buddy, into->parentWidget()));
    if (row) col->addLayout(row); else col->addWidget(buddy);
    into->addLayout(col);
}

} // namespace DialogParts

TwoLineDelegate::TwoLineDelegate(bool monoTitle, QObject* parent)
    : QStyledItemDelegate(parent), m_monoTitle(monoTitle)
{
}

void TwoLineDelegate::paint(QPainter* p, const QStyleOptionViewItem& option, const QModelIndex& index) const
{
    const ThemeTokens::Colours& c = currentThemeColours();
    p->save();
    p->setRenderHint(QPainter::Antialiasing, true);
    const QRectF r = QRectF(option.rect).adjusted(0, 1, 0, -1);
    const bool selected = option.state & QStyle::State_Selected;
    if (selected || (option.state & QStyle::State_MouseOver)) {
        QPainterPath path;
        path.addRoundedRect(r, ThemeTokens::kRadiusControl, ThemeTokens::kRadiusControl);
        p->fillPath(path, QColor(selected ? c.selection : c.raised));
        if (selected) {
            p->setClipPath(path);
            p->fillRect(QRectF(r.left(), r.top(), 3, r.height()), QColor(c.primary));
            p->setClipping(false);
        }
    }

    QFont titleFont = option.font;
    if (m_monoTitle) {
        titleFont.setFamilies({QString::fromLatin1(ThemeTokens::kFontMono), QStringLiteral("monospace")});
        titleFont.setPixelSize(13);
    } else {
        titleFont.setPixelSize(14);
    }
    titleFont.setWeight(QFont::Medium);
    QFont subFont = option.font;
    subFont.setFamilies({QString::fromLatin1(ThemeTokens::kFontMono), QStringLiteral("monospace")});
    subFont.setPixelSize(12);

    const QRect text = option.rect.adjusted(12, 8, -10, -8);
    const QString title = index.data(Qt::DisplayRole).toString();
    const QString sub = index.data(SubtitleRole).toString();
    p->setFont(titleFont);
    p->setPen(QColor(c.text));
    const int titleH = QFontMetrics(titleFont).height();
    p->drawText(QRect(text.left(), text.top(), text.width(), titleH), Qt::AlignLeft | Qt::AlignVCenter,
                QFontMetrics(titleFont).elidedText(title, Qt::ElideRight, text.width()));
    if (!sub.isEmpty()) {
        p->setFont(subFont);
        p->setPen(QColor(c.muted));
        p->drawText(QRect(text.left(), text.top() + titleH + 2, text.width(), QFontMetrics(subFont).height()),
                    Qt::AlignLeft | Qt::AlignVCenter,
                    QFontMetrics(subFont).elidedText(sub, Qt::ElideRight, text.width()));
    }
    p->restore();
}

QSize TwoLineDelegate::sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const
{
    Q_UNUSED(index);
    return QSize(option.rect.width(), 60);
}

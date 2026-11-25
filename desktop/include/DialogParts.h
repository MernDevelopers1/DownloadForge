#ifndef DIALOGPARTS_H
#define DIALOGPARTS_H

// Phase 13 (P13-3): pieces shared by the dialogs that follow the canvas boards. All colours come
// from the app style sheet (AppTheme.cpp) or, for painted parts, from currentThemeColours().

#include <QString>
#include <QStyledItemDelegate>

class QFrame;
class QHBoxLayout;
class QLabel;
class QLayout;
class QVBoxLayout;
class QWidget;

namespace DialogParts {

// The board header: a `dfHeader` frame holding the title (objectName "lblTitle", 20 px bold).
// `row` (optional) receives the header's row so a caller can add a caption on the right.
QFrame* header(QWidget* dialog, const QString& title, QHBoxLayout** row = nullptr);

// The board footer: a `dfFooter` frame; the caller adds its buttons to `*row`.
QFrame* footer(QWidget* dialog, QHBoxLayout** row);

// A caps label (`dfCaps`) naming `buddy` (the `&` mnemonic in `text` moves focus to it, and the
// buddy's accessible name comes from it).
QLabel* caps(const QString& text, QWidget* buddy, QWidget* parent);

// A caps label above `buddy` (or above `row` when the buddy sits in a row), added to `into`.
void field(QVBoxLayout* into, const QString& caption, QWidget* buddy, QLayout* row = nullptr);

} // namespace DialogParts

// Rows of a board side list (Scheduler queues, Site logins): the title, then a muted mono
// subtitle from SubtitleRole. The selected row is `selection` with a `primary` bar on its left.
class TwoLineDelegate : public QStyledItemDelegate {
public:
    static constexpr int SubtitleRole = Qt::UserRole + 40;
    TwoLineDelegate(bool monoTitle, QObject* parent);
    void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override;
    QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override;

private:
    bool m_monoTitle;
};

#endif // DIALOGPARTS_H

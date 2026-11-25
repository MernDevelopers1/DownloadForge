#include "NoticeDialog.h"
#include "AppTheme.h"
#include "DialogParts.h"
#include "DownloadsTableModel.h"

#include <QCheckBox>
#include <QDir>
#include <QFrame>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QVBoxLayout>

namespace {

// The warning tile of the "Download failed" board: a rounded square on `warningBg` with a
// triangle and "!" stroked in `warningText`.
class GlyphTile : public QWidget {
public:
    explicit GlyphTile(QWidget* parent) : QWidget(parent)
    {
        setObjectName(QStringLiteral("glyphTile"));
        setFixedSize(52, 52);
    }

protected:
    void paintEvent(QPaintEvent*) override
    {
        const ThemeTokens::Colours& c = currentThemeColours();
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        QPainterPath tile;
        tile.addRoundedRect(QRectF(rect()), 18, 18);
        p.fillPath(tile, QColor(c.warningBg));
        p.translate(13, 13); // a 26 px icon on a 24-unit grid
        p.scale(26.0 / 24.0, 26.0 / 24.0);
        p.setPen(QPen(QColor(c.warningText), 2.4, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        p.setBrush(Qt::NoBrush);
        p.drawPolygon(QPolygonF{{12, 3.6}, {21.4, 20}, {2.6, 20}});
        p.drawLine(QPointF(12, 9), QPointF(12, 13.5));
        p.drawPoint(QPointF(12, 16.8));
    }
};

} // namespace

NoticeDialog::NoticeDialog(const QString& title, const QString& message, QWidget* parent)
    : QDialog(parent)
{
    setWindowTitle(title);
    setMinimumWidth(480);
    auto* outer = new QVBoxLayout(this);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(0);

    auto* top = new QHBoxLayout();
    top->setContentsMargins(24, 22, 24, 10);
    top->setSpacing(16);
    m_glyph = new GlyphTile(this);
    m_glyph->hide();
    top->addWidget(m_glyph, 0, Qt::AlignTop);
    auto* texts = new QVBoxLayout();
    texts->setSpacing(6);
    auto* lblTitle = new QLabel(title, this);
    lblTitle->setObjectName(QStringLiteral("lblTitle"));
    lblTitle->setProperty("dfTitle", true);
    lblTitle->setStyleSheet(QStringLiteral("font-size: 21px;"));
    lblTitle->setWordWrap(true);
    texts->addWidget(lblTitle);
    auto* lblMessage = new QLabel(message, this);
    lblMessage->setObjectName(QStringLiteral("lblMessage"));
    lblMessage->setWordWrap(true);
    lblMessage->setStyleSheet(QStringLiteral("font-size: 14px;"));
    setThemeRole(lblMessage, "muted");
    texts->addWidget(lblMessage);
    top->addLayout(texts, 1);
    outer->addLayout(top);

    m_extras = new QVBoxLayout();
    m_extras->setContentsMargins(24, 4, 24, 16);
    m_extras->setSpacing(12);
    outer->addLayout(m_extras);
    outer->addStretch(1);

    auto* footerFrame = DialogParts::footer(this, &m_buttons);
    m_buttons->setContentsMargins(24, 16, 24, 16);
    outer->addWidget(footerFrame);
}

void NoticeDialog::setGlyph(Glyph glyph)
{
    m_glyph->setVisible(glyph != Glyph::None);
}

void NoticeDialog::setDetail(const QString& left, const QString& right)
{
    auto* card = new QFrame(this);
    card->setObjectName(QStringLiteral("detailCard"));
    card->setProperty("dfCard", true);
    auto* row = new QHBoxLayout(card);
    row->setContentsMargins(14, 12, 14, 12);
    auto* l = new QLabel(left, card);
    l->setObjectName(QStringLiteral("lblDetail"));
    l->setProperty("dfMono", true);
    l->setWordWrap(true);
    l->setTextInteractionFlags(Qt::TextSelectableByMouse);
    setThemeRole(l, "muted");
    row->addWidget(l, 1);
    if (!right.isEmpty()) {
        auto* r = new QLabel(right, card);
        r->setObjectName(QStringLiteral("lblDetailRight"));
        r->setProperty("dfMono", true);
        setThemeRole(r, "muted");
        row->addWidget(r, 0, Qt::AlignTop);
    }
    m_extras->addWidget(card);
}

QLineEdit* NoticeDialog::addField(const QString& caption, const QString& value, const QString& objectName)
{
    auto* edit = new QLineEdit(value, this);
    edit->setObjectName(objectName);
    edit->setStyleSheet(QStringLiteral("font-family: \"%1\", monospace; font-size: 12px;").arg(QLatin1String(ThemeTokens::kFontMono)));
    DialogParts::field(m_extras, caption, edit);
    return edit;
}

QLabel* NoticeDialog::addNote(const QString& text, const char* tone)
{
    auto* note = new QLabel(text, this);
    note->setObjectName(QStringLiteral("lblNote"));
    note->setWordWrap(true);
    note->setProperty("dfNote", QString::fromLatin1(tone));
    m_extras->addWidget(note);
    return note;
}

QCheckBox* NoticeDialog::addCheckBox(const QString& text, const QString& objectName)
{
    auto* box = new QCheckBox(text, this);
    box->setObjectName(objectName);
    box->setMinimumHeight(32);
    m_extras->addWidget(box);
    return box;
}

QPushButton* NoticeDialog::addButton(const QString& text, Role role, const QString& objectName, int stretch)
{
    if (!m_buttonsStarted && stretch == 0) m_buttons->addStretch(1);
    m_buttonsStarted = true;
    auto* b = new QPushButton(text, this);
    b->setObjectName(objectName);
    b->setAutoDefault(false);
    switch (role) {
    case Role::Normal: break;
    case Role::Accent:
        b->setProperty("accent", true);
        b->setDefault(true);
        break;
    case Role::Danger: b->setProperty("danger", true); break;
    case Role::DangerFilled: b->setProperty("dangerFill", true); break;
    }
    connect(b, &QPushButton::clicked, this, [this, b]() {
        m_clicked = b;
        accept();
    });
    m_buttons->addWidget(b, stretch);
    return b;
}

int NoticeDialog::askFileExists(QWidget* parent, const QString& name, const QString& dir, qint64 size)
{
    NoticeDialog dlg(tr("File already exists"),
                     tr("A file with this name is in %1. What should DownloadForge do?")
                         .arg(QDir::toNativeSeparators(dir)),
                     parent);
    dlg.setObjectName(QStringLiteral("fileExistsDialog"));
    dlg.setDetail(name, size >= 0 ? DownloadsTableModel::formatBytes(quint64(size)) : QString());
    auto* overwrite = dlg.addButton(tr("Overwrite"), Role::Danger, QStringLiteral("btnOverwrite"), 2);
    dlg.addButton(tr("Cancel"), Role::Normal, QStringLiteral("btnCancel"), 2);
    auto* keep = dlg.addButton(tr("Keep both"), Role::Accent, QStringLiteral("btnKeepBoth"), 3);
    if (dlg.exec() != QDialog::Accepted) return 0;
    if (dlg.clickedButton() == overwrite) return 1;
    if (dlg.clickedButton() == keep) return 2;
    return 0;
}

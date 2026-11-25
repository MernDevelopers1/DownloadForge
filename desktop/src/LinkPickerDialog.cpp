#include "LinkPickerDialog.h"
#include "AppTheme.h"
#include "Categories.h"
#include "DialogParts.h"

#include <QApplication>
#include <QButtonGroup>
#include <QFileInfo>
#include <QFrame>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QPainter>
#include <QPainterPath>
#include <QRegularExpression>
#include <QStyledItemDelegate>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>

namespace {

// Board "LinkPicker" rows: the name column starts with an extension badge (raised, warningText,
// mono), the address column is muted mono. Colours are read at paint time (theme switch).
class LinkRowDelegate : public QStyledItemDelegate {
public:
    using QStyledItemDelegate::QStyledItemDelegate;

    void paint(QPainter* p, const QStyleOptionViewItem& option, const QModelIndex& index) const override
    {
        QStyleOptionViewItem opt = option;
        initStyleOption(&opt, index);
        const QString text = opt.text;
        opt.text.clear();
        const QWidget* w = opt.widget;
        (w ? w->style() : QApplication::style())->drawControl(QStyle::CE_ItemViewItem, &opt, p, w);

        const ThemeTokens::Colours& c = currentThemeColours();
        p->save();
        p->setRenderHint(QPainter::Antialiasing, true);
        QRect r = option.rect.adjusted(4, 0, -6, 0);
        QFont mono = option.font;
        mono.setFamilies({QString::fromLatin1(ThemeTokens::kFontMono), QStringLiteral("monospace")});
        if (index.column() == 1) {
            QString ext = QFileInfo(QUrl(index.siblingAtColumn(2).data().toString()).path()).suffix().toUpper();
            if (ext.isEmpty() || ext.size() > 4) ext = QStringLiteral("LINK");
            const QRectF badge(r.left(), r.center().y() - 12, 40, 24);
            QPainterPath path;
            path.addRoundedRect(badge, 8, 8);
            p->fillPath(path, QColor(c.raised));
            QFont bf = mono;
            bf.setPixelSize(10);
            bf.setWeight(QFont::DemiBold);
            p->setFont(bf);
            p->setPen(QColor(c.warningText));
            p->drawText(badge, Qt::AlignCenter, ext);
            r.setLeft(r.left() + 52);
            QFont nf = option.font;
            nf.setPixelSize(14);
            p->setFont(nf);
            p->setPen(QColor(c.text));
            p->drawText(r, Qt::AlignLeft | Qt::AlignVCenter, QFontMetrics(nf).elidedText(text, Qt::ElideRight, r.width()));
        } else {
            mono.setPixelSize(12);
            p->setFont(mono);
            p->setPen(QColor(c.muted));
            p->drawText(r, Qt::AlignLeft | Qt::AlignVCenter, QFontMetrics(mono).elidedText(text, Qt::ElideMiddle, r.width()));
        }
        p->restore();
    }
};

// The board's chip for a built-in category name ("" = everything).
bool matchesKind(const QString& kind, const QString& filename)
{
    if (kind.isEmpty()) return true;
    const QString cat = categoryForFilename(filename);
    if (kind == QLatin1String("Media")) return cat == QLatin1String("Video") || cat == QLatin1String("Music");
    return cat == kind;
}

} // namespace

LinkPickerDialog::LinkPickerDialog(df_engine_handle_t engineHandle, QWidget *parent)
    : QDialog(parent)
    , m_engineHandle(engineHandle)
{
    setWindowTitle(tr("Download All Links - DownloadForge"));
    resize(700, 560);
    setupUi();
}

void LinkPickerDialog::setupUi()
{
    using namespace DialogParts;
    auto *mainLayout = new QVBoxLayout(this);
    mainLayout->setContentsMargins(0, 0, 0, 0);
    mainLayout->setSpacing(0);

    QHBoxLayout *headRow = nullptr;
    mainLayout->addWidget(header(this, tr("Download all links"), &headRow));
    m_lblFound = caps(QString(), nullptr, this);
    m_lblFound->setObjectName("lblFound");
    headRow->addWidget(m_lblFound);

    // Chips and the extra filters (extension list, regex, select buttons: kept, not on the board).
    auto *filters = new QFrame(this);
    filters->setProperty("dfHeader", true);
    auto *filterCol = new QVBoxLayout(filters);
    filterCol->setContentsMargins(20, 12, 20, 12);
    filterCol->setSpacing(10);
    auto *chipRow = new QHBoxLayout();
    chipRow->setSpacing(8);
    auto *chips = new QButtonGroup(this);
    chips->setExclusive(true);
    const struct { QString label; const char* kind; } kinds[] = {
        {tr("All"), ""}, {tr("Documents"), "Documents"}, {tr("Archives"), "Compressed"},
        {tr("Media"), "Media"}, {tr("Programs"), "Programs"},
    };
    for (const auto& k : kinds) {
        auto *chip = new QToolButton(filters);
        chip->setText(k.label);
        chip->setProperty("dfFilter", true);
        chip->setCheckable(true);
        chip->setChecked(*k.kind == '\0');
        chip->setFocusPolicy(Qt::StrongFocus);
        chips->addButton(chip);
        const QString kind = QLatin1String(k.kind);
        connect(chip, &QToolButton::clicked, this, [this, kind]() {
            m_kindFilter = kind;
            applyFilter();
        });
        chipRow->addWidget(chip);
    }
    chipRow->addStretch(1);
    filterCol->addLayout(chipRow);

    auto *filterLayout = new QHBoxLayout();
    filterLayout->setSpacing(8);
    m_editExtFilter = new QLineEdit(filters);
    m_editExtFilter->setObjectName("editExtFilter");
    m_editExtFilter->setPlaceholderText(tr("Extensions: zip, mp4, pdf"));
    m_editExtFilter->setAccessibleName(tr("Extension filter"));
    m_editRegexFilter = new QLineEdit(filters);
    m_editRegexFilter->setObjectName("editRegexFilter");
    m_editRegexFilter->setPlaceholderText(tr("Regex, e.g. .*\\.iso$"));
    m_editRegexFilter->setAccessibleName(tr("Regular expression filter"));
    m_btnSelectAll = new QPushButton(tr("All"), filters);
    m_btnSelectAll->setObjectName("btnSelectAll");
    m_btnSelectAll->setAccessibleName(tr("Select all"));
    m_btnDeselectAll = new QPushButton(tr("None"), filters);
    m_btnDeselectAll->setObjectName("btnDeselectAll");
    m_btnDeselectAll->setAccessibleName(tr("Select none"));
    m_btnInvert = new QPushButton(tr("Invert"), filters);
    m_btnInvert->setObjectName("btnInvert");
    m_btnInvert->setAccessibleName(tr("Invert selection"));
    filterLayout->addWidget(m_editExtFilter, 1);
    filterLayout->addWidget(m_editRegexFilter, 1);
    filterLayout->addWidget(m_btnSelectAll);
    filterLayout->addWidget(m_btnDeselectAll);
    filterLayout->addWidget(m_btnInvert);
    filterCol->addLayout(filterLayout);
    mainLayout->addWidget(filters);

    connect(m_editExtFilter, &QLineEdit::textChanged, this, &LinkPickerDialog::applyFilter);
    connect(m_editRegexFilter, &QLineEdit::textChanged, this, &LinkPickerDialog::applyFilter);
    connect(m_btnSelectAll, &QPushButton::clicked, this, &LinkPickerDialog::selectAll);
    connect(m_btnDeselectAll, &QPushButton::clicked, this, &LinkPickerDialog::deselectAll);
    connect(m_btnInvert, &QPushButton::clicked, this, &LinkPickerDialog::invertSelection);

    // One row per link: checkbox, badge + name, address.
    m_table = new QTableWidget(this);
    m_table->setObjectName("tableLinks");
    m_table->setAccessibleName(tr("Links"));
    m_table->setColumnCount(3);
    m_table->setHorizontalHeaderLabels({tr("Download"), tr("File Name / Title"), tr("Address (URL)")});
    m_table->horizontalHeader()->hide();
    m_table->verticalHeader()->hide();
    m_table->verticalHeader()->setDefaultSectionSize(48);
    m_table->setShowGrid(false);
    m_table->setFrameShape(QFrame::NoFrame);
    m_table->setStyleSheet(QStringLiteral("QTableWidget { border: none; border-radius: 0px; background-color: transparent; }"));
    m_table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Fixed);
    m_table->horizontalHeader()->resizeSection(0, 44);
    m_table->horizontalHeader()->setSectionResizeMode(1, QHeaderView::Interactive);
    m_table->horizontalHeader()->resizeSection(1, 300);
    m_table->horizontalHeader()->setSectionResizeMode(2, QHeaderView::Stretch);
    m_table->setSelectionBehavior(QAbstractItemView::SelectRows);
    m_table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    m_table->setTabKeyNavigation(false); // Tab leaves the list (arrows move between links)
    auto *rows = new LinkRowDelegate(m_table);
    m_table->setItemDelegateForColumn(1, rows);
    m_table->setItemDelegateForColumn(2, rows);
    auto *rowsBox = new QWidget(this);
    auto *rowsLayout = new QHBoxLayout(rowsBox);
    rowsLayout->setContentsMargins(14, 4, 14, 0);
    rowsLayout->addWidget(m_table);
    mainLayout->addWidget(rowsBox, 1);

    // Footer: "N of M selected" | Cancel | Download selected.
    QHBoxLayout *btnLayout = nullptr;
    mainLayout->addWidget(footer(this, &btnLayout));
    m_lblSummary = new QLabel(tr("0 of 0 selected"), this);
    m_lblSummary->setObjectName("lblSummary");
    setThemeRole(m_lblSummary, "muted");
    m_btnCancel = new QPushButton(tr("Cancel"), this);
    m_btnCancel->setObjectName("btnCancel");
    m_btnDownload = new QPushButton(tr("Download selected"), this);
    m_btnDownload->setProperty("accent", true); // the dialog's main action (P13-3)
    m_btnDownload->setObjectName("btnDownload");
    m_btnDownload->setDefault(true);
    btnLayout->addWidget(m_lblSummary, 1);
    btnLayout->addWidget(m_btnCancel);
    btnLayout->addWidget(m_btnDownload);

    connect(m_btnDownload, &QPushButton::clicked, this, &QDialog::accept);
    connect(m_btnCancel, &QPushButton::clicked, this, &QDialog::reject);
}

void LinkPickerDialog::setLinks(const QList<PickedLink>& links)
{
    m_allLinks = links;
    m_table->setRowCount(m_allLinks.size());
    m_lblFound->setText(tr("%1 FOUND ON THIS PAGE").arg(m_allLinks.size()));

    for (int i = 0; i < m_allLinks.size(); ++i) {
        const auto& link = m_allLinks[i];

        auto *chkItem = new QTableWidgetItem();
        chkItem->setFlags(Qt::ItemIsUserCheckable | Qt::ItemIsEnabled | Qt::ItemIsSelectable);
        chkItem->setCheckState(link.checked ? Qt::Checked : Qt::Unchecked);
        m_table->setItem(i, 0, chkItem);

        QString displayName = link.title;
        if (displayName.isEmpty()) {
            displayName = link.filename;
        }
        if (displayName.isEmpty()) {
            displayName = QFileInfo(QUrl(link.url).path()).fileName();
        }
        if (displayName.isEmpty()) {
            displayName = link.url;
        }

        auto *nameItem = new QTableWidgetItem(displayName);
        m_table->setItem(i, 1, nameItem);

        auto *urlItem = new QTableWidgetItem(link.url);
        m_table->setItem(i, 2, urlItem);
    }

    connect(m_table, &QTableWidget::itemChanged, this, [this](QTableWidgetItem *item) {
        if (item && item->column() == 0) {
            updateCounts();
        }
    });

    updateCounts();
}

void LinkPickerDialog::updateCounts()
{
    int selected = 0;
    int visible = 0;
    for (int r = 0; r < m_table->rowCount(); ++r) {
        if (!m_table->isRowHidden(r)) {
            ++visible;
            auto *item = m_table->item(r, 0);
            if (item && item->checkState() == Qt::Checked) {
                ++selected;
            }
        }
    }
    m_lblSummary->setText(tr("%1 of %2 selected").arg(selected).arg(visible));
    m_btnDownload->setEnabled(selected > 0);
}

void LinkPickerDialog::applyFilter()
{
    const QString extText = m_editExtFilter->text().trimmed().toLower();
    QStringList exts;
    if (!extText.isEmpty()) {
        const auto tokens = extText.split(QRegularExpression("[,\\s]+"), Qt::SkipEmptyParts);
        for (QString tok : tokens) {
            tok.remove('.');
            if (!tok.isEmpty()) exts << tok;
        }
    }

    const QString regexPattern = m_editRegexFilter->text().trimmed();
    QRegularExpression regex(regexPattern, QRegularExpression::CaseInsensitiveOption);
    const bool useRegex = !regexPattern.isEmpty() && regex.isValid();

    for (int r = 0; r < m_table->rowCount(); ++r) {
        auto *urlItem = m_table->item(r, 2);
        auto *nameItem = m_table->item(r, 1);
        if (!urlItem) continue;
        const QString urlStr = urlItem->text();
        const QString titleStr = nameItem ? nameItem->text() : QString();
        const QString path = QUrl(urlStr).path();
        const QString ext = QFileInfo(path).suffix().toLower();

        bool matchExt = exts.isEmpty();
        if (!matchExt) {
            matchExt = exts.contains(ext);
        }

        bool matchRegex = !useRegex || regex.match(urlStr).hasMatch() || regex.match(titleStr).hasMatch();

        const bool matchKind = matchesKind(m_kindFilter, QFileInfo(path).fileName());
        const bool match = matchExt && matchRegex && matchKind;
        m_table->setRowHidden(r, !match);
    }

    updateCounts();
}

void LinkPickerDialog::selectAll()
{
    for (int r = 0; r < m_table->rowCount(); ++r) {
        if (!m_table->isRowHidden(r)) {
            if (auto *item = m_table->item(r, 0)) {
                item->setCheckState(Qt::Checked);
            }
        }
    }
    updateCounts();
}

void LinkPickerDialog::deselectAll()
{
    for (int r = 0; r < m_table->rowCount(); ++r) {
        if (!m_table->isRowHidden(r)) {
            if (auto *item = m_table->item(r, 0)) {
                item->setCheckState(Qt::Unchecked);
            }
        }
    }
    updateCounts();
}

void LinkPickerDialog::invertSelection()
{
    for (int r = 0; r < m_table->rowCount(); ++r) {
        if (!m_table->isRowHidden(r)) {
            if (auto *item = m_table->item(r, 0)) {
                item->setCheckState(item->checkState() == Qt::Checked ? Qt::Unchecked : Qt::Checked);
            }
        }
    }
    updateCounts();
}

QList<PickedLink> LinkPickerDialog::selectedLinks() const
{
    QList<PickedLink> result;
    for (int r = 0; r < m_table->rowCount(); ++r) {
        if (!m_table->isRowHidden(r)) {
            auto *chkItem = m_table->item(r, 0);
            if (chkItem && chkItem->checkState() == Qt::Checked) {
                PickedLink link;
                auto *nameItem = m_table->item(r, 1);
                auto *urlItem = m_table->item(r, 2);
                link.url = urlItem ? urlItem->text() : QString();
                link.title = nameItem ? nameItem->text() : QString();
                link.filename = QFileInfo(QUrl(link.url).path()).fileName();
                link.checked = true;
                result.append(link);
            }
        }
    }
    return result;
}

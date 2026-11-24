#include "LinkPickerDialog.h"

#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QRegularExpression>
#include <QFileInfo>
#include <QUrl>

LinkPickerDialog::LinkPickerDialog(df_engine_handle_t engineHandle, QWidget *parent)
    : QDialog(parent)
    , m_engineHandle(engineHandle)
{
    setWindowTitle(tr("Download All Links - DownloadForge"));
    resize(760, 480);
    setupUi();
}

void LinkPickerDialog::setupUi()
{
    auto *mainLayout = new QVBoxLayout(this);

    // Filters row
    auto *filterLayout = new QHBoxLayout();
    auto *lblExt = new QLabel(tr("Extension filter (e.g. zip, mp4, pdf):"), this);
    m_editExtFilter = new QLineEdit(this);
    m_editExtFilter->setObjectName("editExtFilter");
    m_editExtFilter->setPlaceholderText(tr("zip, mp4, pdf..."));

    auto *lblRegex = new QLabel(tr("Regex:"), this);
    m_editRegexFilter = new QLineEdit(this);
    m_editRegexFilter->setObjectName("editRegexFilter");
    m_editRegexFilter->setPlaceholderText(tr("e.g. .*\\.iso$"));

    filterLayout->addWidget(lblExt);
    filterLayout->addWidget(m_editExtFilter, 1);
    filterLayout->addWidget(lblRegex);
    filterLayout->addWidget(m_editRegexFilter, 1);
    mainLayout->addLayout(filterLayout);

    connect(m_editExtFilter, &QLineEdit::textChanged, this, &LinkPickerDialog::applyFilter);
    connect(m_editRegexFilter, &QLineEdit::textChanged, this, &LinkPickerDialog::applyFilter);

    // Table
    m_table = new QTableWidget(this);
    m_table->setObjectName("tableLinks");
    m_table->setColumnCount(3);
    m_table->setHorizontalHeaderLabels({tr("Download"), tr("File Name / Title"), tr("Address (URL)")});
    m_table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
    m_table->horizontalHeader()->setSectionResizeMode(1, QHeaderView::Interactive);
    m_table->horizontalHeader()->setSectionResizeMode(2, QHeaderView::Stretch);
    m_table->horizontalHeader()->resizeSection(1, 240);
    m_table->setSelectionBehavior(QAbstractItemView::SelectRows);
    m_table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    mainLayout->addWidget(m_table, 1);

    // Selection buttons and count summary
    auto *actionLayout = new QHBoxLayout();
    m_btnSelectAll = new QPushButton(tr("Select All"), this);
    m_btnSelectAll->setObjectName("btnSelectAll");
    m_btnDeselectAll = new QPushButton(tr("Deselect All"), this);
    m_btnDeselectAll->setObjectName("btnDeselectAll");
    m_btnInvert = new QPushButton(tr("Invert Selection"), this);
    m_btnInvert->setObjectName("btnInvert");

    m_lblSummary = new QLabel(tr("0 / 0 links selected"), this);
    m_lblSummary->setObjectName("lblSummary");

    actionLayout->addWidget(m_btnSelectAll);
    actionLayout->addWidget(m_btnDeselectAll);
    actionLayout->addWidget(m_btnInvert);
    actionLayout->addStretch(1);
    actionLayout->addWidget(m_lblSummary);
    mainLayout->addLayout(actionLayout);

    connect(m_btnSelectAll, &QPushButton::clicked, this, &LinkPickerDialog::selectAll);
    connect(m_btnDeselectAll, &QPushButton::clicked, this, &LinkPickerDialog::deselectAll);
    connect(m_btnInvert, &QPushButton::clicked, this, &LinkPickerDialog::invertSelection);

    // Dialog bottom buttons
    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch(1);
    m_btnDownload = new QPushButton(tr("Start Download"), this);
    m_btnDownload->setProperty("accent", true); // the dialog's main action (P13-3)
    m_btnDownload->setObjectName("btnDownload");
    m_btnDownload->setDefault(true);
    m_btnCancel = new QPushButton(tr("Cancel"), this);
    m_btnCancel->setObjectName("btnCancel");

    btnLayout->addWidget(m_btnDownload);
    btnLayout->addWidget(m_btnCancel);
    mainLayout->addLayout(btnLayout);

    connect(m_btnDownload, &QPushButton::clicked, this, &QDialog::accept);
    connect(m_btnCancel, &QPushButton::clicked, this, &QDialog::reject);
}

void LinkPickerDialog::setLinks(const QList<PickedLink>& links)
{
    m_allLinks = links;
    m_table->setRowCount(m_allLinks.size());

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
    m_lblSummary->setText(tr("%1 / %2 links selected").arg(selected).arg(visible));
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

        const bool match = matchExt && matchRegex;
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

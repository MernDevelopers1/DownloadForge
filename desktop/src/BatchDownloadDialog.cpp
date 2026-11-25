#include "BatchDownloadDialog.h"
#include "downloadforge.h"
#include "AppPaths.h"
#include "AppTheme.h"
#include "DialogParts.h"
#include <QFrame>
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QFileDialog>
#include <QJsonDocument>
#include <QJsonArray>
#include <QStandardPaths>

BatchDownloadDialog::BatchDownloadDialog(df_engine_handle_t engine, QWidget* parent)
    : QDialog(parent)
{
    using namespace DialogParts;
    setWindowTitle(tr("Batch Download with Wildcards"));
    resize(580, 520);

    auto* mainLayout = new QVBoxLayout(this);
    mainLayout->setContentsMargins(0, 0, 0, 0);
    mainLayout->setSpacing(0);
    mainLayout->addWidget(header(this, tr("Batch download")));

    auto* body = new QWidget(this);
    auto* col = new QVBoxLayout(body);
    col->setContentsMargins(22, 18, 22, 18);
    col->setSpacing(12);

    m_patternEdit = new QLineEdit(body); // the first line edit (tests look it up)
    m_patternEdit->setObjectName("editPattern");
    m_patternEdit->setPlaceholderText("https://cdn.example.com/photos/img_[001-250].jpg");
    m_patternEdit->setStyleSheet(QStringLiteral("font-family: \"%1\", monospace;").arg(QLatin1String(ThemeTokens::kFontMono)));
    field(col, tr("ADDRESS WITH &WILDCARD"), m_patternEdit);

    const QString mono = QStringLiteral("<span style=\"font-family:'%1',monospace\">%2</span>").arg(QLatin1String(ThemeTokens::kFontMono));
    auto* help = new QLabel(tr("Use %1 for numbers, %2 for letters, and add a step like %3.")
                                .arg(mono.arg("[001-250]"), mono.arg("[a-z]"), mono.arg("[1-99:2]")), body);
    help->setObjectName("lblHelp");
    help->setTextFormat(Qt::RichText);
    help->setWordWrap(true);
    setThemeRole(help, "muted");
    col->addWidget(help);

    // Preview card: caps "PREVIEW", the file count (success), the expanded addresses.
    auto* card = new QFrame(body);
    card->setObjectName("previewCard");
    card->setProperty("dfCard", true);
    auto* cardCol = new QVBoxLayout(card);
    cardCol->setContentsMargins(14, 12, 14, 12);
    cardCol->setSpacing(6);
    auto* cardHead = new QHBoxLayout();
    m_previewList = new QListWidget(card);
    m_previewList->setObjectName("listPreview");
    m_previewList->setAccessibleName(tr("Preview of the addresses"));
    m_previewList->setFrameShape(QFrame::NoFrame);
    m_previewList->setStyleSheet(QStringLiteral(
        "QListWidget { background: transparent; border: none; font-family: \"%1\", monospace; font-size: 12px; }")
                                     .arg(QLatin1String(ThemeTokens::kFontMono)));
    setThemeRole(m_previewList, "muted");
    cardHead->addWidget(caps(tr("PREVIEW"), m_previewList, card), 1);
    m_countLabel = new QLabel(tr("0 files"), card);
    m_countLabel->setObjectName("lblCount");
    m_countLabel->setProperty("dfMono", true);
    setThemeRole(m_countLabel, "muted");
    cardHead->addWidget(m_countLabel);
    cardCol->addLayout(cardHead);
    cardCol->addWidget(m_previewList, 1);
    col->addWidget(card, 1);

    // QUEUE | SAVE TO
    auto* row = new QHBoxLayout();
    row->setSpacing(14);
    m_queueCombo = new QComboBox(body); // the first combo (tests look it up)
    m_queueCombo->setObjectName("comboQueue");
    m_queueCombo->addItem(tr("None (start now)"), QString());
    df_queue_info_t* queues = nullptr;
    uint32_t count = 0;
    if (engine && df_queue_list(engine, &queues, &count) == DF_OK) {
        for (uint32_t i = 0; i < count; ++i) {
            const QString name = QString::fromUtf8(queues[i].name);
            m_queueCombo->addItem(name, name);
        }
        df_queue_list_free(queues, count);
    }
    auto* queueCol = new QVBoxLayout();
    field(queueCol, tr("&QUEUE"), m_queueCombo);
    row->addLayout(queueCol, 1);
    m_dirEdit = new QLineEdit(body);
    m_dirEdit->setObjectName("editDir");
    m_dirEdit->setText(QStandardPaths::writableLocation(QStandardPaths::DownloadLocation));
    m_browseBtn = new QPushButton(tr("Browse..."), body);
    auto* dirRow = new QHBoxLayout();
    dirRow->setSpacing(8);
    dirRow->addWidget(m_dirEdit, 1);
    dirRow->addWidget(m_browseBtn);
    auto* dirCol = new QVBoxLayout();
    field(dirCol, tr("SAVE &TO"), m_dirEdit, dirRow);
    row->addLayout(dirCol, 1);
    col->addLayout(row);
    mainLayout->addWidget(body, 1);

    QHBoxLayout* btnLayout = nullptr;
    mainLayout->addWidget(footer(this, &btnLayout));
    btnLayout->addStretch(1);
    m_cancelBtn = new QPushButton(tr("Cancel"), this);
    m_cancelBtn->setObjectName("btnCancel");
    btnLayout->addWidget(m_cancelBtn);
    m_okBtn = new QPushButton(this);
    m_okBtn->setObjectName("btnAdd");
    m_okBtn->setProperty("accent", true); // the dialog's main action (P13-3)
    m_okBtn->setDefault(true);
    btnLayout->addWidget(m_okBtn);
    updateMainButton();

    connect(m_patternEdit, &QLineEdit::textChanged, this, &BatchDownloadDialog::onPatternChanged);
    connect(m_queueCombo, &QComboBox::currentIndexChanged, this, &BatchDownloadDialog::updateMainButton);
    connect(m_browseBtn, &QPushButton::clicked, this, &BatchDownloadDialog::onBrowseDirectory);
    connect(m_okBtn, &QPushButton::clicked, this, &BatchDownloadDialog::onAccept);
    connect(m_cancelBtn, &QPushButton::clicked, this, &QDialog::reject);
}

void BatchDownloadDialog::updateMainButton()
{
    const int n = int(m_urls.size());
    const bool queued = !targetQueue().isEmpty();
    if (n == 0) {
        m_okBtn->setText(queued ? tr("Add to queue") : tr("Download"));
    } else {
        m_okBtn->setText(queued ? tr("Add %1 to queue").arg(n)
                                : (n == 1 ? tr("Download 1 file") : tr("Download %1 files").arg(n)));
    }
    m_okBtn->setEnabled(n > 0);
    m_countLabel->setText(n == 1 ? tr("1 file") : tr("%1 files").arg(n));
    setThemeRole(m_countLabel, n > 0 ? "success" : "muted");
}

void BatchDownloadDialog::onPatternChanged() {
    QString pat = m_patternEdit->text().trimmed();
    m_previewList->clear();
    m_urls.clear();

    if (pat.isEmpty() || !pat.contains('[') || !pat.contains(']')) {
        updateMainButton();
        return;
    }

    char* out_json = nullptr;
    int32_t rc = df_wildcard_expand(pat.toUtf8().constData(), &out_json);
    if (rc == DF_OK && out_json != nullptr) {
        QJsonDocument doc = QJsonDocument::fromJson(QByteArray(out_json));
        if (doc.isArray()) {
            QJsonArray arr = doc.array();
            for (const auto& val : arr) {
                m_urls.append(val.toString());
            }
        }
        df_string_free(out_json);
    }

    for (const QString& u : m_urls) {
        m_previewList->addItem(u);
    }
    updateMainButton();
}

void BatchDownloadDialog::onBrowseDirectory() {
    QString dir = QFileDialog::getExistingDirectory(this, tr("Select Destination Directory"), m_dirEdit->text());
    if (!dir.isEmpty()) {
        m_dirEdit->setText(dir);
    }
}

void BatchDownloadDialog::onAccept() {
    if (!m_urls.isEmpty()) {
        accept();
    }
}

QStringList BatchDownloadDialog::expandedUrls() const {
    return m_urls;
}

QString BatchDownloadDialog::destinationDirectory() const {
    return m_dirEdit->text().trimmed();
}

QString BatchDownloadDialog::targetQueue() const {
    return m_queueCombo->currentData().toString();
}

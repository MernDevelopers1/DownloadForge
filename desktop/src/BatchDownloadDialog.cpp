#include "BatchDownloadDialog.h"
#include "downloadforge.h"
#include "AppPaths.h"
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
    setWindowTitle(tr("Batch Download with Wildcards"));
    resize(560, 420);

    auto* mainLayout = new QVBoxLayout(this);

    auto* patternHeader = new QLabel(tr("URL Pattern (e.g. http://example.com/file_[001-050].jpg or [a-z]):"), this);
    mainLayout->addWidget(patternHeader);

    m_patternEdit = new QLineEdit(this);
    m_patternEdit->setPlaceholderText("http://example.com/archive_[001-020].zip");
    mainLayout->addWidget(m_patternEdit);

    m_countLabel = new QLabel(tr("0 URLs generated"), this);
    mainLayout->addWidget(m_countLabel);

    m_previewList = new QListWidget(this);
    mainLayout->addWidget(m_previewList, 1);

    auto* dirLayout = new QHBoxLayout();
    dirLayout->addWidget(new QLabel(tr("Save to:"), this));
    m_dirEdit = new QLineEdit(this);
    m_dirEdit->setText(QStandardPaths::writableLocation(QStandardPaths::DownloadLocation));
    dirLayout->addWidget(m_dirEdit, 1);
    m_browseBtn = new QPushButton(tr("Browse..."), this);
    dirLayout->addWidget(m_browseBtn);
    mainLayout->addLayout(dirLayout);

    auto* queueLayout = new QHBoxLayout();
    queueLayout->addWidget(new QLabel(tr("Queue:"), this));
    m_queueCombo = new QComboBox(this);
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
    queueLayout->addWidget(m_queueCombo, 1);
    mainLayout->addLayout(queueLayout);

    auto* btnLayout = new QHBoxLayout();
    btnLayout->addStretch();
    m_okBtn = new QPushButton(tr("OK"), this);
    m_okBtn->setProperty("accent", true); // the dialog's main action (P13-3)
    m_okBtn->setEnabled(false);
    btnLayout->addWidget(m_okBtn);
    m_cancelBtn = new QPushButton(tr("Cancel"), this);
    btnLayout->addWidget(m_cancelBtn);
    mainLayout->addLayout(btnLayout);

    connect(m_patternEdit, &QLineEdit::textChanged, this, &BatchDownloadDialog::onPatternChanged);
    connect(m_browseBtn, &QPushButton::clicked, this, &BatchDownloadDialog::onBrowseDirectory);
    connect(m_okBtn, &QPushButton::clicked, this, &BatchDownloadDialog::onAccept);
    connect(m_cancelBtn, &QPushButton::clicked, this, &QDialog::reject);
}

void BatchDownloadDialog::onPatternChanged() {
    QString pat = m_patternEdit->text().trimmed();
    m_previewList->clear();
    m_urls.clear();

    if (pat.isEmpty() || !pat.contains('[') || !pat.contains(']')) {
        m_countLabel->setText(tr("0 URLs generated"));
        m_okBtn->setEnabled(false);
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

    m_countLabel->setText(tr("%1 URLs generated").arg(m_urls.size()));
    for (const QString& u : m_urls) {
        m_previewList->addItem(u);
    }
    m_okBtn->setEnabled(!m_urls.isEmpty());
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

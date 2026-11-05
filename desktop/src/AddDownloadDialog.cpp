#include "AddDownloadDialog.h"
#include "AppPaths.h"
#include "Categories.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QLabel>
#include <QFileDialog>
#include <QStandardPaths>
#include <QUrl>
#include <QFileInfo>

AddDownloadDialog::AddDownloadDialog(QWidget *parent)
    : QDialog(parent)
{
    setWindowTitle("Enter new address to download");
    resize(520, 240);
    setupUi();
}

void AddDownloadDialog::setupUi()
{
    auto *mainLayout = new QVBoxLayout(this);

    auto *formLayout = new QGridLayout();

    // URL
    formLayout->addWidget(new QLabel("Address:"), 0, 0);
    m_editUrl = new QLineEdit();
    m_editUrl->setPlaceholderText("http:// or https://");
    connect(m_editUrl, &QLineEdit::textChanged, this, &AddDownloadDialog::onUrlChanged);
    formLayout->addWidget(m_editUrl, 0, 1, 1, 2);

    // Filename
    formLayout->addWidget(new QLabel("Save As:"), 1, 0);
    m_editFilename = new QLineEdit();
    formLayout->addWidget(m_editFilename, 1, 1, 1, 2);

    // Save To directory
    formLayout->addWidget(new QLabel("Save To:"), 2, 0);
    const QString defaultDownloads = AppPaths::downloadsDir();
    m_editSaveTo->setText(defaultDownloads);
    formLayout->addWidget(m_editSaveTo, 2, 1);

    m_btnBrowse = new QPushButton("Browse...");
    connect(m_btnBrowse, &QPushButton::clicked, this, &AddDownloadDialog::onBrowseClicked);
    formLayout->addWidget(m_btnBrowse, 2, 2);

    // Category
    formLayout->addWidget(new QLabel("Category:"), 3, 0);
    m_comboCategory = new QComboBox();
    m_comboCategory->addItems({"Other", "Compressed", "Documents", "Music", "Programs", "Video"});
    formLayout->addWidget(m_comboCategory, 3, 1, 1, 2);

    // Connections
    formLayout->addWidget(new QLabel("Max Connections:"), 4, 0);
    m_comboConnections = new QComboBox();
    m_comboConnections->addItems({"1", "2", "4", "8", "16", "32"});
    m_comboConnections->setCurrentText("8");
    formLayout->addWidget(m_comboConnections, 4, 1, 1, 2);

    mainLayout->addLayout(formLayout);
    mainLayout->addSpacing(12);

    // Button row
    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch();

    m_btnDownloadNow = new QPushButton("Start Download");
    m_btnDownloadNow->setDefault(true);
    connect(m_btnDownloadNow, &QPushButton::clicked, this, [this]() {
        m_startNow = true;
        accept();
    });
    btnLayout->addWidget(m_btnDownloadNow);

    m_btnDownloadLater = new QPushButton("Download Later");
    connect(m_btnDownloadLater, &QPushButton::clicked, this, [this]() {
        m_startNow = false;
        accept();
    });
    btnLayout->addWidget(m_btnDownloadLater);

    m_btnCancel = new QPushButton("Cancel");
    connect(m_btnCancel, &QPushButton::clicked, this, &QDialog::reject);
    btnLayout->addWidget(m_btnCancel);

    mainLayout->addLayout(btnLayout);
}

void AddDownloadDialog::onBrowseClicked()
{
    QString dir = QFileDialog::getExistingDirectory(this, "Select Download Directory", m_editSaveTo->text());
    if (!dir.isEmpty()) {
        m_editSaveTo->setText(dir);
    }
}

void AddDownloadDialog::onUrlChanged(const QString& text)
{
    // Follow the URL only while the name is still the one we derived (the user has not edited it).
    if (m_editFilename->text() != m_autoFilename) {
        return;
    }
    const QString base = QFileInfo(QUrl(text.trimmed()).path()).fileName();
    m_autoFilename = base;
    m_editFilename->setText(base);
    const int idx = m_comboCategory->findText(categoryForFilename(base));
    if (idx >= 0) {
        m_comboCategory->setCurrentIndex(idx);
    }
}

QString AddDownloadDialog::url() const
{
    return m_editUrl->text().trimmed();
}

QString AddDownloadDialog::filename() const
{
    return m_editFilename->text().trimmed();
}

bool AddDownloadDialog::filenameEdited() const
{
    return m_editFilename->text() != m_autoFilename;
}

QString AddDownloadDialog::destinationDir() const
{
    return m_editSaveTo->text().trimmed();
}

QString AddDownloadDialog::category() const
{
    return m_comboCategory->currentText();
}

uint32_t AddDownloadDialog::connections() const
{
    return m_comboConnections->currentText().toUInt();
}

bool AddDownloadDialog::startImmediately() const
{
    return m_startNow;
}

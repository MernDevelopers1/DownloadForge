#include "AddDownloadDialog.h"
#include "AppPaths.h"
#include "Categories.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QFormLayout>
#include <QLabel>
#include <QFileDialog>
#include <QStandardPaths>
#include <QUrl>
#include <QFileInfo>
#include <QMessageBox>
#include <QThread>
#include <QGroupBox>

AddDownloadDialog::AddDownloadDialog(df_engine_handle_t engineHandle, QWidget *parent)
    : QDialog(parent), m_engineHandle(engineHandle)
{
    setWindowTitle(tr("Download File Info - DownloadForge"));
    resize(580, 360);
    setupUi();

    connect(this, &AddDownloadDialog::probeFinished, this, &AddDownloadDialog::handleProbeResult, Qt::QueuedConnection);
}

AddDownloadDialog::~AddDownloadDialog()
{
    m_probeGen++; // Invalidate pending background probe results
}

void AddDownloadDialog::setupUi()
{
    setStyleSheet(
        "QDialog { background-color: #0D1117; color: #E6EDF3; font-size: 13px; }"
        "QGroupBox { color: #00E5FF; font-weight: bold; border: 1px solid #30363D; border-radius: 6px; margin-top: 10px; padding-top: 10px; }"
        "QLineEdit, QComboBox { background-color: #161B22; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 5px; }"
        "QLineEdit:focus, QComboBox:focus { border: 1px solid #00E5FF; }"
        "QCheckBox { color: #E6EDF3; spacing: 8px; }"
        "QCheckBox::indicator { width: 16px; height: 16px; border: 1px solid #30363D; border-radius: 3px; background-color: #161B22; }"
        "QCheckBox::indicator:checked { background-color: #00E5FF; border-color: #00E5FF; }"
        "QPushButton { background-color: #21262D; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 6px 14px; font-weight: bold; }"
        "QPushButton:hover { background-color: #30363D; border-color: #00E5FF; }"
        "QPushButton:pressed { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnStartNow { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnStartNow:hover { background-color: #33EBFF; }"
    );

    auto *mainLayout = new QVBoxLayout(this);

    auto *formLayout = new QGridLayout();

    // URL
    formLayout->addWidget(new QLabel(tr("Address:")), 0, 0);
    m_editUrl = new QLineEdit();
    m_editUrl->setPlaceholderText("http:// or https://");
    connect(m_editUrl, &QLineEdit::textChanged, this, &AddDownloadDialog::onUrlChanged);
    formLayout->addWidget(m_editUrl, 0, 1, 1, 2);

    // Filename
    formLayout->addWidget(new QLabel(tr("Save As:")), 1, 0);
    m_editFilename = new QLineEdit();
    formLayout->addWidget(m_editFilename, 1, 1, 1, 2);

    // Save To directory
    formLayout->addWidget(new QLabel(tr("Save To:")), 2, 0);
    m_editSaveTo = new QLineEdit();
    const QString defaultDownloads = readSetting("downloads.default_directory", AppPaths::downloadsDir());
    m_editSaveTo->setText(defaultDownloads.isEmpty() ? AppPaths::downloadsDir() : defaultDownloads);
    formLayout->addWidget(m_editSaveTo, 2, 1);

    m_btnBrowse = new QPushButton(tr("Browse..."));
    connect(m_btnBrowse, &QPushButton::clicked, this, &AddDownloadDialog::onBrowseClicked);
    formLayout->addWidget(m_btnBrowse, 2, 2);

    // Category
    formLayout->addWidget(new QLabel(tr("Category:")), 3, 0);
    m_comboCategory = new QComboBox();
    m_comboCategory->addItems({"Other", "Compressed", "Documents", "Music", "Programs", "Video"});
    connect(m_comboCategory, &QComboBox::currentTextChanged, this, &AddDownloadDialog::onCategoryChanged);
    formLayout->addWidget(m_comboCategory, 3, 1);

    m_chkRememberCategory = new QCheckBox(tr("Remember folder"));
    m_chkRememberCategory->setChecked(readSetting("paths.remember_category_folder", "true") == "true");
    formLayout->addWidget(m_chkRememberCategory, 3, 2);

    // Connections
    formLayout->addWidget(new QLabel(tr("Max Connections:")), 4, 0);
    m_comboConnections = new QComboBox();
    m_comboConnections->addItems({"1", "2", "4", "8", "16", "32"});
    QString defaultConns = readSetting("connection.max_connections_per_download", "8");
    m_comboConnections->setCurrentText(defaultConns);
    formLayout->addWidget(m_comboConnections, 4, 1, 1, 2);

    mainLayout->addLayout(formLayout);

    // Probe Results GroupBox
    auto *probeGroup = new QGroupBox(tr("Remote File Information (Probe)"), this);
    auto *pLayout = new QFormLayout(probeGroup);

    m_lblFileSize = new QLabel(tr("Pending URL..."), probeGroup);
    m_lblFileSize->setStyleSheet("color: #E6EDF3; font-weight: bold;");
    pLayout->addRow(tr("File Size:"), m_lblFileSize);

    m_lblResumable = new QLabel(tr("Pending URL..."), probeGroup);
    m_lblResumable->setStyleSheet("color: #E6EDF3; font-weight: bold;");
    pLayout->addRow(tr("Resume Support:"), m_lblResumable);

    m_lblProbeStatus = new QLabel(tr("Waiting for valid URL..."), probeGroup);
    m_lblProbeStatus->setStyleSheet("color: #8B949E; font-style: italic;");
    pLayout->addRow(tr("Status:"), m_lblProbeStatus);

    mainLayout->addWidget(probeGroup);
    mainLayout->addSpacing(8);

    // Button row
    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch();

    m_btnDownloadNow = new QPushButton(tr("Start Download"));
    m_btnDownloadNow->setObjectName("btnStartNow");
    m_btnDownloadNow->setDefault(true);
    connect(m_btnDownloadNow, &QPushButton::clicked, this, &AddDownloadDialog::onStartNowClicked);
    btnLayout->addWidget(m_btnDownloadNow);

    m_btnDownloadLater = new QPushButton(tr("Download Later"));
    connect(m_btnDownloadLater, &QPushButton::clicked, this, &AddDownloadDialog::onDownloadLaterClicked);
    btnLayout->addWidget(m_btnDownloadLater);

    m_btnCancel = new QPushButton(tr("Cancel"));
    connect(m_btnCancel, &QPushButton::clicked, this, &QDialog::reject);
    btnLayout->addWidget(m_btnCancel);

    mainLayout->addLayout(btnLayout);
}

void AddDownloadDialog::onBrowseClicked()
{
    QString dir = QFileDialog::getExistingDirectory(this, tr("Select Download Directory"), m_editSaveTo->text());
    if (!dir.isEmpty()) {
        m_editSaveTo->setText(dir);
    }
}

void AddDownloadDialog::onUrlChanged(const QString& text)
{
    // Follow the URL only while the name is still the one we derived (the user has not edited it).
    if (m_editFilename->text() == m_autoFilename) {
        const QString base = QFileInfo(QUrl(text.trimmed()).path()).fileName();
        m_autoFilename = base;
        m_editFilename->setText(base);
        const int idx = m_comboCategory->findText(categoryForFilename(base));
        if (idx >= 0) {
            m_comboCategory->setCurrentIndex(idx);
        }
    }

    triggerProbe(text.trimmed());
}

void AddDownloadDialog::onCategoryChanged(const QString& cat)
{
    if (cat.isEmpty() || cat == "Other") return;
    QString key = QString("paths.category.%1").arg(cat.toLower());
    QString catDir = readSetting(key.toUtf8().constData());
    if (!catDir.isEmpty()) {
        m_editSaveTo->setText(catDir);
    }
}

void AddDownloadDialog::triggerProbe(const QString& url)
{
    if (!m_engineHandle || !url.startsWith("http://", Qt::CaseInsensitive) && !url.startsWith("https://", Qt::CaseInsensitive)) {
        m_lblFileSize->setText(tr("Unknown"));
        m_lblResumable->setText(tr("Unknown"));
        m_lblProbeStatus->setText(tr("Invalid or missing URL"));
        return;
    }

    int curGen = ++m_probeGen;
    m_lblProbeStatus->setText(tr("Probing remote server..."));
    m_lblFileSize->setText(tr("Measuring..."));
    m_lblResumable->setText(tr("Checking..."));

    df_engine_handle_t handle = m_engineHandle;
    QThread* thread = QThread::create([this, handle, url, curGen]() {
        df_probe_result_t result;
        int rc = df_probe_url(handle, url.toUtf8().constData(), &result);
        if (curGen == m_probeGen) {
            if (rc == DF_OK && result.success) {
                quint64 sz = result.total_bytes;
                bool res = result.ranges_supported != 0;
                QString val = result.validator ? QString::fromUtf8(result.validator) : QString();
                df_probe_result_free(&result);
                emit probeFinished(true, sz, res, val);
            } else {
                df_probe_result_free(&result);
                emit probeFinished(false, 0, false, QString());
            }
        } else {
            df_probe_result_free(&result);
        }
    });
    connect(thread, &QThread::finished, thread, &QObject::deleteLater);
    thread->start();
}

void AddDownloadDialog::handleProbeResult(bool success, quint64 totalBytes, bool resumable, QString validator)
{
    Q_UNUSED(validator);
    if (success) {
        if (totalBytes > 0) {
            double mb = totalBytes / (1024.0 * 1024.0);
            m_lblFileSize->setText(QString("%1 MB (%2 bytes)").arg(mb, 0, 'f', 2).arg(totalBytes));
        } else {
            m_lblFileSize->setText(tr("Unknown size (Streaming/Chunked)"));
        }

        if (resumable) {
            m_lblResumable->setText(tr("Yes (HTTP 206 Range supported)"));
            m_lblResumable->setStyleSheet("color: #00E5FF; font-weight: bold;");
        } else {
            m_lblResumable->setText(tr("No (Single connection transfer only)"));
            m_lblResumable->setStyleSheet("color: #FF9100; font-weight: bold;");
        }
        m_lblProbeStatus->setText(tr("Probe succeeded (ready)"));
        m_lblProbeStatus->setStyleSheet("color: #3FB950; font-style: normal;");
    } else {
        m_lblFileSize->setText(tr("Unknown"));
        m_lblResumable->setText(tr("Unknown"));
        m_lblProbeStatus->setText(tr("Probe failed or host unreachable (will retry on start)"));
        m_lblProbeStatus->setStyleSheet("color: #F85149; font-style: italic;");
    }
}

bool AddDownloadDialog::checkDuplicateAndAsk()
{
    QString name = filenameEdited() ? filename() : m_autoFilename;
    if (name.isEmpty()) name = "download";
    QDir dir(destinationDir());
    QString targetPath = dir.filePath(name);

    QString policy = readSetting("downloads.duplicate_policy", "rename");
    if (policy == "ask" && QFile::exists(targetPath)) {
        QMessageBox msgBox(this);
        msgBox.setWindowTitle(tr("File Already Exists"));
        msgBox.setText(tr("A file named '%1' already exists in '%2'.\nWhat would you like to do?")
            .arg(name).arg(destinationDir()));
        auto *btnOverwrite = msgBox.addButton(tr("Overwrite"), QMessageBox::ActionRole);
        auto *btnRename = msgBox.addButton(tr("Rename"), QMessageBox::ActionRole);
        auto *btnCancel = msgBox.addButton(tr("Cancel"), QMessageBox::RejectRole);
        msgBox.setDefaultButton(btnRename);
        msgBox.exec();

        if (msgBox.clickedButton() == btnCancel) {
            return false;
        } else if (msgBox.clickedButton() == btnRename) {
            QFileInfo fi(targetPath);
            QString base = fi.completeBaseName();
            QString ext = fi.suffix().isEmpty() ? "" : "." + fi.suffix();
            int counter = 1;
            QString newName;
            do {
                newName = QString("%1_%2%3").arg(base).arg(counter++).arg(ext);
            } while (dir.exists(newName));
            m_editFilename->setText(newName);
        }
        // If Overwrite, proceed as is
    }

    if (m_chkRememberCategory->isChecked()) {
        QString cat = category();
        if (!cat.isEmpty() && cat != "Other") {
            QString key = QString("paths.category.%1").arg(cat.toLower());
            writeSetting(key.toUtf8().constData(), destinationDir());
        }
    }

    return true;
}

void AddDownloadDialog::onStartNowClicked()
{
    if (url().isEmpty()) {
        QMessageBox::warning(this, tr("Invalid Address"), tr("Please provide a valid download URL."));
        return;
    }
    if (!checkDuplicateAndAsk()) return;
    m_startNow = true;
    accept();
}

void AddDownloadDialog::onDownloadLaterClicked()
{
    if (url().isEmpty()) {
        QMessageBox::warning(this, tr("Invalid Address"), tr("Please provide a valid download URL."));
        return;
    }
    if (!checkDuplicateAndAsk()) return;
    m_startNow = false;
    accept();
}

QString AddDownloadDialog::readSetting(const char* key, const QString& defaultVal)
{
    if (!m_engineHandle) return defaultVal;
    char buf[1024] = {0};
    if (df_setting_get(m_engineHandle, key, buf, sizeof(buf)) == DF_OK) {
        return QString::fromUtf8(buf);
    }
    return defaultVal;
}

bool AddDownloadDialog::writeSetting(const char* key, const QString& val)
{
    if (!m_engineHandle) return false;
    return df_setting_set(m_engineHandle, key, val.toUtf8().constData()) == DF_OK;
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
    return !m_autoFilename.isEmpty() && m_editFilename->text().trimmed() != m_autoFilename;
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

#include "AddDownloadDialog.h"
#include "AppPaths.h"
#include "Categories.h"
#include "EngineSettings.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QFormLayout>
#include <QLabel>
#include <QFileDialog>
#include <QStandardPaths>
#include <QUrl>
#include <QFileInfo>
#include <QDir>
#include <QMessageBox>
#include <QThread>
#include <QGroupBox>
#include <QPointer>
#include <QCoreApplication>
#include <QProcess>

namespace {
// Item data of a quality row: the output conversion it implies ("mp3"), if any.
constexpr int kConversionRole = Qt::UserRole + 1;
}

AddDownloadDialog::AddDownloadDialog(df_engine_handle_t engineHandle, QWidget *parent)
    : QDialog(parent), m_engineHandle(engineHandle)
{
    setWindowTitle(tr("Download File Info - DownloadForge"));
    resize(580, 360);
    m_probeDebounce.setSingleShot(true);
    m_probeDebounce.setInterval(400);
    connect(&m_probeDebounce, &QTimer::timeout, this, &AddDownloadDialog::triggerProbe);
    setupUi();

    connect(this, &AddDownloadDialog::probeFinished, this, &AddDownloadDialog::handleProbeResult, Qt::QueuedConnection);
}

AddDownloadDialog::~AddDownloadDialog()
{
    ++*m_probeGen; // a probe still running delivers nothing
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
        // A disabled button must look disabled (R-11): photo post, or no quality chosen yet.
        "QPushButton:disabled, QPushButton#btnStartNow:disabled { background-color: #161B22; color: #6E7681; border: 1px solid #30363D; }"
    );

    auto *mainLayout = new QVBoxLayout(this);

    auto *formLayout = new QGridLayout();

    // URL
    auto *lblUrl = new QLabel(tr("&Address:"));
    formLayout->addWidget(lblUrl, 0, 0);
    m_editUrl = new QLineEdit();
    m_editUrl->setObjectName("editUrl");
    m_editUrl->setPlaceholderText("http://, https:// or ftp://");
    m_editUrl->setAccessibleName(tr("Download address"));
    lblUrl->setBuddy(m_editUrl);
    connect(m_editUrl, &QLineEdit::textChanged, this, &AddDownloadDialog::onUrlChanged);
    formLayout->addWidget(m_editUrl, 0, 1, 1, 2);

    // Filename
    auto *lblName = new QLabel(tr("Save &As:"));
    formLayout->addWidget(lblName, 1, 0);
    m_editFilename = new QLineEdit();
    m_editFilename->setObjectName("editFilename");
    m_editFilename->setPlaceholderText(tr("Detected from the server when left as is"));
    m_editFilename->setAccessibleName(tr("File name"));
    lblName->setBuddy(m_editFilename);
    formLayout->addWidget(m_editFilename, 1, 1, 1, 2);

    // Save To directory
    auto *lblDir = new QLabel(tr("Save &To:"));
    formLayout->addWidget(lblDir, 2, 0);
    m_editSaveTo = new QLineEdit();
    m_editSaveTo->setObjectName("editSaveTo");
    m_editSaveTo->setAccessibleName(tr("Destination folder"));
    lblDir->setBuddy(m_editSaveTo);
    m_editSaveTo->setText(EngineSettings::defaultDirectory(m_engineHandle));
    formLayout->addWidget(m_editSaveTo, 2, 1);

    m_btnBrowse = new QPushButton(tr("Browse..."));
    connect(m_btnBrowse, &QPushButton::clicked, this, &AddDownloadDialog::onBrowseClicked);
    formLayout->addWidget(m_btnBrowse, 2, 2);

    // Category: built-ins plus the user's own categories (P4-6).
    auto *lblCat = new QLabel(tr("&Category:"));
    formLayout->addWidget(lblCat, 3, 0);
    m_comboCategory = new QComboBox();
    m_comboCategory->setObjectName("comboCategory");
    m_comboCategory->setAccessibleName(tr("Category"));
    lblCat->setBuddy(m_comboCategory);
    m_comboCategory->addItems({"Other", "Compressed", "Documents", "Music", "Programs", "Video"});
    for (const auto& c : CategoryManager::instance().customCategories()) {
        if (m_comboCategory->findText(c.name, Qt::MatchFixedString) < 0) {
            m_comboCategory->addItem(c.name);
        }
    }
    connect(m_comboCategory, &QComboBox::currentTextChanged, this, &AddDownloadDialog::onCategoryChanged);
    formLayout->addWidget(m_comboCategory, 3, 1);

    m_chkRememberCategory = new QCheckBox(tr("Remember folder"));
    m_chkRememberCategory->setObjectName("chkRememberCategory");
    m_chkRememberCategory->setChecked(EngineSettings::getBool(m_engineHandle, "paths.remember_category_folder", true));
    formLayout->addWidget(m_chkRememberCategory, 3, 2);

    // Connections
    auto *lblConn = new QLabel(tr("Max &Connections:"));
    formLayout->addWidget(lblConn, 4, 0);
    m_comboConnections = new QComboBox();
    m_comboConnections->setObjectName("comboConnections");
    m_comboConnections->setAccessibleName(tr("Connections for this download"));
    lblConn->setBuddy(m_comboConnections);
    m_comboConnections->addItems({"1", "2", "4", "8", "16", "32"});
    const QString defaultConns = EngineSettings::get(m_engineHandle, "connection.max_connections_per_download", "8");
    if (m_comboConnections->findText(defaultConns) < 0) m_comboConnections->addItem(defaultConns);
    m_comboConnections->setCurrentText(defaultConns);
    formLayout->addWidget(m_comboConnections, 4, 1, 1, 2);

    // Queue selection (Phase 5)
    auto *lblQueue = new QLabel(tr("&Queue:"));
    formLayout->addWidget(lblQueue, 5, 0);
    m_comboQueue = new QComboBox();
    m_comboQueue->setObjectName("comboQueue");
    m_comboQueue->setAccessibleName(tr("Queue to assign download to"));
    lblQueue->setBuddy(m_comboQueue);
    m_comboQueue->addItem(tr("(None)"), QString());
    m_comboQueue->addItem(tr("Main download queue"), QStringLiteral("Main download queue"));
    m_comboQueue->addItem(tr("Synchronization queue"), QStringLiteral("Synchronization queue"));
    if (m_engineHandle) {
        df_queue_info_t* qlist = nullptr;
        uint32_t qcount = 0;
        if (df_queue_list(m_engineHandle, &qlist, &qcount) == DF_OK && qlist) {
            for (uint32_t i = 0; i < qcount; ++i) {
                QString qname = QString::fromUtf8(qlist[i].name);
                if (m_comboQueue->findData(qname) < 0) {
                    m_comboQueue->addItem(qname, qname);
                }
            }
            df_queue_list_free(qlist, qcount);
        }
    }
    formLayout->addWidget(m_comboQueue, 5, 1, 1, 2);

    mainLayout->addLayout(formLayout);

    // Probe Results GroupBox
    auto *probeGroup = new QGroupBox(tr("Remote File Information (Probe)"), this);
    auto *pLayout = new QFormLayout(probeGroup);
    // P7-6: extended site support through yt-dlp, offered only when it is installed.
    m_chkExtendedSites = new QCheckBox(tr("Use extended site support (yt-dlp) for this page"), probeGroup);
    m_chkExtendedSites->setObjectName("chkExtendedSites");
    {
        char path[512] = {0};
        const bool found = m_engineHandle && df_ytdlp_find(m_engineHandle, path, sizeof(path)) == DF_OK;
        m_chkExtendedSites->setEnabled(found);
        m_chkExtendedSites->setToolTip(found
            ? tr("yt-dlp finds the video on the page; DownloadForge downloads it (%1)").arg(QString::fromUtf8(path))
            : tr("Install yt-dlp (e.g. sudo apt install yt-dlp) or set its path in Options to download from video pages"));
    }
    connect(m_chkExtendedSites, &QCheckBox::toggled, this, [this]() { triggerProbe(); });
    pLayout->addRow(m_chkExtendedSites);

    m_comboQuality = new QComboBox(probeGroup);
    m_comboQuality->setObjectName("comboQuality");
    // The app never picks a quality itself (user decision 2026-11-13): the first row is a prompt
    // with no selector, and the dialog cannot be confirmed until the user picks a real row.
    m_comboQuality->addItem(tr("Choose a quality..."), QVariant());
    m_comboQuality->addItem(tr("Best available"), QStringLiteral("bv*+ba/b"));
    for (const int h : {1080, 720, 480, 360}) {
        m_comboQuality->addItem(
            tr("%1p").arg(h),
            QStringLiteral("bv*[height<=%1][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=%1]+ba/b[height<=%1]").arg(h));
    }
    m_comboQuality->addItem(tr("Audio only (MP3)"), QStringLiteral("ba[ext=m4a]/ba/b"));
    // The conversion is a property of the row, not something guessed from the selector text.
    m_comboQuality->setItemData(m_comboQuality->count() - 1, QStringLiteral("mp3"), kConversionRole);
    m_comboQuality->setEnabled(m_chkExtendedSites->isChecked());
    connect(m_chkExtendedSites, &QCheckBox::toggled, m_comboQuality, &QComboBox::setEnabled);
    connect(m_chkExtendedSites, &QCheckBox::toggled, this, &AddDownloadDialog::updateConfirmButtons);
    connect(m_comboQuality, &QComboBox::currentIndexChanged, this, &AddDownloadDialog::updateConfirmButtons);
    pLayout->addRow(tr("Quality:"), m_comboQuality);

    m_lblFileSize = new QLabel(tr("Pending URL..."), probeGroup);
    m_lblFileSize->setStyleSheet("color: #E6EDF3; font-weight: bold;");
    pLayout->addRow(tr("File Size:"), m_lblFileSize);

    m_lblResumable = new QLabel(tr("Pending URL..."), probeGroup);
    m_lblResumable->setStyleSheet("color: #E6EDF3; font-weight: bold;");
    pLayout->addRow(tr("Resume Support:"), m_lblResumable);

    m_lblProbeStatus = new QLabel(tr("Waiting for valid URL..."), probeGroup);
    m_lblProbeStatus->setObjectName("lblProbeStatus");
    m_lblProbeStatus->setStyleSheet("color: #8B949E; font-style: italic;");
    pLayout->addRow(tr("Status:"), m_lblProbeStatus);

    mainLayout->addWidget(probeGroup);
    mainLayout->addSpacing(8);

    // Button row
    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch();

    m_btnDownloadNow = new QPushButton(tr("&Start Download"));
    m_btnDownloadNow->setObjectName("btnStartNow");
    m_btnDownloadNow->setDefault(true);
    connect(m_btnDownloadNow, &QPushButton::clicked, this, &AddDownloadDialog::onStartNowClicked);
    btnLayout->addWidget(m_btnDownloadNow);

    // Adds the job to the chosen queue without starting it immediately.
    m_btnDownloadLater = new QPushButton(tr("Download &Later"));
    m_btnDownloadLater->setObjectName("btnDownloadLater");
    m_btnDownloadLater->setToolTip(tr("Add to queue without starting"));
    connect(m_btnDownloadLater, &QPushButton::clicked, this, &AddDownloadDialog::onDownloadLaterClicked);
    btnLayout->addWidget(m_btnDownloadLater);

    m_btnCancel = new QPushButton(tr("Cancel"));
    connect(m_btnCancel, &QPushButton::clicked, this, &QDialog::reject);
    btnLayout->addWidget(m_btnCancel);

    mainLayout->addLayout(btnLayout);
    updateConfirmButtons();
}

void AddDownloadDialog::setInitialUrl(const QString& url)
{
    m_editUrl->setText(url.trimmed());
}

void AddDownloadDialog::setSuggestedFilename(const QString& name)
{
    const QString clean = name.trimmed();
    if (clean.isEmpty()) return;
    m_autoFilename = clean;
    m_autoIsSuggested = true;
    m_editFilename->setText(clean);
    const int idx = m_comboCategory->findText(categoryForFilename(clean), Qt::MatchFixedString);
    if (idx >= 0) m_comboCategory->setCurrentIndex(idx);
}

void AddDownloadDialog::setInitialCategory(const QString& category)
{
    const int idx = m_comboCategory->findText(category, Qt::MatchFixedString);
    if (idx >= 0) m_comboCategory->setCurrentIndex(idx);
}

void AddDownloadDialog::onBrowseClicked()
{
    QString dir = QFileDialog::getExistingDirectory(this, tr("Select Download Directory"), m_editSaveTo->text());
    if (!dir.isEmpty()) {
        m_editSaveTo->setText(dir);
    }
}

bool AddDownloadDialog::isExtendedSiteUrl(const QString& url)
{
    // The host must be the site or one of its subdomains: a substring match took
    // "dropbox.com" and "netflix.com" for "x.com".
    const QString host = QUrl(url.trimmed()).host().toLower();
    if (host.isEmpty()) return false;
    static const QStringList kYtdlpDomains = {
        "youtube.com", "youtu.be", "facebook.com", "fb.watch", "instagram.com",
        "tiktok.com", "twitter.com", "x.com", "vimeo.com", "twitch.tv",
        "dailymotion.com", "soundcloud.com", "reddit.com", "bilibili.com"
    };
    for (const QString& domain : kYtdlpDomains) {
        if (host == domain || host.endsWith(QLatin1Char('.') + domain)) return true;
    }
    return false;
}

void AddDownloadDialog::onUrlChanged(const QString& text)
{
    if (m_comboQuality && m_comboQuality->count() <= 1 && !m_comboQuality->isEnabled()) {
        resetQualityCombo();
        if (m_lblProbeStatus) {
            m_lblProbeStatus->setStyleSheet(QStringLiteral("color: #8B949E; font-style: italic;"));
        }
    }

    // P12F-6 (Item 8): auto-tick extended sites support for URLs yt-dlp supports.
    if (m_chkExtendedSites && m_chkExtendedSites->isEnabled() && !m_chkExtendedSites->isChecked()
        && isExtendedSiteUrl(text)) {
        m_chkExtendedSites->setChecked(true);
    }

    // Follow the URL only while the name is still the one we derived (the user has not edited
    // it) and the browser did not suggest one.
    if (!m_autoIsSuggested && m_editFilename->text().trimmed() == m_autoFilename) {
        const QString base = QFileInfo(QUrl(text.trimmed()).path()).fileName();
        m_autoFilename = base;
        m_editFilename->setText(base);
        const int idx = m_comboCategory->findText(categoryForFilename(base), Qt::MatchFixedString);
        if (idx >= 0) {
            m_comboCategory->setCurrentIndex(idx);
        }
    }

    ++*m_probeGen; // results for the previous text are stale now
    m_probeDebounce.start();
}

void AddDownloadDialog::onCategoryChanged(const QString& cat)
{
    const QString catDir = EngineSettings::folderForCategory(m_engineHandle, cat);
    if (!catDir.isEmpty()) {
        m_editSaveTo->setText(catDir);
    }
}

void AddDownloadDialog::triggerProbe()
{
    const QString url = m_editUrl->text().trimmed();
    if (m_chkExtendedSites && m_chkExtendedSites->isChecked()) {
        const int curGen = ++*m_probeGen; // discard a running HTTP probe of the page itself
        m_lblFileSize->setText(tr("Known after resolving"));
        m_lblResumable->setText(tr("Known after resolving"));
        m_lblProbeStatus->setText(tr("The page is resolved with yt-dlp when the download starts."));

        QStringList args;
        const QString proxyMode = EngineSettings::get(m_engineHandle, "proxy.mode", "system");
        char ytdlpPathBuf[1024] = {0};
        if (m_engineHandle && photoProbeArgs(url, proxyMode, &args)
            && df_ytdlp_find(m_engineHandle, ytdlpPathBuf, sizeof(ytdlpPathBuf)) == DF_OK && ytdlpPathBuf[0]) {
            const QString ytdlpPath = QString::fromUtf8(ytdlpPathBuf);
            std::shared_ptr<std::atomic<int>> gen = m_probeGen;
            QPointer<AddDownloadDialog> guard(this);
            m_lblProbeStatus->setText(tr("Checking the Instagram post with yt-dlp..."));
            QThread* thread = QThread::create([ytdlpPath, args, url, curGen, gen, guard]() {
                QProcess proc;
                proc.start(ytdlpPath, args);
                if (!proc.waitForFinished(kPhotoProbeTimeoutMs)) {
                    proc.kill();
                    proc.waitForFinished(1000);
                }
                const QString stdErr = QString::fromUtf8(proc.readAllStandardError());
                QMetaObject::invokeMethod(qApp, [guard, curGen, gen, stdErr, url]() {
                    if (!guard || *gen != curGen) return;
                    if (isInstagramPhotoPost(url, stdErr)) {
                        guard->setYtdlpError(stdErr);
                    } else {
                        guard->m_lblProbeStatus->setText(tr("The page is resolved with yt-dlp when the download starts."));
                    }
                });
            });
            connect(thread, &QThread::finished, thread, &QObject::deleteLater);
            thread->start();
        }
        return;
    }
    // P7-3: FTP has no separate probe; the download itself checks size and resume support.
    for (const char* scheme : {"ftp://", "ftps://", "ftpes://"}) {
        if (url.startsWith(scheme, Qt::CaseInsensitive) && QUrl(url).isValid() && !QUrl(url).host().isEmpty()) {
            ++*m_probeGen; // discard any HTTP probe still running for an earlier URL
            m_lblFileSize->setText(tr("Checked when the download starts"));
            m_lblResumable->setText(tr("Checked when the download starts"));
            m_lblProbeStatus->setText(tr("FTP link: size and resume support are checked when the download starts."));
            return;
        }
    }
    if (!m_engineHandle || (!url.startsWith("http://", Qt::CaseInsensitive) && !url.startsWith("https://", Qt::CaseInsensitive))) {
        m_lblFileSize->setText(tr("Unknown"));
        m_lblResumable->setText(tr("Unknown"));
        m_lblProbeStatus->setText(tr("Invalid or missing URL"));
        return;
    }

    const int curGen = ++*m_probeGen;
    m_lblProbeStatus->setText(tr("Probing remote server..."));
    m_lblFileSize->setText(tr("Measuring..."));
    m_lblResumable->setText(tr("Checking..."));

    // The worker owns copies only: the engine handle (lives for the whole app), the URL, the
    // shared generation counter and a guard checked on the GUI thread.
    df_engine_handle_t handle = m_engineHandle;
    std::shared_ptr<std::atomic<int>> gen = m_probeGen;
    QPointer<AddDownloadDialog> guard(this);
    QThread* thread = QThread::create([handle, url, curGen, gen, guard]() {
        df_probe_result_t result{};
        const int rc = df_probe_url(handle, url.toUtf8().constData(), &result);
        const bool ok = rc == DF_OK && result.success;
        const quint64 size = result.total_bytes;
        const bool resumable = result.ranges_supported != 0;
        const QString validator = result.validator ? QString::fromUtf8(result.validator) : QString();
        df_probe_result_free(&result);
        if (gen->load() != curGen) return;
        QMetaObject::invokeMethod(qApp, [guard, gen, curGen, ok, size, resumable, validator]() {
            if (guard && gen->load() == curGen) {
                emit guard->probeFinished(ok, size, resumable, validator);
            }
        }, Qt::QueuedConnection);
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

AddDownloadDialog::ExistsChoice AddDownloadDialog::askExists(const QString& name, const QString& dir)
{
    if (m_existsPrompt) return m_existsPrompt(name, dir);

    QMessageBox msgBox(this);
    msgBox.setWindowTitle(tr("File Already Exists"));
    msgBox.setText(tr("A file named '%1' already exists in '%2'.\nWhat would you like to do?").arg(name, dir));
    auto *btnOverwrite = msgBox.addButton(tr("Overwrite"), QMessageBox::ActionRole);
    auto *btnRename = msgBox.addButton(tr("Rename"), QMessageBox::ActionRole);
    auto *btnCancel = msgBox.addButton(tr("Cancel"), QMessageBox::RejectRole);
    msgBox.setDefaultButton(btnRename);
    msgBox.exec();
    if (msgBox.clickedButton() == btnOverwrite) return ExistsChoice::Overwrite;
    if (msgBox.clickedButton() == btnRename) return ExistsChoice::Rename;
    Q_UNUSED(btnCancel);
    return ExistsChoice::Cancel;
}

bool AddDownloadDialog::checkDuplicateAndAsk()
{
    m_existsChoice = ExistsChoice::None;
    // The name known now; with no name the engine may still pick another one from the server,
    // and the engine-wide policy covers that case at the end of the download.
    const QString name = filename();
    const QDir dir(destinationDir());

    const QString policy = EngineSettings::get(m_engineHandle, "downloads.duplicate_policy", "rename");
    if (policy == "ask" && !name.isEmpty() && QFile::exists(dir.filePath(name))) {
        m_existsChoice = askExists(name, destinationDir());
        if (m_existsChoice == ExistsChoice::Cancel) {
            return false;
        }
        if (m_existsChoice == ExistsChoice::Rename) {
            // Same pattern as the engine's rename policy: "name (1).ext".
            const QFileInfo fi(dir.filePath(name));
            const QString base = fi.completeBaseName();
            const QString ext = fi.suffix().isEmpty() ? QString() : "." + fi.suffix();
            int counter = 1;
            QString newName;
            do {
                newName = QString("%1 (%2)%3").arg(base).arg(counter++).arg(ext);
            } while (dir.exists(newName));
            m_editFilename->setText(newName);
        }
    }

    if (m_chkRememberCategory->isChecked()) {
        EngineSettings::rememberFolderForCategory(m_engineHandle, category(), destinationDir());
    }
    return true;
}

bool AddDownloadDialog::confirm(bool startNow)
{
    if (url().isEmpty()) {
        QMessageBox::warning(this, tr("Invalid Address"), tr("Please provide a valid download URL."));
        return false;
    }
    if (useExtendedSites() && ytdlpFormat().isEmpty()) {
        return false; // no quality chosen: the buttons are disabled, this guards other callers
    }
    if (!checkDuplicateAndAsk()) return false;
    m_startNow = startNow;
    accept();
    return true;
}

void AddDownloadDialog::onStartNowClicked()
{
    confirm(true);
}

void AddDownloadDialog::onDownloadLaterClicked()
{
    confirm(false);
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
    return !filename().isEmpty() && filename() != m_autoFilename;
}

QString AddDownloadDialog::requestedFilename() const
{
    if (filenameEdited()) return filename();
    if (m_autoIsSuggested) return m_autoFilename;
    return QString();
}

QString AddDownloadDialog::fileExistsOverride() const
{
    switch (m_existsChoice) {
        case ExistsChoice::Overwrite: return QStringLiteral("overwrite");
        case ExistsChoice::Rename: return QStringLiteral("rename");
        default: return QString();
    }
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

QString AddDownloadDialog::selectedQueue() const
{
    QString q = m_comboQueue ? m_comboQueue->currentData().toString() : QString();
    if (q.isEmpty() && !m_startNow) {
        return QStringLiteral("Main download queue");
    }
    return q;
}

bool AddDownloadDialog::useExtendedSites() const
{
    return m_chkExtendedSites && m_chkExtendedSites->isEnabled() && m_chkExtendedSites->isChecked();
}

QString AddDownloadDialog::ytdlpFormat() const
{
    if (!useExtendedSites() || !m_comboQuality) {
        return QString();
    }
    return m_comboQuality->currentData().toString();
}

QString AddDownloadDialog::ytdlpConversion() const
{
    if (!useExtendedSites() || !m_comboQuality) {
        return QString();
    }
    return m_comboQuality->currentData(kConversionRole).toString();
}

bool AddDownloadDialog::isInstagramPhotoPost(const QString& url, const QString& ytdlpError)
{
    const QUrl u(url.trimmed());
    const QString host = u.host().toLower();
    if (!(host == QLatin1String("instagram.com") || host.endsWith(QLatin1String(".instagram.com")))) return false;
    if (!u.path().startsWith(QLatin1String("/p/"))) return false;
    return ytdlpError.contains(QLatin1String("There is no video in this post"), Qt::CaseInsensitive)
           || ytdlpError.contains(QLatin1String("No video formats found"), Qt::CaseInsensitive);
}

bool AddDownloadDialog::photoProbeArgs(const QString& url, const QString& proxyMode, QStringList* args)
{
    if (!args || proxyMode == QLatin1String("manual")) return false;
    const QUrl u(url.trimmed());
    const QString host = u.host().toLower();
    if (u.scheme() != QLatin1String("https") || !u.path().startsWith(QLatin1String("/p/"))
        || !(host == QLatin1String("instagram.com") || host.endsWith(QLatin1String(".instagram.com")))) {
        return false;
    }
    *args = {QStringLiteral("--ignore-config"), QStringLiteral("--simulate"), QStringLiteral("--no-warnings"),
             QStringLiteral("--"), u.toString()};
    return true;
}

void AddDownloadDialog::setYtdlpError(const QString& error)
{
    if (error.contains(QStringLiteral("There is no video in this post"), Qt::CaseInsensitive)
        || error.contains(QStringLiteral("No video formats found"), Qt::CaseInsensitive)) {
        if (m_lblProbeStatus) {
            m_lblProbeStatus->setText(tr("Photo post: sign-in needed, use the browser button"));
            m_lblProbeStatus->setStyleSheet(QStringLiteral("color: #FF7B72; font-weight: bold;"));
        }
        if (m_lblFileSize) {
            m_lblFileSize->setText(tr("Photo / Carousel"));
        }
        if (m_lblResumable) {
            m_lblResumable->setText(tr("Browser session required"));
        }
        if (m_comboQuality) {
            m_comboQuality->clear();
            m_comboQuality->addItem(tr("Photo post: sign-in needed, use the browser button"), QVariant());
            m_comboQuality->setEnabled(false);
            m_comboQuality->setToolTip(tr("Photo post: sign-in needed, use the browser button"));
        }
        if (m_btnDownloadNow) {
            m_btnDownloadNow->setEnabled(false);
            m_btnDownloadNow->setToolTip(tr("Photo post: sign-in needed, use the browser button"));
        }
        if (m_btnDownloadLater) {
            m_btnDownloadLater->setEnabled(false);
            m_btnDownloadLater->setToolTip(tr("Photo post: sign-in needed, use the browser button"));
        }
    }
}

void AddDownloadDialog::resetQualityCombo()
{
    if (!m_comboQuality) return;
    m_comboQuality->clear();
    m_comboQuality->addItem(tr("Choose a quality..."), QVariant());
    m_comboQuality->addItem(tr("Best available"), QStringLiteral("bv*+ba/b"));
    for (const int h : {1080, 720, 480, 360}) {
        m_comboQuality->addItem(
            tr("%1p").arg(h),
            QStringLiteral("bv*[height<=%1][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=%1]+ba/b[height<=%1]").arg(h));
    }
    m_comboQuality->addItem(tr("Audio only (MP3)"), QStringLiteral("ba[ext=m4a]/ba/b"));
    m_comboQuality->setItemData(m_comboQuality->count() - 1, QStringLiteral("mp3"), kConversionRole);
    m_comboQuality->setEnabled(m_chkExtendedSites && m_chkExtendedSites->isChecked());
    m_comboQuality->setToolTip(QString());
}

void AddDownloadDialog::updateConfirmButtons()
{
    // Extended site support needs a quality the user chose; a plain download needs none.
    const bool ok = !useExtendedSites() || !ytdlpFormat().isEmpty();
    if (m_btnDownloadNow) {
        m_btnDownloadNow->setEnabled(ok);
        if (ok) m_btnDownloadNow->setToolTip(QString());
    }
    if (m_btnDownloadLater) {
        m_btnDownloadLater->setEnabled(ok);
        if (ok) m_btnDownloadLater->setToolTip(tr("Add to queue without starting"));
    }
    if (m_comboQuality) {
        if (m_comboQuality->count() == 1 && m_comboQuality->itemText(0).contains(QStringLiteral("Photo post"))) {
            m_comboQuality->setToolTip(tr("Photo post: sign-in needed, use the browser button"));
        } else {
            m_comboQuality->setToolTip(ok ? QString() : tr("Choose a quality to download"));
        }
    }
}

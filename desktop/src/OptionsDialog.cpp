#include "OptionsDialog.h"
#include "DialogStyle.h"
#include "SiteManagerDialog.h"
#include "EngineSettings.h"
#include "BrowserIntegration.h"
#include <QHBoxLayout>
#include <QVBoxLayout>
#include <QFormLayout>
#include <QGroupBox>
#include <QFileDialog>
#include <QMessageBox>
#include <QScrollArea>

namespace {
// A control whose setting is stored now but used by a later phase: shown, disabled, and labelled.
void laterPhase(QWidget* w, const QString& why)
{
    w->setEnabled(false);
    w->setToolTip(why);
}
} // namespace

OptionsDialog::OptionsDialog(df_engine_handle_t engineHandle, QWidget* parent)
    : QDialog(parent), m_engineHandle(engineHandle)
{
    setupUi();
    loadSettings();
}

void OptionsDialog::setupUi()
{
    setWindowTitle(tr("Configuration Options - DownloadForge"));
    resize(880, 560);
    // Nine tabs: let the bar scroll rather than clip on narrow screens.


    setStyleSheet(
        "QDialog { background-color: #0D1117; color: #E6EDF3; font-size: 13px; }"
        "QTabWidget::pane { border: 1px solid #30363D; background-color: #161B22; border-radius: 6px; top: -1px; }"
        "QTabBar::tab { background-color: #21262D; color: #8B949E; border: 1px solid #30363D; border-bottom: none; border-top-left-radius: 4px; border-top-right-radius: 4px; padding: 6px 14px; margin-right: 2px; }"
        "QTabBar::tab:selected { background-color: #161B22; color: #00E5FF; font-weight: bold; border-color: #30363D; border-bottom: 2px solid #00E5FF; }"
        "QTabBar::tab:hover:!selected { background-color: #30363D; color: #E6EDF3; }"
        "QGroupBox { color: #00E5FF; font-weight: bold; border: 1px solid #30363D; border-radius: 6px; margin-top: 10px; padding-top: 10px; }"
        "QLineEdit, QSpinBox, QComboBox { background-color: #0D1117; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 5px; selection-background-color: #00E5FF; selection-color: #0D1117; }"
        "QLineEdit:focus, QSpinBox:focus, QComboBox:focus { border: 1px solid #00E5FF; }"
        "QCheckBox { color: #E6EDF3; spacing: 8px; }"
        "QCheckBox::indicator { width: 16px; height: 16px; border: 1px solid #30363D; border-radius: 3px; background-color: #0D1117; }"
        "QCheckBox::indicator:checked { background-color: #00E5FF; border-color: #00E5FF; }"
        "QPushButton { background-color: #21262D; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 6px 14px; font-weight: bold; }"
        "QPushButton:hover { background-color: #30363D; border-color: #00E5FF; }"
        "QPushButton:pressed { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnOk { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnOk:hover { background-color: #33EBFF; }"
        + DialogStyle::disabledButtons({"btnOk"})
    );

    auto* mainLayout = new QVBoxLayout(this);

    m_tabWidget = new QTabWidget(this);
    m_tabWidget->setUsesScrollButtons(true);
    createGeneralTab();
    createFileTypesTab();
    createSaveToTab();
    createDownloadsTab();
    createConnectionTab();
    createProxyTab();
    createSiteLoginsTab();
    createSoundsTab();
    createAppearanceTab();

    mainLayout->addWidget(m_tabWidget);

    // Dialog bottom buttons (OK, Cancel, Apply)
    auto* btnLayout = new QHBoxLayout();
    btnLayout->addStretch(1);

    auto* btnOk = new QPushButton(tr("OK"), this);
    btnOk->setObjectName("btnOk");
    auto* btnCancel = new QPushButton(tr("Cancel"), this);
    auto* btnApply = new QPushButton(tr("Apply"), this);

    connect(btnOk, &QPushButton::clicked, this, &OptionsDialog::onAccept);
    connect(btnCancel, &QPushButton::clicked, this, &QDialog::reject);
    connect(btnApply, &QPushButton::clicked, this, &OptionsDialog::onApply);

    btnLayout->addWidget(btnOk);
    btnLayout->addWidget(btnCancel);
    btnLayout->addWidget(btnApply);

    mainLayout->addLayout(btnLayout);
}

void OptionsDialog::createGeneralTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupIntegration = new QGroupBox(tr("Integration && Startup"), tab);
    auto* gLayout = new QVBoxLayout(groupIntegration);

    m_chkBrowserIntegration = new QCheckBox(tr("Use advanced browser integration (capture clicks from Chrome, Firefox, Edge, Brave)"), groupIntegration);
    m_btnRepairIntegration = new QPushButton(tr("Repair browser integration"), groupIntegration);
    m_btnRepairIntegration->setObjectName("btnRepairIntegration");
    m_btnRepairIntegration->setToolTip(tr("Re-registers native messaging host manifests and registry keys for Chrome, Edge, Brave, and Firefox"));
#if !defined(Q_OS_WIN)
    // Linux registration is bridge/register-linux-hosts.sh (it finds unpacked extension IDs and
    // registers the native-host.sh wrapper); P9-3 repair is the Windows HKCU path.
    m_btnRepairIntegration->setVisible(false);
#endif
    connect(m_btnRepairIntegration, &QPushButton::clicked, this, [this]() {
        if (BrowserIntegration::repair()) {
            QMessageBox::information(this, tr("Browser Integration"),
                tr("Browser integration verified and repaired for Chrome, Edge, Brave, and Firefox."));
        } else {
            QMessageBox::warning(this, tr("Browser Integration"),
                tr("Could not repair browser integration. Please check system permissions."));
        }
    });

    m_chkStartOnLogin = new QCheckBox(tr("Launch DownloadForge on system startup"), groupIntegration);
    m_chkShowFileInfoDialog = new QCheckBox(tr("Show 'Download File Info' dialog before downloading"), groupIntegration);
    m_chkMonitorClipboard = new QCheckBox(tr("Monitor clipboard for downloadable URLs"), groupIntegration);

    m_chkBrowserIntegration->setObjectName("chkBrowserIntegration");
    m_chkStartOnLogin->setObjectName("chkStartOnLogin");
    m_chkShowFileInfoDialog->setObjectName("chkShowFileInfoDialog");
    m_chkMonitorClipboard->setObjectName("chkMonitorClipboard");
    m_chkShowFileInfoDialog->setToolTip(tr("Browser downloads open the Download File Info dialog instead of starting at once"));
    m_chkMonitorClipboard->setToolTip(tr("Copying a link to a file of a monitored type (Downloads tab) offers to download it"));

    auto* intRow = new QHBoxLayout();
    intRow->addWidget(m_chkBrowserIntegration);
    intRow->addWidget(m_btnRepairIntegration);
    gLayout->addLayout(intRow);

    gLayout->addWidget(m_chkStartOnLogin);
    gLayout->addWidget(m_chkShowFileInfoDialog);
    gLayout->addWidget(m_chkMonitorClipboard);
    gLayout->addStretch(1);

    layout->addWidget(groupIntegration);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("General"));
}

void OptionsDialog::createFileTypesTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupExt = new QGroupBox(tr("Monitored File Types"), tab);
    auto* extLayout = new QVBoxLayout(groupExt);
    auto* lblExt = new QLabel(tr("Automatically start downloading the following file extensions (separated by space):"), groupExt);
    lblExt->setWordWrap(true);
    m_editMonitoredExtensions = new QLineEdit(groupExt);
    extLayout->addWidget(lblExt);
    extLayout->addWidget(m_editMonitoredExtensions);

    auto* lblMinSize = new QLabel(tr("Don't start downloading automatically files smaller than (bytes):"), groupExt);
    m_spinMinFileSize = new QSpinBox(groupExt);
    m_spinMinFileSize->setRange(0, 1000000000);
    m_spinMinFileSize->setSingleStep(1024);
    extLayout->addWidget(lblMinSize);
    extLayout->addWidget(m_spinMinFileSize);

    auto* lblExcluded = new QLabel(tr("Don't start downloading automatically from the following addresses:"), groupExt);
    m_editExcludedSites = new QLineEdit(groupExt);
    m_editExcludedSites->setPlaceholderText(tr("e.g. *.internal.lan update.microsoft.com"));
    extLayout->addWidget(lblExcluded);
    extLayout->addWidget(m_editExcludedSites);

    m_editMonitoredExtensions->setObjectName("editMonitoredExtensions");
    m_spinMinFileSize->setObjectName("spinMinFileSize");
    m_editExcludedSites->setObjectName("editExcludedSites");

    layout->addWidget(groupExt);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("File types"));
}

void OptionsDialog::createSaveToTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupFolders = new QGroupBox(tr("Default Directories"), tab);
    auto* formLayout = new QFormLayout(groupFolders);

    auto* defLayout = new QHBoxLayout();
    m_editDefaultDir = new QLineEdit(groupFolders);
    auto* btnBrowseDef = new QPushButton(tr("Browse..."), groupFolders);
    connect(btnBrowseDef, &QPushButton::clicked, this, &OptionsDialog::onBrowseDefaultDir);
    defLayout->addWidget(m_editDefaultDir);
    defLayout->addWidget(btnBrowseDef);
    formLayout->addRow(tr("Default Download Directory:"), defLayout);

    auto* tempLayout = new QHBoxLayout();
    m_editTempDir = new QLineEdit(groupFolders);
    auto* btnBrowseTemp = new QPushButton(tr("Browse..."), groupFolders);
    connect(btnBrowseTemp, &QPushButton::clicked, this, &OptionsDialog::onBrowseTempDir);
    tempLayout->addWidget(m_editTempDir);
    tempLayout->addWidget(btnBrowseTemp);
    formLayout->addRow(tr("Temporary Directory:"), tempLayout);
    m_editDefaultDir->setObjectName("editDefaultDir");
    m_editTempDir->setObjectName("editTempDir");
    // The engine keeps partial files next to its database; moving them needs a migration.
    laterPhase(m_editTempDir, tr("Partial files stay in the app data folder for now (planned with Phase 11 hardening)"));
    laterPhase(btnBrowseTemp, m_editTempDir->toolTip());

    layout->addWidget(groupFolders);

    auto* groupCats = new QGroupBox(tr("Category Save Directories"), tab);
    auto* catForm = new QFormLayout(groupCats);

    auto addCatRow = [&](const QString& label, QLineEdit*& edit) {
        edit = new QLineEdit(groupCats);
        auto* row = new QHBoxLayout();
        auto* btn = new QPushButton(tr("Browse..."), groupCats);
        connect(btn, &QPushButton::clicked, this, [this, edit]() { onBrowseCategoryDir(edit); });
        row->addWidget(edit);
        row->addWidget(btn);
        catForm->addRow(label, row);
    };

    addCatRow(tr("Compressed:"), m_editCatCompressed);
    addCatRow(tr("Documents:"), m_editCatDocuments);
    addCatRow(tr("Music:"), m_editCatMusic);
    addCatRow(tr("Programs:"), m_editCatPrograms);
    addCatRow(tr("Video:"), m_editCatVideo);

    m_chkRememberCatFolder = new QCheckBox(tr("Remember download folder for category"), groupCats);
    catForm->addRow(m_chkRememberCatFolder);

    layout->addWidget(groupCats);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("Save To"));
}

void OptionsDialog::createDownloadsTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupBehavior = new QGroupBox(tr("Download Behavior"), tab);
    auto* bLayout = new QVBoxLayout(groupBehavior);

    m_chkStartImmediately = new QCheckBox(tr("Start browser downloads immediately (skip the Download File Info dialog)"), groupBehavior);
    m_chkStartImmediately->setObjectName("chkStartImmediately");
    m_chkShowCompleteDialog = new QCheckBox(tr("Show 'Download Complete' dialog when download finishes"), groupBehavior);
    m_chkOpenFileOnComplete = new QCheckBox(tr("Open file when download completes"), groupBehavior);
    m_chkOpenFolderOnComplete = new QCheckBox(tr("Open containing folder when download completes"), groupBehavior);

    auto* polLayout = new QHBoxLayout();
    polLayout->addWidget(new QLabel(tr("File already exists policy:"), groupBehavior));
    m_comboDuplicatePolicy = new QComboBox(groupBehavior);
    m_comboDuplicatePolicy->setObjectName("comboDuplicatePolicy");
    m_comboDuplicatePolicy->addItem(tr("Rename (append numbering)"), "rename");
    m_comboDuplicatePolicy->addItem(tr("Overwrite existing file"), "overwrite");
    m_comboDuplicatePolicy->addItem(tr("Ask user what to do"), "ask");
    polLayout->addWidget(m_comboDuplicatePolicy);
    polLayout->addStretch(1);

    bLayout->addWidget(m_chkStartImmediately);
    bLayout->addWidget(m_chkShowCompleteDialog);
    bLayout->addWidget(m_chkOpenFileOnComplete);
    bLayout->addWidget(m_chkOpenFolderOnComplete);
    bLayout->addLayout(polLayout);

    layout->addWidget(groupBehavior);

    auto* groupAv = new QGroupBox(tr("Antivirus Scanner"), tab);
    auto* avLayout = new QFormLayout(groupAv);
    m_chkAntivirusEnabled = new QCheckBox(tr("Scan completed downloads with antivirus program"), groupAv);
    avLayout->addRow(m_chkAntivirusEnabled);

    auto* cmdLayout = new QHBoxLayout();
    m_editAntivirusCommand = new QLineEdit(groupAv);
    m_editAntivirusCommand->setPlaceholderText(tr("/usr/bin/clamscan or C:\\Program Files\\..."));
    auto* btnBrowseAv = new QPushButton(tr("Browse..."), groupAv);
    connect(btnBrowseAv, &QPushButton::clicked, this, &OptionsDialog::onBrowseAntivirusCommand);
    cmdLayout->addWidget(m_editAntivirusCommand);
    cmdLayout->addWidget(btnBrowseAv);
    avLayout->addRow(tr("Program Executable:"), cmdLayout);

    m_editAntivirusArgs = new QLineEdit(groupAv);
    m_editAntivirusArgs->setPlaceholderText(tr("Optional arguments (the file path is appended automatically)"));
    avLayout->addRow(tr("Arguments:"), m_editAntivirusArgs);

    layout->addWidget(groupAv);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("Downloads"));
}

void OptionsDialog::createConnectionTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupConn = new QGroupBox(tr("Connection && Network Throttling"), tab);
    auto* formLayout = new QFormLayout(groupConn);

    m_spinMaxConnPerDownload = new QSpinBox(groupConn);
    m_spinMaxConnPerDownload->setObjectName("spinMaxConnPerDownload");
    m_spinMaxConnPerDownload->setRange(1, 32);
    formLayout->addRow(tr("Max connections per download (1..32):"), m_spinMaxConnPerDownload);

    m_spinMaxConnPerServer = new QSpinBox(groupConn);
    m_spinMaxConnPerServer->setRange(1, 64);
    formLayout->addRow(tr("Max connections per server (1..64):"), m_spinMaxConnPerServer);

    m_spinGlobalSpeedLimit = new QSpinBox(groupConn);
    m_spinGlobalSpeedLimit->setObjectName("spinGlobalSpeedLimit");
    m_spinGlobalSpeedLimit->setRange(0, 10000000);
    m_spinGlobalSpeedLimit->setSingleStep(50);
    m_spinGlobalSpeedLimit->setSuffix(tr(" KB/s (0 = unlimited)"));
    formLayout->addRow(tr("Global speed limiter:"), m_spinGlobalSpeedLimit);

    m_spinTimeoutSeconds = new QSpinBox(groupConn);
    m_spinTimeoutSeconds->setObjectName("spinTimeoutSeconds");
    m_spinTimeoutSeconds->setRange(1, 3600);
    m_spinTimeoutSeconds->setSuffix(tr(" sec"));
    m_spinTimeoutSeconds->setToolTip(tr("A connection that receives no data for this long is retried"));
    formLayout->addRow(tr("Stall timeout:"), m_spinTimeoutSeconds);

    m_spinMaxRetries = new QSpinBox(groupConn);
    m_spinMaxRetries->setObjectName("spinMaxRetries");
    m_spinMaxRetries->setRange(0, 100);
    m_spinMaxRetries->setToolTip(tr("Retries per connection without progress before the download fails"));
    formLayout->addRow(tr("Max retries on error:"), m_spinMaxRetries);

    // P7-6: yt-dlp for "extended site support". Empty: the copy next to the app (the Windows
    // package bundles one, approved 2026-11-21), else yt-dlp on PATH.
    m_editYtdlpPath = new QLineEdit(groupConn);
    m_editYtdlpPath->setObjectName("editYtdlpPath");
    m_editYtdlpPath->setPlaceholderText(tr("empty: bundled yt-dlp, else yt-dlp on PATH"));
    m_editYtdlpPath->setAccessibleName(tr("yt-dlp program"));
    formLayout->addRow(tr("yt-dlp program:"), m_editYtdlpPath);

    layout->addWidget(groupConn);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("Connection"));
}

void OptionsDialog::createProxyTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupProxy = new QGroupBox(tr("Proxy / SOCKS"), tab);
    auto* pLayout = new QVBoxLayout(groupProxy);

    m_comboProxyMode = new QComboBox(groupProxy);
    m_comboProxyMode->setObjectName("comboProxyMode");
    m_comboProxyMode->addItem(tr("No proxy (direct connection)"), "direct");
    m_comboProxyMode->addItem(tr("Use the system proxy (http_proxy / https_proxy / all_proxy)"), "system");
    m_comboProxyMode->addItem(tr("Manual proxy configuration"), "manual");
    pLayout->addWidget(m_comboProxyMode);

    m_proxyManualBox = new QWidget(groupProxy);
    auto* form = new QFormLayout(m_proxyManualBox);
    m_comboProxyType = new QComboBox(m_proxyManualBox);
    m_comboProxyType->setObjectName("comboProxyType");
    m_comboProxyType->addItem(tr("HTTP"), "http");
    m_comboProxyType->addItem(tr("HTTPS"), "https");
    m_comboProxyType->addItem(tr("SOCKS5 (also used for FTP)"), "socks5");
    form->addRow(tr("Type:"), m_comboProxyType);
    m_editProxyHost = new QLineEdit(m_proxyManualBox);
    m_editProxyHost->setObjectName("editProxyHost");
    m_editProxyHost->setPlaceholderText(tr("proxy.example.com"));
    m_editProxyHost->setAccessibleName(tr("Proxy host"));
    form->addRow(tr("Host:"), m_editProxyHost);
    m_spinProxyPort = new QSpinBox(m_proxyManualBox);
    m_spinProxyPort->setObjectName("spinProxyPort");
    m_spinProxyPort->setRange(1, 65535);
    form->addRow(tr("Port:"), m_spinProxyPort);
    m_editProxyUser = new QLineEdit(m_proxyManualBox);
    m_editProxyUser->setObjectName("editProxyUser");
    m_editProxyUser->setPlaceholderText(tr("optional"));
    m_editProxyUser->setAccessibleName(tr("Proxy user name"));
    form->addRow(tr("User name:"), m_editProxyUser);
    // P7-5: the password goes to the system keyring and is never shown again.
    auto* pwRow = new QWidget(m_proxyManualBox);
    auto* pwLayout = new QHBoxLayout(pwRow);
    pwLayout->setContentsMargins(0, 0, 0, 0);
    m_editProxyPassword = new QLineEdit(pwRow);
    m_editProxyPassword->setObjectName("editProxyPassword");
    m_editProxyPassword->setEchoMode(QLineEdit::Password);
    m_editProxyPassword->setAccessibleName(tr("Proxy password"));
    m_btnForgetProxyPassword = new QPushButton(tr("Forget"), pwRow);
    m_btnForgetProxyPassword->setObjectName("btnForgetProxyPassword");
    m_btnForgetProxyPassword->setToolTip(tr("Remove the saved proxy password from the system keyring"));
    pwLayout->addWidget(m_editProxyPassword, 1);
    pwLayout->addWidget(m_btnForgetProxyPassword);
    form->addRow(tr("Password:"), pwRow);
    connect(m_btnForgetProxyPassword, &QPushButton::clicked, this, [this]() {
        m_forgetProxyPassword = true;
        m_editProxyPassword->clear();
        m_editProxyPassword->setPlaceholderText(tr("Removed when you click OK"));
        m_btnForgetProxyPassword->setEnabled(false);
    });
    m_editProxyBypass = new QLineEdit(m_proxyManualBox);
    m_editProxyBypass->setObjectName("editProxyBypass");
    m_editProxyBypass->setPlaceholderText(tr("localhost, *.intranet.example, 10.0.0.0/8"));
    m_editProxyBypass->setAccessibleName(tr("Hosts that bypass the proxy"));
    form->addRow(tr("Don't use the proxy for:"), m_editProxyBypass);
    pLayout->addWidget(m_proxyManualBox);

    auto* lblFtp = new QLabel(
        tr("FTP downloads use the proxy only when it is SOCKS5. Browser links never reach "
           "local or private addresses through a proxy."), groupProxy);
    lblFtp->setWordWrap(true);
    lblFtp->setStyleSheet("color: #8B949E;");
    pLayout->addWidget(lblFtp);

    connect(m_comboProxyMode, &QComboBox::currentIndexChanged, this, [this]() { updateProxyFields(); });

    pLayout->addStretch(1);
    layout->addWidget(groupProxy);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("Proxy"));
}

void OptionsDialog::updateProxyFields()
{
    const bool manual = m_comboProxyMode->currentData().toString() == "manual";
    for (QWidget* w : {static_cast<QWidget*>(m_comboProxyType), static_cast<QWidget*>(m_editProxyHost),
                       static_cast<QWidget*>(m_spinProxyPort), static_cast<QWidget*>(m_editProxyUser),
                       static_cast<QWidget*>(m_editProxyBypass), static_cast<QWidget*>(m_editProxyPassword)}) {
        w->setEnabled(manual);
    }
}

void OptionsDialog::createSiteLoginsTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupSite = new QGroupBox(tr("Site Logins && Server Passwords"), tab);
    auto* sLayout = new QVBoxLayout(groupSite);

    auto* lblDesc = new QLabel(
        tr("DownloadForge securely stores server logins and custom authentication headers\n"
           "in SQLite. Click the button below to view and manage saved website credentials."), groupSite);
    lblDesc->setWordWrap(true);
    lblDesc->setStyleSheet("color: #E6EDF3; margin-bottom: 15px;");
    sLayout->addWidget(lblDesc);

    m_btnSiteManager = new QPushButton(tr("Open Site Manager..."), groupSite);
    m_btnSiteManager->setFixedWidth(200);
    connect(m_btnSiteManager, &QPushButton::clicked, this, &OptionsDialog::onOpenSiteManager);
    sLayout->addWidget(m_btnSiteManager);

    sLayout->addStretch(1);
    layout->addWidget(groupSite);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("Site Logins"));
}

void OptionsDialog::createSoundsTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupSounds = new QGroupBox(tr("Sound Events"), tab);
    auto* sForm = new QFormLayout(groupSounds);

    m_chkSoundsEnabled = new QCheckBox(tr("Enable event sounds"), groupSounds);
    m_chkSoundsEnabled->setObjectName("chkSoundsEnabled");
    sForm->addRow(m_chkSoundsEnabled);

    auto addSoundRow = [&](const QString& label, QLineEdit*& edit) {
        edit = new QLineEdit(groupSounds);
        edit->setPlaceholderText(tr("System default or custom .wav/.ogg path"));
        auto* row = new QHBoxLayout();
        auto* btn = new QPushButton(tr("Browse..."), groupSounds);
        connect(btn, &QPushButton::clicked, this, [this, edit]() { onBrowseSound(edit); });
        row->addWidget(edit);
        row->addWidget(btn);
        sForm->addRow(label, row);
    };

    addSoundRow(tr("Download Complete:"), m_editSoundComplete);
    addSoundRow(tr("Download Error:"), m_editSoundError);
    addSoundRow(tr("Queue Finished:"), m_editSoundQueueFinished);

    layout->addWidget(groupSounds);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("Sounds"));
}

void OptionsDialog::createAppearanceTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);

    auto* groupApp = new QGroupBox(tr("Appearance && Theme"), tab);
    auto* form = new QFormLayout(groupApp);

    // Phase 13 (P13-0): Dark / Light / System. English is still the only language.
    m_comboTheme = new QComboBox(groupApp);
    m_comboTheme->setObjectName("comboTheme");
    m_comboTheme->addItem(tr("System (follow the OS)"), "system");
    m_comboTheme->addItem(tr("Dark"), "dark");
    m_comboTheme->addItem(tr("Light"), "light");
    form->addRow(tr("Interface Theme:"), m_comboTheme);

    m_comboLanguage = new QComboBox(groupApp);
    m_comboLanguage->setObjectName("comboLanguage");
    m_comboLanguage->addItem(tr("English (en)"), "en");
    laterPhase(m_comboLanguage, tr("Translations are scaffolded (desktop/i18n) but none ship yet"));
    form->addRow(tr("Language:"), m_comboLanguage);

    layout->addWidget(groupApp);
    layout->addStretch(1);

    m_tabWidget->addTab(tab, tr("Appearance"));
}

QString OptionsDialog::readSetting(const char* key, const QString& defaultVal)
{
    return EngineSettings::get(m_engineHandle, key, defaultVal);
}

bool OptionsDialog::writeSetting(const char* key, const QString& val)
{
    if (!m_engineHandle) return false;
    const int rc = EngineSettings::set(m_engineHandle, key, val);
    if (rc != DF_OK) {
        QMessageBox::warning(this, tr("Invalid Setting"),
            tr("Failed to save setting '%1' with value '%2' (error code: %3).")
                .arg(key).arg(val).arg(rc));
        return false;
    }
    return true;
}

void OptionsDialog::loadSettings()
{
    // General
    m_chkBrowserIntegration->setChecked(readSetting("general.browser_integration", "true") == "true");
    m_chkStartOnLogin->setChecked(readSetting("general.start_on_login", "false") == "true");
    m_chkShowFileInfoDialog->setChecked(readSetting("general.show_file_info_dialog", "true") == "true");
    m_chkMonitorClipboard->setChecked(readSetting("general.monitor_clipboard", "true") == "true");

    // Proxy (P7-4)
    auto selectData = [](QComboBox* c, const QString& v) {
        const int i = c->findData(v);
        if (i >= 0) c->setCurrentIndex(i);
    };
    selectData(m_comboProxyMode, readSetting("proxy.mode", "system"));
    selectData(m_comboProxyType, readSetting("proxy.type", "http"));
    m_editProxyHost->setText(readSetting("proxy.host"));
    m_spinProxyPort->setValue(readSetting("proxy.port", "8080").toInt());
    m_editProxyUser->setText(readSetting("proxy.username"));
    m_editProxyBypass->setText(readSetting("proxy.bypass"));
    const bool hasPw = m_engineHandle && df_proxy_has_password(m_engineHandle) == 1;
    m_editProxyPassword->setPlaceholderText(hasPw ? tr("Saved in the system keyring (type to replace)") : tr("optional"));
    m_btnForgetProxyPassword->setEnabled(hasPw);
    updateProxyFields();

    // File Types
    m_editMonitoredExtensions->setText(readSetting("file_types.monitored_extensions"));
    m_spinMinFileSize->setValue(readSetting("file_types.min_size_bytes", "0").toInt());
    m_editExcludedSites->setText(readSetting("file_types.excluded_sites"));

    // Save To
    m_editDefaultDir->setText(readSetting("downloads.default_directory"));
    m_editTempDir->setText(readSetting("downloads.temporary_directory"));
    m_editCatCompressed->setText(readSetting("paths.category.compressed"));
    m_editCatDocuments->setText(readSetting("paths.category.documents"));
    m_editCatMusic->setText(readSetting("paths.category.music"));
    m_editCatPrograms->setText(readSetting("paths.category.programs"));
    m_editCatVideo->setText(readSetting("paths.category.video"));
    m_chkRememberCatFolder->setChecked(readSetting("paths.remember_category_folder", "true") == "true");

    // Downloads
    m_chkStartImmediately->setChecked(readSetting("downloads.start_immediately", "false") == "true");
    m_chkShowCompleteDialog->setChecked(readSetting("downloads.show_complete_dialog", "true") == "true");
    m_chkOpenFileOnComplete->setChecked(readSetting("downloads.open_file_on_complete", "false") == "true");
    m_chkOpenFolderOnComplete->setChecked(readSetting("downloads.open_folder_on_complete", "false") == "true");
    
    QString policy = readSetting("downloads.duplicate_policy", "rename");
    int idx = m_comboDuplicatePolicy->findData(policy);
    if (idx >= 0) m_comboDuplicatePolicy->setCurrentIndex(idx);

    m_chkAntivirusEnabled->setChecked(readSetting("antivirus.enabled", "false") == "true");
    m_editAntivirusCommand->setText(readSetting("antivirus.command"));
    m_editAntivirusArgs->setText(readSetting("antivirus.args"));

    // Connection
    m_spinMaxConnPerDownload->setValue(readSetting("connection.max_connections_per_download", "8").toInt());
    m_spinMaxConnPerServer->setValue(readSetting("connection.max_connections_per_server", "4").toInt());
    m_spinGlobalSpeedLimit->setValue(readSetting("connection.global_speed_limit_kbps", "0").toInt());
    m_spinTimeoutSeconds->setValue(readSetting("connection.timeout_seconds", "30").toInt());
    m_spinMaxRetries->setValue(readSetting("connection.max_retries", "5").toInt());
    m_editYtdlpPath->setText(readSetting("ytdlp.path"));

    // Sounds
    m_chkSoundsEnabled->setChecked(readSetting("sounds.enabled", "true") == "true");
    m_editSoundComplete->setText(readSetting("sounds.complete"));
    m_editSoundError->setText(readSetting("sounds.error"));
    m_editSoundQueueFinished->setText(readSetting("sounds.queue_finished"));

    // Appearance
    QString theme = readSetting("appearance.theme", "dark");
    int tIdx = m_comboTheme->findData(theme);
    if (tIdx >= 0) m_comboTheme->setCurrentIndex(tIdx);

    QString lang = readSetting("appearance.language", "en");
    int lIdx = m_comboLanguage->findData(lang);
    if (lIdx >= 0) m_comboLanguage->setCurrentIndex(lIdx);
}

bool OptionsDialog::saveSettings()
{
    // General
    const bool browserInt = m_chkBrowserIntegration->isChecked();
    if (!writeSetting("general.browser_integration", browserInt ? "true" : "false")) return false;
#if defined(Q_OS_WIN)
    // P9-3: Windows keeps the HKCU keys right on every save. Linux registration belongs to
    // bridge/register-linux-hosts.sh (it also writes the compatibility host); the button above
    // repairs it on demand.
    if (browserInt) {
        BrowserIntegration::repair();
    }
#endif
    if (!writeSetting("general.start_on_login", m_chkStartOnLogin->isChecked() ? "true" : "false")) return false;
    if (!writeSetting("general.show_file_info_dialog", m_chkShowFileInfoDialog->isChecked() ? "true" : "false")) return false;
    if (!writeSetting("general.monitor_clipboard", m_chkMonitorClipboard->isChecked() ? "true" : "false")) return false;

    // Proxy (P7-4)
    if (!writeSetting("proxy.mode", m_comboProxyMode->currentData().toString())) return false;
    if (!writeSetting("proxy.type", m_comboProxyType->currentData().toString())) return false;
    if (!writeSetting("proxy.host", m_editProxyHost->text().trimmed())) return false;
    if (!writeSetting("proxy.port", QString::number(m_spinProxyPort->value()))) return false;
    if (!writeSetting("proxy.username", m_editProxyUser->text().trimmed())) return false;
    if (!writeSetting("proxy.bypass", m_editProxyBypass->text().trimmed())) return false;
    if (m_engineHandle && (!m_editProxyPassword->text().isEmpty() || m_forgetProxyPassword)) {
        const QByteArray pw = m_editProxyPassword->text().toUtf8();
        if (df_proxy_set_password(m_engineHandle, pw.isEmpty() ? nullptr : pw.constData()) != DF_OK) {
            QMessageBox::warning(this, tr("Proxy password"),
                tr("The proxy password could not be saved: no system keyring is available. "
                   "DownloadForge never stores passwords in its own files."));
            return false;
        }
    }

    // File Types
    if (!writeSetting("file_types.monitored_extensions", m_editMonitoredExtensions->text().trimmed())) return false;
    if (!writeSetting("file_types.min_size_bytes", QString::number(m_spinMinFileSize->value()))) return false;
    if (!writeSetting("file_types.excluded_sites", m_editExcludedSites->text().trimmed())) return false;

    // Save To
    if (!writeSetting("downloads.default_directory", m_editDefaultDir->text().trimmed())) return false;
    if (!writeSetting("downloads.temporary_directory", m_editTempDir->text().trimmed())) return false;
    if (!writeSetting("paths.category.compressed", m_editCatCompressed->text().trimmed())) return false;
    if (!writeSetting("paths.category.documents", m_editCatDocuments->text().trimmed())) return false;
    if (!writeSetting("paths.category.music", m_editCatMusic->text().trimmed())) return false;
    if (!writeSetting("paths.category.programs", m_editCatPrograms->text().trimmed())) return false;
    if (!writeSetting("paths.category.video", m_editCatVideo->text().trimmed())) return false;
    if (!writeSetting("paths.remember_category_folder", m_chkRememberCatFolder->isChecked() ? "true" : "false")) return false;

    // Downloads
    if (!writeSetting("downloads.start_immediately", m_chkStartImmediately->isChecked() ? "true" : "false")) return false;
    if (!writeSetting("downloads.show_complete_dialog", m_chkShowCompleteDialog->isChecked() ? "true" : "false")) return false;
    if (!writeSetting("downloads.open_file_on_complete", m_chkOpenFileOnComplete->isChecked() ? "true" : "false")) return false;
    if (!writeSetting("downloads.open_folder_on_complete", m_chkOpenFolderOnComplete->isChecked() ? "true" : "false")) return false;
    if (!writeSetting("downloads.duplicate_policy", m_comboDuplicatePolicy->currentData().toString())) return false;

    if (!writeSetting("antivirus.enabled", m_chkAntivirusEnabled->isChecked() ? "true" : "false")) return false;
    if (!writeSetting("antivirus.command", m_editAntivirusCommand->text().trimmed())) return false;
    if (!writeSetting("antivirus.args", m_editAntivirusArgs->text().trimmed())) return false;

    // Connection
    if (!writeSetting("connection.max_connections_per_download", QString::number(m_spinMaxConnPerDownload->value()))) return false;
    if (!writeSetting("connection.max_connections_per_server", QString::number(m_spinMaxConnPerServer->value()))) return false;
    if (!writeSetting("connection.global_speed_limit_kbps", QString::number(m_spinGlobalSpeedLimit->value()))) return false;
    if (!writeSetting("connection.timeout_seconds", QString::number(m_spinTimeoutSeconds->value()))) return false;
    if (!writeSetting("connection.max_retries", QString::number(m_spinMaxRetries->value()))) return false;
    if (!writeSetting("ytdlp.path", m_editYtdlpPath->text().trimmed())) return false;

    // Sounds
    if (!writeSetting("sounds.enabled", m_chkSoundsEnabled->isChecked() ? "true" : "false")) return false;
    if (!writeSetting("sounds.complete", m_editSoundComplete->text().trimmed())) return false;
    if (!writeSetting("sounds.error", m_editSoundError->text().trimmed())) return false;
    if (!writeSetting("sounds.queue_finished", m_editSoundQueueFinished->text().trimmed())) return false;

    // Appearance: the theme (MainWindow::applyUiSettings applies it); the language stays read-only.
    if (!writeSetting("appearance.theme", m_comboTheme->currentData().toString())) return false;

    return true;
}

void OptionsDialog::onAccept()
{
    if (saveSettings()) {
        emit settingsApplied();
        accept();
    }
}

void OptionsDialog::onApply()
{
    if (saveSettings()) {
        emit settingsApplied();
    }
}

void OptionsDialog::onOpenSiteManager()
{
    SiteManagerDialog dlg(m_engineHandle, this);
    dlg.exec();
}

void OptionsDialog::onBrowseDefaultDir()
{
    QString dir = QFileDialog::getExistingDirectory(this, tr("Select Default Download Directory"), m_editDefaultDir->text());
    if (!dir.isEmpty()) {
        m_editDefaultDir->setText(dir);
    }
}

void OptionsDialog::onBrowseTempDir()
{
    QString dir = QFileDialog::getExistingDirectory(this, tr("Select Temporary Directory"), m_editTempDir->text());
    if (!dir.isEmpty()) {
        m_editTempDir->setText(dir);
    }
}

void OptionsDialog::onBrowseCategoryDir(QLineEdit* edit)
{
    if (!edit) return;
    QString dir = QFileDialog::getExistingDirectory(this, tr("Select Category Directory"), edit->text());
    if (!dir.isEmpty()) {
        edit->setText(dir);
    }
}

void OptionsDialog::onBrowseAntivirusCommand()
{
    QString file = QFileDialog::getOpenFileName(this, tr("Select Antivirus Executable"), m_editAntivirusCommand->text());
    if (!file.isEmpty()) {
        m_editAntivirusCommand->setText(file);
    }
}

void OptionsDialog::onBrowseSound(QLineEdit* edit)
{
    if (!edit) return;
    QString file = QFileDialog::getOpenFileName(this, tr("Select Sound File"), edit->text(), tr("Audio Files (*.wav *.ogg *.mp3)"));
    if (!file.isEmpty()) {
        edit->setText(file);
    }
}


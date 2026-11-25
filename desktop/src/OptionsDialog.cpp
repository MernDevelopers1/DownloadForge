#include "OptionsDialog.h"
#include <QPainterPath>
#include <QPainter>
#include <QFrame>
#include <QApplication>
#include "AppTheme.h"
#include "SiteManagerDialog.h"
#include "EngineSettings.h"
#include "BrowserIntegration.h"
#include <QHBoxLayout>
#include <QVBoxLayout>
#include "DialogParts.h"
#include <QSettings>
#include <QButtonGroup>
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
    resize(900, 600);
    m_appearanceAtOpen = currentAppearance();

    auto* mainLayout = new QVBoxLayout(this);
    mainLayout->setContentsMargins(0, 0, 0, 0);
    mainLayout->setSpacing(0);

    // Header (board "Options").
    auto* header = new QFrame(this);
    header->setProperty("dfHeader", true);
    auto* headerRow = new QHBoxLayout(header);
    headerRow->setContentsMargins(22, 16, 22, 16);
    auto* title = new QLabel(tr("Options"), header);
    title->setObjectName("lblTitle");
    title->setProperty("dfTitle", true);
    title->setStyleSheet(QStringLiteral("font-size: 20px;"));
    headerRow->addWidget(title);
    mainLayout->addWidget(header);

    // Sidebar | pages.
    auto* body = new QHBoxLayout();
    body->setContentsMargins(0, 0, 0, 0);
    body->setSpacing(0);
    m_nav = new QListWidget(this);
    m_nav->setObjectName("optionsNav");
    m_nav->setFixedWidth(196);
    m_nav->setAccessibleName(tr("Option pages"));
    m_nav->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_pages = new QStackedWidget(this);
    m_pages->setObjectName("optionsPages");
    connect(m_nav, &QListWidget::currentRowChanged, m_pages, &QStackedWidget::setCurrentIndex);
    body->addWidget(m_nav);
    body->addWidget(m_pages, 1);
    mainLayout->addLayout(body, 1);

    createGeneralTab();
    createFileTypesTab();
    createSaveToTab();
    createDownloadsTab();
    createConnectionTab();
    createProxyTab();
    createSiteLoginsTab();
    createSoundsTab();
    createAppearanceTab();
    m_nav->setCurrentRow(0);

    // Footer: Cancel | Apply | Save.
    auto* footer = new QFrame(this);
    footer->setProperty("dfFooter", true);
    auto* btnLayout = new QHBoxLayout(footer);
    btnLayout->setContentsMargins(22, 14, 22, 14);
    btnLayout->setSpacing(10);
    btnLayout->addStretch(1);

    auto* btnCancel = new QPushButton(tr("Cancel"), footer);
    btnCancel->setObjectName("btnCancel");
    auto* btnApply = new QPushButton(tr("Apply"), footer);
    btnApply->setObjectName("btnApply");
    auto* btnOk = new QPushButton(tr("Save"), footer);
    btnOk->setProperty("accent", true); // the dialog's main action (P13-3)
    btnOk->setObjectName("btnOk");
    btnOk->setDefault(true);

    connect(btnOk, &QPushButton::clicked, this, &OptionsDialog::onAccept);
    connect(btnCancel, &QPushButton::clicked, this, &QDialog::reject);
    connect(btnApply, &QPushButton::clicked, this, &OptionsDialog::onApply);

    btnLayout->addWidget(btnCancel);
    btnLayout->addWidget(btnApply);
    btnLayout->addWidget(btnOk);
    mainLayout->addWidget(footer);
}

void OptionsDialog::addPage(QWidget* content, const QString& title)
{
    auto* page = new QWidget(m_pages);
    auto* col = new QVBoxLayout(page);
    col->setContentsMargins(26, 22, 26, 16);
    col->setSpacing(12);
    auto* heading = new QLabel(title, page);
    heading->setObjectName("lblPageTitle");
    heading->setProperty("dfTitle", true);
    col->addWidget(heading);
    content->setParent(page);
    content->layout()->setContentsMargins(0, 0, 0, 0);
    col->addWidget(content, 1);
    m_pages->addWidget(page);
    m_nav->addItem(title);
}

namespace {

// Board "Options": a page is a column of caps-labelled fields and plain checkboxes, no group
// boxes. `section` starts a caps heading for the rows that follow.
void section(QVBoxLayout* page, const QString& caption, QWidget* parent)
{
    if (page->count() > 0) page->addSpacing(8);
    page->addWidget(DialogParts::caps(caption, nullptr, parent));
}

// A field with a Browse button on its right.
QHBoxLayout* withBrowse(QLineEdit* edit, QPushButton* browse)
{
    auto* row = new QHBoxLayout();
    row->setSpacing(8);
    row->addWidget(edit, 1);
    row->addWidget(browse);
    return row;
}

// Two caps-labelled fields side by side (board "Connection").
void pair(QVBoxLayout* page, const QString& c1, QWidget* w1, const QString& c2, QWidget* w2)
{
    auto* row = new QHBoxLayout();
    row->setSpacing(16);
    auto* a = new QVBoxLayout();
    DialogParts::field(a, c1, w1);
    auto* b = new QVBoxLayout();
    DialogParts::field(b, c2, w2);
    row->addLayout(a, 1);
    row->addLayout(b, 1);
    page->addLayout(row);
}

} // namespace

void OptionsDialog::createGeneralTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);
    layout->setSpacing(6);

    m_chkBrowserIntegration = new QCheckBox(tr("Capture downloads from Chrome, Firefox, Edge and Brave"), tab);
    m_btnRepairIntegration = new QPushButton(tr("Repair browser integration"), tab);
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

    m_chkStartOnLogin = new QCheckBox(tr("Start DownloadForge when I sign in"), tab);
    m_chkShowFileInfoDialog = new QCheckBox(tr("Show file info before each download starts"), tab);
    m_chkMonitorClipboard = new QCheckBox(tr("Monitor the clipboard for downloadable links"), tab);

    m_chkBrowserIntegration->setObjectName("chkBrowserIntegration");
    m_chkStartOnLogin->setObjectName("chkStartOnLogin");
    m_chkShowFileInfoDialog->setObjectName("chkShowFileInfoDialog");
    m_chkMonitorClipboard->setObjectName("chkMonitorClipboard");
    m_chkShowFileInfoDialog->setToolTip(tr("Browser downloads open the Download File Info dialog instead of starting at once"));
    m_chkMonitorClipboard->setToolTip(tr("Copying a link to a file of a monitored type (File types page) offers to download it"));

    auto* intRow = new QHBoxLayout();
    intRow->addWidget(m_chkBrowserIntegration, 1);
    intRow->addWidget(m_btnRepairIntegration);
    layout->addLayout(intRow);
    layout->addWidget(m_chkStartOnLogin);
    layout->addWidget(m_chkShowFileInfoDialog);
    layout->addWidget(m_chkMonitorClipboard);
    layout->addStretch(1);

    addPage(tab, tr("General"));
}

void OptionsDialog::createFileTypesTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);
    layout->setSpacing(12);

    m_editMonitoredExtensions = new QLineEdit(tab);
    m_editMonitoredExtensions->setToolTip(tr("Separated by spaces"));
    DialogParts::field(layout, tr("ALWAYS CAPTURE THESE &EXTENSIONS"), m_editMonitoredExtensions);

    m_spinMinFileSize = new QSpinBox(tab);
    m_spinMinFileSize->setRange(0, 1000000000);
    m_spinMinFileSize->setSingleStep(1024);
    DialogParts::field(layout, tr("IGNORE FILES SMALLER THAN (&BYTES)"), m_spinMinFileSize);

    m_editExcludedSites = new QLineEdit(tab);
    m_editExcludedSites->setPlaceholderText(tr("e.g. *.internal.lan update.microsoft.com"));
    DialogParts::field(layout, tr("NEVER CAPTURE FROM THESE &ADDRESSES"), m_editExcludedSites);

    m_editMonitoredExtensions->setObjectName("editMonitoredExtensions");
    m_spinMinFileSize->setObjectName("spinMinFileSize");
    m_editExcludedSites->setObjectName("editExcludedSites");
    layout->addStretch(1);

    addPage(tab, tr("File types"));
}

void OptionsDialog::createSaveToTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);
    layout->setSpacing(12);

    m_editDefaultDir = new QLineEdit(tab);
    auto* btnBrowseDef = new QPushButton(tr("Browse..."), tab);
    btnBrowseDef->setAccessibleName(tr("Browse for the default download folder"));
    connect(btnBrowseDef, &QPushButton::clicked, this, &OptionsDialog::onBrowseDefaultDir);
    DialogParts::field(layout, tr("DEFAULT DOWNLOAD &FOLDER"), m_editDefaultDir, withBrowse(m_editDefaultDir, btnBrowseDef));

    m_editTempDir = new QLineEdit(tab);
    auto* btnBrowseTemp = new QPushButton(tr("Browse..."), tab);
    btnBrowseTemp->setAccessibleName(tr("Browse for the temporary folder"));
    connect(btnBrowseTemp, &QPushButton::clicked, this, &OptionsDialog::onBrowseTempDir);
    DialogParts::field(layout, tr("&TEMPORARY FOLDER"), m_editTempDir, withBrowse(m_editTempDir, btnBrowseTemp));
    m_editDefaultDir->setObjectName("editDefaultDir");
    m_editTempDir->setObjectName("editTempDir");
    // The engine keeps partial files next to its database; moving them needs a migration.
    laterPhase(m_editTempDir, tr("Partial files stay in the app data folder for now (planned with Phase 11 hardening)"));
    laterPhase(btnBrowseTemp, m_editTempDir->toolTip());

    section(layout, tr("CATEGORY FOLDERS"), tab);
    auto addCatRow = [&](const QString& label, QLineEdit*& edit) {
        edit = new QLineEdit(tab);
        auto* row = new QHBoxLayout();
        row->setSpacing(10);
        auto* name = new QLabel(label, tab);
        name->setFixedWidth(110);
        name->setBuddy(edit);
        auto* btn = new QPushButton(tr("Browse..."), tab);
        btn->setAccessibleName(tr("Browse for the %1 folder").arg(QString(label).remove(QLatin1Char('&'))));
        connect(btn, &QPushButton::clicked, this, [this, edit]() { onBrowseCategoryDir(edit); });
        row->addWidget(name);
        row->addWidget(edit, 1);
        row->addWidget(btn);
        layout->addLayout(row);
    };
    addCatRow(tr("&Compressed"), m_editCatCompressed);
    addCatRow(tr("&Documents"), m_editCatDocuments);
    addCatRow(tr("&Music"), m_editCatMusic);
    addCatRow(tr("&Programs"), m_editCatPrograms);
    addCatRow(tr("&Video"), m_editCatVideo);

    m_chkRememberCatFolder = new QCheckBox(tr("Remember the download folder for each category"), tab);
    layout->addWidget(m_chkRememberCatFolder);
    layout->addStretch(1);

    addPage(tab, tr("Save to"));
}

void OptionsDialog::createDownloadsTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);
    layout->setSpacing(6);

    m_chkStartImmediately = new QCheckBox(tr("Start browser downloads immediately (skip the file info dialog)"), tab);
    m_chkStartImmediately->setObjectName("chkStartImmediately");
    m_chkShowCompleteDialog = new QCheckBox(tr("Show the Download complete dialog"), tab);
    m_chkOpenFileOnComplete = new QCheckBox(tr("Open the file when the download completes"), tab);
    m_chkOpenFolderOnComplete = new QCheckBox(tr("Open the containing folder when finished"), tab);
    layout->addWidget(m_chkStartImmediately);
    layout->addWidget(m_chkShowCompleteDialog);
    layout->addWidget(m_chkOpenFileOnComplete);
    layout->addWidget(m_chkOpenFolderOnComplete);
    layout->addSpacing(8);

    m_comboDuplicatePolicy = new QComboBox(tab);
    m_comboDuplicatePolicy->setObjectName("comboDuplicatePolicy");
    m_comboDuplicatePolicy->addItem(tr("Keep both (add a number)"), "rename");
    m_comboDuplicatePolicy->addItem(tr("Overwrite"), "overwrite");
    m_comboDuplicatePolicy->addItem(tr("Ask me what to do"), "ask");
    DialogParts::field(layout, tr("WHEN A FILE ALREADY &EXISTS"), m_comboDuplicatePolicy);

    section(layout, tr("ANTIVIRUS"), tab);
    m_chkAntivirusEnabled = new QCheckBox(tr("Scan completed downloads with an antivirus program"), tab);
    layout->addWidget(m_chkAntivirusEnabled);
    m_editAntivirusCommand = new QLineEdit(tab);
    m_editAntivirusCommand->setPlaceholderText(tr("/usr/bin/clamscan or C:\\Program Files\\..."));
    auto* btnBrowseAv = new QPushButton(tr("Browse..."), tab);
    btnBrowseAv->setAccessibleName(tr("Browse for the antivirus program"));
    connect(btnBrowseAv, &QPushButton::clicked, this, &OptionsDialog::onBrowseAntivirusCommand);
    DialogParts::field(layout, tr("&PROGRAM"), m_editAntivirusCommand, withBrowse(m_editAntivirusCommand, btnBrowseAv));
    m_editAntivirusArgs = new QLineEdit(tab);
    m_editAntivirusArgs->setPlaceholderText(tr("Optional (the file path is added at the end)"));
    DialogParts::field(layout, tr("ARGU&MENTS"), m_editAntivirusArgs);
    layout->addStretch(1);

    addPage(tab, tr("Downloads"));
}

void OptionsDialog::createConnectionTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);
    layout->setSpacing(14);

    m_spinMaxConnPerDownload = new QSpinBox(tab);
    m_spinMaxConnPerDownload->setObjectName("spinMaxConnPerDownload");
    m_spinMaxConnPerDownload->setRange(1, 32);
    m_spinMaxConnPerServer = new QSpinBox(tab);
    m_spinMaxConnPerServer->setRange(1, 64);
    pair(layout, tr("CONNECTIONS PER &DOWNLOAD"), m_spinMaxConnPerDownload,
         tr("CONNECTIONS PER &SERVER"), m_spinMaxConnPerServer);

    m_spinTimeoutSeconds = new QSpinBox(tab);
    m_spinTimeoutSeconds->setObjectName("spinTimeoutSeconds");
    m_spinTimeoutSeconds->setRange(1, 3600);
    m_spinTimeoutSeconds->setSuffix(tr(" sec"));
    m_spinTimeoutSeconds->setToolTip(tr("A connection that receives no data for this long is retried"));
    m_spinMaxRetries = new QSpinBox(tab);
    m_spinMaxRetries->setObjectName("spinMaxRetries");
    m_spinMaxRetries->setRange(0, 100);
    m_spinMaxRetries->setToolTip(tr("Retries per connection without progress before the download fails"));
    pair(layout, tr("&TIMEOUT"), m_spinTimeoutSeconds, tr("RETRIES ON &ERROR"), m_spinMaxRetries);

    // Global speed limiter in a card (board "Connection").
    auto* card = new QFrame(tab);
    card->setObjectName("limiterCard");
    card->setProperty("dfCard", true);
    auto* cardCol = new QVBoxLayout(card);
    cardCol->setContentsMargins(14, 12, 14, 12);
    cardCol->setSpacing(6);
    m_spinGlobalSpeedLimit = new QSpinBox(card);
    m_spinGlobalSpeedLimit->setObjectName("spinGlobalSpeedLimit");
    m_spinGlobalSpeedLimit->setRange(0, 10000000);
    m_spinGlobalSpeedLimit->setSingleStep(50);
    m_spinGlobalSpeedLimit->setSuffix(tr(" KB/s (0 = unlimited)"));
    DialogParts::field(cardCol, tr("GLOBAL SPEED &LIMITER"), m_spinGlobalSpeedLimit);
    layout->addWidget(card);

    // P7-6: yt-dlp for "extended site support". Empty: the copy next to the app (the Windows
    // package bundles one, approved 2026-11-21), else yt-dlp on PATH.
    m_editYtdlpPath = new QLineEdit(tab);
    m_editYtdlpPath->setObjectName("editYtdlpPath");
    m_editYtdlpPath->setPlaceholderText(tr("empty: bundled yt-dlp, else yt-dlp on PATH"));
    DialogParts::field(layout, tr("&YT-DLP PROGRAM"), m_editYtdlpPath);
    layout->addStretch(1);

    addPage(tab, tr("Connection"));
}

void OptionsDialog::createProxyTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);
    layout->setSpacing(12);

    m_comboProxyMode = new QComboBox(tab);
    m_comboProxyMode->setObjectName("comboProxyMode");
    m_comboProxyMode->addItem(tr("No proxy (direct connection)"), "direct");
    m_comboProxyMode->addItem(tr("Use the system proxy (http_proxy / https_proxy / all_proxy)"), "system");
    m_comboProxyMode->addItem(tr("Manual proxy configuration"), "manual");
    DialogParts::field(layout, tr("&CONNECTION"), m_comboProxyMode);

    m_proxyManualBox = new QWidget(tab);
    auto* form = new QVBoxLayout(m_proxyManualBox);
    form->setContentsMargins(0, 0, 0, 0);
    form->setSpacing(12);
    m_comboProxyType = new QComboBox(m_proxyManualBox);
    m_comboProxyType->setObjectName("comboProxyType");
    m_comboProxyType->addItem(tr("HTTP"), "http");
    m_comboProxyType->addItem(tr("HTTPS"), "https");
    m_comboProxyType->addItem(tr("SOCKS5 (also used for FTP)"), "socks5");
    m_editProxyHost = new QLineEdit(m_proxyManualBox);
    m_editProxyHost->setObjectName("editProxyHost");
    m_editProxyHost->setPlaceholderText(tr("proxy.example.com"));
    m_spinProxyPort = new QSpinBox(m_proxyManualBox);
    m_spinProxyPort->setObjectName("spinProxyPort");
    m_spinProxyPort->setRange(1, 65535);
    auto* hostRow = new QHBoxLayout();
    hostRow->setSpacing(12);
    auto* typeCol = new QVBoxLayout();
    DialogParts::field(typeCol, tr("T&YPE"), m_comboProxyType);
    auto* hostCol = new QVBoxLayout();
    DialogParts::field(hostCol, tr("&HOST"), m_editProxyHost);
    auto* portCol = new QVBoxLayout();
    DialogParts::field(portCol, tr("P&ORT"), m_spinProxyPort);
    hostRow->addLayout(typeCol, 1);
    hostRow->addLayout(hostCol, 2);
    hostRow->addLayout(portCol, 1);
    form->addLayout(hostRow);

    m_editProxyUser = new QLineEdit(m_proxyManualBox);
    m_editProxyUser->setObjectName("editProxyUser");
    m_editProxyUser->setPlaceholderText(tr("optional"));
    // P7-5: the password goes to the system keyring and is never shown again.
    m_editProxyPassword = new QLineEdit(m_proxyManualBox);
    m_editProxyPassword->setObjectName("editProxyPassword");
    m_editProxyPassword->setEchoMode(QLineEdit::Password);
    m_btnForgetProxyPassword = new QPushButton(tr("Forget"), m_proxyManualBox);
    m_btnForgetProxyPassword->setObjectName("btnForgetProxyPassword");
    m_btnForgetProxyPassword->setToolTip(tr("Remove the saved proxy password from the system keyring"));
    m_btnForgetProxyPassword->setAccessibleName(tr("Forget the saved proxy password"));
    auto* userRow = new QHBoxLayout();
    userRow->setSpacing(12);
    auto* userCol = new QVBoxLayout();
    DialogParts::field(userCol, tr("&USER NAME"), m_editProxyUser);
    auto* pwCol = new QVBoxLayout();
    DialogParts::field(pwCol, tr("PASS&WORD"), m_editProxyPassword, withBrowse(m_editProxyPassword, m_btnForgetProxyPassword));
    userRow->addLayout(userCol, 1);
    userRow->addLayout(pwCol, 1);
    form->addLayout(userRow);
    connect(m_btnForgetProxyPassword, &QPushButton::clicked, this, [this]() {
        m_forgetProxyPassword = true;
        m_editProxyPassword->clear();
        m_editProxyPassword->setPlaceholderText(tr("Removed when you click OK"));
        m_btnForgetProxyPassword->setEnabled(false);
    });
    m_editProxyBypass = new QLineEdit(m_proxyManualBox);
    m_editProxyBypass->setObjectName("editProxyBypass");
    m_editProxyBypass->setPlaceholderText(tr("localhost, *.intranet.example, 10.0.0.0/8"));
    DialogParts::field(form, tr("DON'T USE THE PROXY &FOR"), m_editProxyBypass);
    layout->addWidget(m_proxyManualBox);

    auto* lblFtp = new QLabel(
        tr("The password is stored in your system keyring. FTP downloads use the proxy only when it "
           "is SOCKS5. Browser links never reach local or private addresses through a proxy."), tab);
    lblFtp->setWordWrap(true);
    setThemeRole(lblFtp, "muted");
    layout->addWidget(lblFtp);

    connect(m_comboProxyMode, &QComboBox::currentIndexChanged, this, [this]() { updateProxyFields(); });
    layout->addStretch(1);

    addPage(tab, tr("Proxy"));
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
    layout->setSpacing(10);

    // The saved sites (the Site logins dialog's desktop index; no password is read here).
    auto* list = new QListWidget(tab);
    list->setObjectName("listSavedSites");
    list->setAccessibleName(tr("Saved site logins"));
    list->setItemDelegate(new TwoLineDelegate(true, list));
    list->setSelectionMode(QAbstractItemView::NoSelection);
    list->setFocusPolicy(Qt::NoFocus);
    const QVariantMap index = QSettings().value(QStringLiteral("siteLogins/users")).toMap();
    for (auto it = index.cbegin(); it != index.cend(); ++it) {
        auto* item = new QListWidgetItem(it.key(), list);
        item->setData(TwoLineDelegate::SubtitleRole, it.value().toString());
    }
    list->setVisible(!index.isEmpty());
    layout->addWidget(list, 1);
    auto* empty = new QLabel(tr("No saved logins yet. Passwords are stored in your system keyring."), tab);
    empty->setObjectName("lblNoLogins");
    empty->setWordWrap(true);
    setThemeRole(empty, "muted");
    empty->setVisible(index.isEmpty());
    layout->addWidget(empty);

    m_btnSiteManager = new QPushButton(tr("Open site manager"), tab);
    m_btnSiteManager->setObjectName("btnSiteManager");
    m_btnSiteManager->setProperty("dfDashed", true);
    m_btnSiteManager->setMinimumHeight(40);
    connect(m_btnSiteManager, &QPushButton::clicked, this, &OptionsDialog::onOpenSiteManager);
    layout->addWidget(m_btnSiteManager);
    if (index.isEmpty()) layout->addStretch(1);

    addPage(tab, tr("Site logins"));
}

void OptionsDialog::createSoundsTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);
    layout->setSpacing(8);

    m_chkSoundsEnabled = new QCheckBox(tr("Play event sounds"), tab);
    m_chkSoundsEnabled->setObjectName("chkSoundsEnabled");
    layout->addWidget(m_chkSoundsEnabled);

    // One card per event (board "Sounds"): name, the file, Browse.
    auto addSoundRow = [&](const QString& label, QLineEdit*& edit) {
        auto* card = new QFrame(tab);
        card->setProperty("dfCard", true);
        auto* row = new QHBoxLayout(card);
        row->setContentsMargins(12, 8, 8, 8);
        row->setSpacing(10);
        edit = new QLineEdit(card);
        edit->setPlaceholderText(tr("system default, or a .wav/.ogg file"));
        auto* name = new QLabel(label, card);
        name->setFixedWidth(150);
        name->setBuddy(edit);
        auto* btn = new QPushButton(tr("Browse..."), card);
        btn->setAccessibleName(tr("Browse for the %1 sound").arg(QString(label).remove(QLatin1Char('&'))));
        connect(btn, &QPushButton::clicked, this, [this, edit]() { onBrowseSound(edit); });
        row->addWidget(name);
        row->addWidget(edit, 1);
        row->addWidget(btn);
        layout->addWidget(card);
    };
    addSoundRow(tr("Download &complete"), m_editSoundComplete);
    addSoundRow(tr("Download &failed"), m_editSoundError);
    addSoundRow(tr("&Queue finished"), m_editSoundQueueFinished);
    layout->addStretch(1);

    addPage(tab, tr("Sounds"));
}

namespace {

// A preview of one theme inside a theme card, painted from that theme's tokens (not the
// current ones). `split` paints Light on the left and Dark on the right (System).
class ThemeSwatch : public QWidget {
public:
    ThemeSwatch(const ThemeTokens::Colours* only, QWidget* parent) : QWidget(parent), m_only(only)
    {
        setObjectName("themeSwatch");
        setFixedHeight(64);
        setAttribute(Qt::WA_TransparentForMouseEvents);
    }

protected:
    void paintEvent(QPaintEvent*) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        QPainterPath clip;
        clip.addRoundedRect(QRectF(rect()), 10, 10);
        p.setClipPath(clip);
        if (m_only) {
            paintTheme(p, rect(), *m_only);
        } else {
            const int half = width() / 2;
            paintTheme(p, QRect(0, 0, half, height()), ThemeTokens::kLight);
            paintTheme(p, QRect(half, 0, width() - half, height()), ThemeTokens::kDark);
        }
        p.setClipping(false);
        p.setPen(QPen(QColor(currentThemeColours().border), 1));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5), 10, 10);
    }

private:
    // A tiny window: background, a surface title strip and a primary button.
    static void paintTheme(QPainter& p, const QRect& r, const ThemeTokens::Colours& c)
    {
        p.fillRect(r, QColor(c.background));
        p.fillRect(QRect(r.left(), r.top(), r.width(), 16), QColor(c.surface));
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(c.primary));
        p.drawRoundedRect(QRectF(r.left() + 10, r.top() + 24, 28, 10), 5, 5);
        p.setBrush(QColor(c.muted));
        p.drawRoundedRect(QRectF(r.left() + 44, r.top() + 26, qMax(8, r.width() - 56), 6), 3, 3);
    }

    const ThemeTokens::Colours* m_only;
};

} // namespace

void OptionsDialog::createAppearanceTab()
{
    auto* tab = new QWidget();
    auto* layout = new QVBoxLayout(tab);
    layout->setSpacing(12);

    auto* capsTheme = new QLabel(tr("INTERFACE THEME"), tab);
    capsTheme->setProperty("dfCaps", true);
    layout->addWidget(capsTheme);

    // The stored value lives in the combo (load/save use it); the cards drive it.
    m_comboTheme = new QComboBox(tab);
    m_comboTheme->setObjectName("comboTheme");
    m_comboTheme->addItem(tr("System (follow the OS)"), "system");
    m_comboTheme->addItem(tr("Dark"), "dark");
    m_comboTheme->addItem(tr("Light"), "light");
    m_comboTheme->setVisible(false);

    auto* cards = new QHBoxLayout();
    cards->setSpacing(12);
    // One radio-style group: Tab reaches the chosen card, the arrow keys move between cards.
    auto* cardGroup = new QButtonGroup(tab);
    cardGroup->setExclusive(true);
    const struct { const char* value; const char* name; QString label; const ThemeTokens::Colours* tokens; } kinds[] = {
        {"system", "themeCardSystem", tr("System"), nullptr},
        {"dark", "themeCardDark", tr("Dark"), &ThemeTokens::kDark},
        {"light", "themeCardLight", tr("Light"), &ThemeTokens::kLight},
    };
    for (int i = 0; i < 3; ++i) {
        auto* card = new QPushButton(tab);
        card->setObjectName(QLatin1String(kinds[i].name));
        card->setProperty("dfThemeCard", true);
        card->setCheckable(true);
        cardGroup->addButton(card);
        card->setAccessibleName(kinds[i].label);
        card->setMinimumHeight(112);
        auto* inner = new QVBoxLayout(card);
        inner->setContentsMargins(10, 10, 10, 10);
        inner->setSpacing(10);
        inner->addWidget(new ThemeSwatch(kinds[i].tokens, card));
        auto* name = new QLabel(kinds[i].label, card);
        name->setStyleSheet(QStringLiteral("font-size: 14px; font-weight: bold;"));
        name->setAttribute(Qt::WA_TransparentForMouseEvents);
        inner->addWidget(name);
        const QString value = QLatin1String(kinds[i].value);
        connect(card, &QPushButton::clicked, this, [this, value]() { onThemeCard(value); });
        m_themeCards[i] = card;
        cards->addWidget(card, 1);
    }
    connect(m_comboTheme, &QComboBox::currentIndexChanged, this, [this](int index) {
        if (index >= 0 && index < 3 && m_themeCards[index]) m_themeCards[index]->setChecked(true);
    });
    layout->addLayout(cards);

    auto* note = new QLabel(tr("System follows your operating system and switches automatically when it "
                               "changes. Choosing a card changes the whole app at once."), tab);
    note->setWordWrap(true);
    setThemeRole(note, "muted");
    layout->addWidget(note);

    auto* capsLang = new QLabel(tr("&LANGUAGE"), tab);
    capsLang->setProperty("dfCaps", true);
    layout->addWidget(capsLang);
    m_comboLanguage = new QComboBox(tab);
    m_comboLanguage->setObjectName("comboLanguage");
    m_comboLanguage->addItem(tr("English (en)"), "en");
    capsLang->setBuddy(m_comboLanguage);
    laterPhase(m_comboLanguage, tr("Translations are scaffolded (desktop/i18n) but none ship yet"));
    layout->addWidget(m_comboLanguage);
    layout->addStretch(1);

    addPage(tab, tr("Appearance"));
}

void OptionsDialog::onThemeCard(const QString& value)
{
    m_comboTheme->setCurrentIndex(m_comboTheme->findData(value));
    if (auto* app = qobject_cast<QApplication*>(QCoreApplication::instance()))
        applyAppTheme(*app, appearanceFromSetting(value)); // preview: the whole app changes
}

void OptionsDialog::reject()
{
    if (currentAppearance() != m_appearanceAtOpen) {
        if (auto* app = qobject_cast<QApplication*>(QCoreApplication::instance()))
            applyAppTheme(*app, m_appearanceAtOpen);
    }
    QDialog::reject();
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


#include "AboutDialog.h"
#include "AppPaths.h"
#include "AppTheme.h"
#include "DialogParts.h"
#include "EngineSettings.h"
#include "UpdateChecker.h"

#include <QApplication>
#include <QButtonGroup>
#include <QCheckBox>
#include <QDesktopServices>
#include <QDir>
#include <QFileDialog>
#include <QFrame>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QSettings>
#include <QUrl>
#include <QVBoxLayout>

namespace {

QLabel* logoLabel(int size, QWidget* parent)
{
    auto* logo = new QLabel(parent);
    logo->setObjectName(QStringLiteral("lblLogo"));
    logo->setPixmap(QPixmap(QStringLiteral(":/branding/app-logo.png"))
                        .scaled(size, size, Qt::KeepAspectRatio, Qt::SmoothTransformation));
    logo->setFixedSize(size, size);
    logo->setAccessibleName(QStringLiteral("DownloadForge"));
    return logo;
}

QLabel* bigName(int px, QWidget* parent)
{
    auto* name = new QLabel(QStringLiteral("DownloadForge"), parent);
    name->setObjectName(QStringLiteral("lblTitle"));
    name->setProperty("dfTitle", true);
    name->setStyleSheet(QStringLiteral("font-size: %1px;").arg(px));
    name->setAlignment(Qt::AlignCenter);
    return name;
}

} // namespace

AboutDialog::AboutDialog(QWidget* parent) : QDialog(parent)
{
    setWindowTitle(tr("About DownloadForge"));
    setObjectName(QStringLiteral("aboutDialog"));
    setMinimumSize(480, 380);
    auto* col = new QVBoxLayout(this);
    col->setContentsMargins(28, 28, 28, 22);
    col->setSpacing(8);
    col->addWidget(logoLabel(96, this), 0, Qt::AlignHCenter);
    col->addWidget(bigName(26, this));
    // The real build: the engine library's version (the board's [VERSION]) and its C-ABI.
    auto* version = new QLabel(tr("Version %1 · Engine ABI %2").arg(QString::fromUtf8(df_version())).arg(df_abi_version()), this);
    version->setObjectName(QStringLiteral("lblVersion"));
    version->setProperty("dfMono", true);
    version->setAlignment(Qt::AlignCenter);
    version->setTextInteractionFlags(Qt::TextSelectableByMouse);
    setThemeRole(version, "muted");
    col->addWidget(version);
    auto* about = new QLabel(tr("A multi-connection download manager for Linux, Windows and Android."), this);
    about->setObjectName(QStringLiteral("lblAbout"));
    about->setWordWrap(true);
    about->setAlignment(Qt::AlignCenter);
    setThemeRole(about, "muted");
    col->addWidget(about);
    m_lblUpdate = new QLabel(this);
    m_lblUpdate->setObjectName(QStringLiteral("lblUpdate"));
    m_lblUpdate->setAlignment(Qt::AlignCenter);
    m_lblUpdate->setWordWrap(true);
    m_lblUpdate->hide();
    col->addSpacing(6);
    col->addWidget(m_lblUpdate, 0, Qt::AlignHCenter);
    col->addStretch(1);

    auto* buttons = new QHBoxLayout();
    buttons->setSpacing(10);
    buttons->addStretch(1);
    m_btnCheck = new QPushButton(tr("Check for updates"), this);
    m_btnCheck->setObjectName(QStringLiteral("btnCheck"));
    auto* close = new QPushButton(tr("Close"), this);
    close->setObjectName(QStringLiteral("btnClose"));
    close->setProperty("accent", true); // the dialog's main action (P13-3)
    close->setDefault(true);
    buttons->addWidget(m_btnCheck);
    buttons->addWidget(close);
    buttons->addStretch(1);
    col->addLayout(buttons);
    connect(close, &QPushButton::clicked, this, &QDialog::accept);

    // The same GitHub feed as Help > Check for updates; the answer shows in the dialog.
    m_checker = new UpdateChecker(this);
    connect(m_checker, &UpdateChecker::alreadyLatest, this, [this]() {
        showUpdateState(tr("You are up to date"), "success");
    });
    connect(m_checker, &UpdateChecker::updateAvailable, this, [this](const QString& latest, const QString&, const QString& url) {
        m_releasePage = url;
        showUpdateState(tr("Version %1 is available").arg(latest), "warning");
        m_btnCheck->setText(tr("Open release page"));
    });
    connect(m_checker, &UpdateChecker::checkFailed, this, [this](const QString& error) {
        showUpdateState(tr("Could not check for updates: %1").arg(error), "warning");
    });
    connect(m_btnCheck, &QPushButton::clicked, this, [this]() {
        if (!m_releasePage.isEmpty()) {
            QDesktopServices::openUrl(QUrl(m_releasePage));
            return;
        }
        showUpdateState(tr("Checking..."), "muted");
        m_checker->checkForUpdates(false);
    });
}

void AboutDialog::showUpdateState(const QString& text, const char* tone)
{
    m_lblUpdate->setText(text);
    m_lblUpdate->setProperty("dfNote", QString::fromLatin1(tone));
    m_lblUpdate->style()->unpolish(m_lblUpdate);
    m_lblUpdate->style()->polish(m_lblUpdate);
    m_lblUpdate->show();
}

// ---------------------------------------------------------------------------------------------

bool FirstRunDialog::isPending()
{
    return !QSettings().value(QStringLiteral("ui/firstRunDone"), false).toBool();
}

void FirstRunDialog::markDone()
{
    QSettings().setValue(QStringLiteral("ui/firstRunDone"), true);
}

FirstRunDialog::FirstRunDialog(df_engine_handle_t engine, QWidget* parent)
    : QDialog(parent), m_engine(engine)
{
    using namespace DialogParts;
    setWindowTitle(tr("Welcome to DownloadForge"));
    setObjectName(QStringLiteral("firstRunDialog"));
    resize(740, 560);
    m_folder = AppPaths::downloadsDir();
    m_themeAtOpen = EngineSettings::get(engine, "appearance.theme", "dark");
    m_theme = m_themeAtOpen;

    auto* row = new QHBoxLayout(this);
    row->setContentsMargins(0, 0, 0, 0);
    row->setSpacing(0);

    // Hero panel (hero -> background gradient): logo, name, tagline.
    auto* hero = new QFrame(this);
    hero->setObjectName(QStringLiteral("firstRunHero"));
    hero->setProperty("dfHeroPanel", true);
    hero->setFixedWidth(260);
    auto* heroCol = new QVBoxLayout(hero);
    heroCol->setContentsMargins(24, 24, 24, 24);
    heroCol->setSpacing(16);
    heroCol->addStretch(1);
    heroCol->addWidget(logoLabel(128, hero), 0, Qt::AlignHCenter);
    heroCol->addWidget(bigName(24, hero));
    auto* tagline = new QLabel(tr("Forge every file faster."), hero);
    tagline->setAlignment(Qt::AlignCenter);
    setThemeRole(tagline, "muted");
    heroCol->addWidget(tagline);
    heroCol->addStretch(1);
    row->addWidget(hero);

    auto* pane = new QWidget(this);
    auto* col = new QVBoxLayout(pane);
    col->setContentsMargins(30, 30, 30, 22);
    col->setSpacing(14);
    col->addWidget(caps(tr("WELCOME, 3 QUICK STEPS"), nullptr, pane));

    // One step card: number, title, description, and a control on the right.
    const auto step = [pane, col](int n, const QString& title, QLabel** desc, QWidget* control) {
        auto* card = new QFrame(pane);
        card->setObjectName(QStringLiteral("step%1").arg(n));
        card->setProperty("dfCard", true);
        auto* r = new QHBoxLayout(card);
        r->setContentsMargins(14, 12, 14, 12);
        r->setSpacing(14);
        auto* num = new QLabel(QString::number(n), card);
        num->setProperty("dfStepNumber", true);
        num->setAlignment(Qt::AlignCenter);
        num->setFixedSize(32, 32);
        r->addWidget(num);
        auto* texts = new QVBoxLayout();
        texts->setSpacing(2);
        auto* t = new QLabel(title, card);
        t->setStyleSheet(QStringLiteral("font-size: 14px; font-weight: 600;"));
        texts->addWidget(t);
        *desc = new QLabel(card);
        (*desc)->setWordWrap(true);
        (*desc)->setStyleSheet(QStringLiteral("font-size: 12px;"));
        setThemeRole(*desc, "muted");
        texts->addWidget(*desc);
        r->addLayout(texts, 1);
        if (control) {
            control->setParent(card);
            r->addWidget(control);
        }
        col->addWidget(card);
    };

    auto* change = new QPushButton(tr("Change..."));
    change->setObjectName(QStringLiteral("btnFolder"));
    change->setAccessibleName(tr("Change the download folder"));
    step(1, tr("Choose a download folder"), &m_lblFolder, change);
    m_lblFolder->setObjectName(QStringLiteral("lblFolder"));
    m_lblFolder->setText(QDir::toNativeSeparators(m_folder));
    connect(change, &QPushButton::clicked, this, &FirstRunDialog::chooseFolder);

    QLabel* browserDesc = nullptr;
    auto* browserState = new QLabel(tr("Optional"));
    setThemeRole(browserState, "accent");
    step(2, tr("Connect your browser"), &browserDesc, browserState);
    browserDesc->setText(tr("Install the DownloadForge extension in Chrome, Firefox, Edge or Brave; "
                            "its downloads then come here."));

    m_chkLogin = new QCheckBox(tr("On"));
    m_chkLogin->setObjectName(QStringLiteral("chkStartOnLogin"));
    m_chkLogin->setAccessibleName(tr("Start DownloadForge when I sign in"));
    m_chkLogin->setChecked(EngineSettings::getBool(engine, "general.start_on_login", false));
    QLabel* loginDesc = nullptr;
    step(3, tr("Start with the tray"), &loginDesc, m_chkLogin);
    loginDesc->setText(tr("Keep DownloadForge running when you sign in."));

    col->addSpacing(4);
    col->addWidget(caps(tr("THEME"), nullptr, pane));
    auto* themes = new QHBoxLayout();
    themes->setSpacing(8);
    auto* group = new QButtonGroup(this);
    const struct { const char* value; QString label; } kinds[] = {
        {"dark", tr("Dark")}, {"light", tr("Light")}, {"system", tr("System")},
    };
    for (int i = 0; i < 3; ++i) {
        auto* b = new QPushButton(kinds[i].label, pane);
        b->setObjectName(QStringLiteral("btnTheme%1").arg(kinds[i].label));
        b->setCheckable(true);
        b->setProperty("dfThemeChoice", true);
        b->setChecked(m_theme == QLatin1String(kinds[i].value));
        group->addButton(b);
        const QString value = QLatin1String(kinds[i].value);
        connect(b, &QPushButton::clicked, this, [this, value]() { pickTheme(value); });
        themes->addWidget(b, 1);
        m_themeButtons[i] = b;
    }
    col->addLayout(themes);
    col->addStretch(1);

    auto* buttons = new QHBoxLayout();
    buttons->setSpacing(10);
    buttons->addStretch(1);
    auto* skip = new QPushButton(tr("Skip"), pane);
    skip->setObjectName(QStringLiteral("btnSkip"));
    auto* go = new QPushButton(tr("Get started"), pane);
    go->setObjectName(QStringLiteral("btnStart"));
    go->setProperty("accent", true); // the dialog's main action (P13-3)
    go->setDefault(true);
    buttons->addWidget(skip);
    buttons->addWidget(go);
    col->addLayout(buttons);
    row->addWidget(pane, 1);
    connect(skip, &QPushButton::clicked, this, &FirstRunDialog::reject);
    connect(go, &QPushButton::clicked, this, &FirstRunDialog::finish);
}

void FirstRunDialog::chooseFolder()
{
    const QString dir = QFileDialog::getExistingDirectory(this, tr("Choose a download folder"), m_folder);
    if (dir.isEmpty()) return;
    m_folder = dir;
    m_lblFolder->setText(QDir::toNativeSeparators(dir));
}

void FirstRunDialog::pickTheme(const QString& value)
{
    m_theme = value;
    if (auto* app = qobject_cast<QApplication*>(QCoreApplication::instance()))
        applyAppTheme(*app, appearanceFromSetting(value)); // preview: the whole app changes
}

void FirstRunDialog::finish()
{
    if (m_engine) {
        EngineSettings::set(m_engine, "downloads.default_directory", m_folder);
        EngineSettings::set(m_engine, "general.start_on_login", m_chkLogin->isChecked() ? "true" : "false");
        EngineSettings::set(m_engine, "appearance.theme", m_theme);
    }
    markDone();
    emit settingsApplied();
    accept();
}

void FirstRunDialog::reject()
{
    // Skip (or closing the window): nothing is saved and the theme preview is undone.
    if (m_theme != m_themeAtOpen) {
        if (auto* app = qobject_cast<QApplication*>(QCoreApplication::instance()))
            applyAppTheme(*app, appearanceFromSetting(m_themeAtOpen));
    }
    markDone();
    QDialog::reject();
}

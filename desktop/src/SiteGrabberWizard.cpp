#include "SiteGrabberWizard.h"
#include "AppTheme.h"
#include "DialogParts.h"
#include <QGridLayout>
#include <QStyle>
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QFormLayout>
#include <QMessageBox>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QApplication>
#include <QPointer>
#include <QRegularExpression>

SiteGrabberWizard::SiteGrabberWizard(df_engine_handle_t engineHandle, QWidget* parent)
    : QDialog(parent), m_engineHandle(engineHandle)
{
    using namespace DialogParts;
    setWindowTitle(tr("DownloadForge Site Grabber"));
    resize(660, 560);

    auto* rootLayout = new QVBoxLayout(this);
    rootLayout->setContentsMargins(0, 0, 0, 0);
    rootLayout->setSpacing(0);

    // Header: title, step bars, "STEP n OF 3".
    QHBoxLayout* headRow = nullptr;
    rootLayout->addWidget(header(this, tr("Site grabber"), &headRow));
    auto* bars = new QHBoxLayout();
    bars->setSpacing(6);
    for (int i = 0; i < 3; ++i) {
        m_stepBars[i] = new QFrame(this);
        m_stepBars[i]->setObjectName(QStringLiteral("stepBar%1").arg(i));
        m_stepBars[i]->setFixedSize(28, 6);
        bars->addWidget(m_stepBars[i]);
    }
    headRow->addLayout(bars);
    m_stepLabel = caps(QString(), nullptr, this);
    m_stepLabel->setObjectName("lblStep");
    headRow->addWidget(m_stepLabel);

    m_pages = new QStackedWidget(this);
    m_pages->setObjectName("grabberPages");
    const auto page = [this](const QString& title) {
        auto* w = new QWidget(m_pages);
        auto* col = new QVBoxLayout(w);
        col->setContentsMargins(22, 18, 22, 18);
        col->setSpacing(12);
        auto* t = new QLabel(title, w);
        t->setObjectName("lblPageTitle");
        t->setProperty("dfTitle", true);
        t->setStyleSheet(QStringLiteral("font-size: 17px;"));
        col->addWidget(t);
        m_pages->addWidget(w);
        return col;
    };

    // Step 1: what to collect.
    QVBoxLayout* one = page(tr("What should we collect?"));
    QWidget* p1 = one->parentWidget();
    m_urlEdit = new QLineEdit(p1);
    m_urlEdit->setObjectName("startUrl");
    m_urlEdit->setPlaceholderText("https://docs.example.com/manuals/");
    field(one, tr("START &PAGE"), m_urlEdit);

    auto* depthRow = new QHBoxLayout();
    depthRow->setSpacing(14);
    m_depthSlider = new QSlider(Qt::Horizontal, p1);
    m_depthSlider->setObjectName("depthSlider");
    m_depthSlider->setRange(0, 5);
    m_depthSlider->setValue(1);
    auto* depthLabel = caps(tr("LINK &DEPTH"), m_depthSlider, p1);
    depthLabel->setFixedWidth(130);
    m_depthValue = new QLabel(QStringLiteral("1"), p1);
    m_depthValue->setObjectName("lblDepth");
    m_depthValue->setProperty("dfValue", true);
    m_depthValue->setFixedWidth(22);
    connect(m_depthSlider, &QSlider::valueChanged, this, [this](int v) { m_depthValue->setNum(v); });
    depthRow->addWidget(depthLabel);
    depthRow->addWidget(m_depthSlider, 1);
    depthRow->addWidget(m_depthValue);
    one->addLayout(depthRow);

    one->addWidget(caps(tr("FILE TYPES"), nullptr, p1));
    auto* grid = new QGridLayout();
    grid->setHorizontalSpacing(12);
    grid->setVerticalSpacing(4);
    const struct { const char* name; QString label; const char* exts; } kinds[] = {
        {"chkTypePdf", tr("PDF"), "pdf"},
        {"chkTypeArchives", tr("ZIP, 7Z"), "zip 7z rar tar gz"},
        {"chkTypeImages", tr("Images"), "jpg jpeg png gif webp svg"},
        {"chkTypeVideo", tr("Video"), "mp4 mkv webm avi mov"},
        {"chkTypeAudio", tr("Audio"), "mp3 m4a flac wav ogg"},
    };
    int cell = 0;
    for (const auto& k : kinds) {
        auto* box = new QCheckBox(k.label, p1);
        box->setObjectName(QLatin1String(k.name));
        m_typeBoxes.append({box, QLatin1String(k.exts)});
        grid->addWidget(box, cell / 3, cell % 3);
        ++cell;
    }
    m_customTypes = new QCheckBox(tr("Custom..."), p1);
    m_customTypes->setObjectName("chkTypeCustom");
    grid->addWidget(m_customTypes, cell / 3, cell % 3);
    one->addLayout(grid);
    m_fileTypesEdit = new QLineEdit(p1);
    m_fileTypesEdit->setObjectName("fileTypes");
    m_fileTypesEdit->setPlaceholderText(tr("Other extensions, e.g. epub iso"));
    m_fileTypesEdit->setAccessibleName(tr("Custom file types"));
    m_fileTypesEdit->setVisible(false);
    connect(m_customTypes, &QCheckBox::toggled, m_fileTypesEdit, &QWidget::setVisible);
    one->addWidget(m_fileTypesEdit);
    auto* allHint = new QLabel(tr("Nothing ticked: every file type is collected."), p1);
    setThemeRole(allHint, "muted");
    one->addWidget(allHint);

    m_sameDomainCheck = new QCheckBox(tr("Stay on this site only"), p1);
    m_sameDomainCheck->setObjectName("chkSameDomain");
    m_sameDomainCheck->setChecked(true);
    one->addWidget(m_sameDomainCheck);
    one->addStretch(1);

    // Step 2: limits and filters (not on the board; real crawl options, kept).
    QVBoxLayout* two = page(tr("Limits and filters"));
    QWidget* p2 = two->parentWidget();
    m_includeEdit = new QLineEdit(p2);
    m_includeEdit->setObjectName("includePatterns");
    m_includeEdit->setPlaceholderText(tr("e.g. /gallery/ (files whose address contains one of these)"));
    field(two, tr("&INCLUDE"), m_includeEdit);
    m_excludeEdit = new QLineEdit(p2);
    m_excludeEdit->setObjectName("excludePatterns");
    m_excludeEdit->setPlaceholderText(tr("e.g. /logout, ?sort= (skipped pages and files)"));
    field(two, tr("E&XCLUDE"), m_excludeEdit);
    auto* limits = new QHBoxLayout();
    limits->setSpacing(14);
    m_maxPagesSpin = new QSpinBox(p2);
    m_maxPagesSpin->setObjectName("maxPages");
    m_maxPagesSpin->setRange(1, 1000);
    m_maxPagesSpin->setValue(50);
    m_maxFilesSpin = new QSpinBox(p2);
    m_maxFilesSpin->setObjectName("maxFiles");
    m_maxFilesSpin->setRange(1, 10000);
    m_maxFilesSpin->setValue(500);
    m_delaySpin = new QSpinBox(p2);
    m_delaySpin->setObjectName("crawlDelayMs");
    m_delaySpin->setRange(0, 60000);
    m_delaySpin->setSingleStep(250);
    m_delaySpin->setSuffix(tr(" ms"));
    const struct { QString caption; QSpinBox* spin; } spins[] = {
        {tr("MAX P&AGES"), m_maxPagesSpin}, {tr("MAX &FILES"), m_maxFilesSpin}, {tr("DELA&Y"), m_delaySpin},
    };
    for (const auto& sp : spins) {
        auto* c = new QVBoxLayout();
        field(c, sp.caption, sp.spin);
        limits->addLayout(c, 1);
    }
    two->addLayout(limits);
    m_robotsCheck = new QCheckBox(tr("Respect robots.txt disallow rules"), p2);
    m_robotsCheck->setObjectName("chkRobots");
    m_robotsCheck->setChecked(true);
    two->addWidget(m_robotsCheck);
    two->addStretch(1);

    // Step 3: the scan. The found files open in the Link Picker.
    QVBoxLayout* three = page(tr("Scanning the site"));
    m_scanTitle = three->parentWidget()->findChild<QLabel*>("lblPageTitle");
    m_statusLabel = new QLabel(three->parentWidget());
    m_statusLabel->setObjectName("lblStatus");
    m_statusLabel->setWordWrap(true);
    setThemeRole(m_statusLabel, "muted");
    three->addWidget(m_statusLabel);
    auto* next = new QLabel(tr("When the scan ends, the files found open in a list where you choose what to download."),
                            three->parentWidget());
    next->setWordWrap(true);
    setThemeRole(next, "muted");
    three->addWidget(next);
    three->addStretch(1);
    rootLayout->addWidget(m_pages, 1);

    // Footer: Back (Cancel on step 1) | Next / Next: scan site / Scan again.
    QHBoxLayout* btnLayout = nullptr;
    rootLayout->addWidget(footer(this, &btnLayout));
    btnLayout->addStretch(1);
    m_backBtn = new QPushButton(this);
    m_backBtn->setObjectName("btnBack");
    m_cancelBtn = m_backBtn;
    connect(m_backBtn, &QPushButton::clicked, this, [this]() {
        const int step = m_pages->currentIndex();
        if (step == 0) reject(); else showStep(step - 1);
    });
    btnLayout->addWidget(m_backBtn);
    m_nextBtn = new QPushButton(tr("Next"), this);
    m_nextBtn->setObjectName("btnNext");
    m_nextBtn->setProperty("accent", true); // the main action of step 1 (P13-3)
    connect(m_nextBtn, &QPushButton::clicked, this, [this]() { showStep(1); });
    btnLayout->addWidget(m_nextBtn);
    m_startBtn = new QPushButton(tr("Next: scan site"), this);
    m_startBtn->setProperty("accent", true); // the main action of steps 2 and 3
    m_startBtn->setObjectName("startBtn");
    connect(m_startBtn, &QPushButton::clicked, this, &SiteGrabberWizard::onStartCrawl);
    btnLayout->addWidget(m_startBtn);
    showStep(0);
}

void SiteGrabberWizard::showStep(int step)
{
    m_pages->setCurrentIndex(step);
    m_stepLabel->setText(tr("STEP %1 OF 3").arg(step + 1));
    for (int i = 0; i < 3; ++i) {
        // Steps reached are primary, the rest the border colour (the canvas step bars).
        m_stepBars[i]->setStyleSheet(QString());
        m_stepBars[i]->setProperty("dfStep", i <= step ? QStringLiteral("on") : QStringLiteral("off"));
        m_stepBars[i]->style()->unpolish(m_stepBars[i]);
        m_stepBars[i]->style()->polish(m_stepBars[i]);
    }
    m_backBtn->setText(step == 0 ? tr("Cancel") : tr("Back"));
    m_nextBtn->setVisible(step == 0);
    m_startBtn->setVisible(step > 0);
    if (step == 1) m_startBtn->setText(tr("Next: scan site"));
    (step == 0 ? m_nextBtn : m_startBtn)->setDefault(true);
}

QString SiteGrabberWizard::startUrl() const {
    return m_urlEdit ? m_urlEdit->text().trimmed() : QString();
}

int SiteGrabberWizard::maxDepth() const {
    return m_depthSlider ? m_depthSlider->value() : 1;
}

bool SiteGrabberWizard::sameDomainOnly() const {
    return m_sameDomainCheck && m_sameDomainCheck->isChecked();
}

QString SiteGrabberWizard::fileTypes() const {
    QStringList parts;
    for (const auto& [box, exts] : m_typeBoxes)
        if (box->isChecked()) parts << exts;
    if (m_customTypes && m_customTypes->isChecked() && !m_fileTypesEdit->text().trimmed().isEmpty())
        parts << m_fileTypesEdit->text().trimmed();
    return parts.join(QLatin1Char(' '));
}

bool SiteGrabberWizard::respectRobotsTxt() const {
    return m_robotsCheck && m_robotsCheck->isChecked();
}

static QJsonArray splitList(const QString& text, bool asExtensions)
{
    QJsonArray out;
    for (QString part : text.split(QRegularExpression("[,\\s]+"), Qt::SkipEmptyParts)) {
        part = part.trimmed();
        if (asExtensions) part = part.toLower().remove(QRegularExpression("^\\.+"));
        if (!part.isEmpty()) out.append(part);
    }
    return out;
}

QByteArray SiteGrabberWizard::configJson() const
{
    QJsonObject cfg;
    cfg["start_url"] = startUrl();
    cfg["max_depth"] = maxDepth();
    cfg["same_domain_only"] = sameDomainOnly();
    cfg["respect_robots_txt"] = respectRobotsTxt();
    cfg["public_only"] = true; // grabbed links come from web pages (A5.15)
    cfg["max_pages"] = m_maxPagesSpin->value();
    cfg["max_files"] = m_maxFilesSpin->value();
    cfg["crawl_delay"] = m_delaySpin->value();
    cfg["file_types"] = splitList(fileTypes(), true);
    cfg["include_patterns"] = splitList(m_includeEdit->text(), false);
    cfg["exclude_patterns"] = splitList(m_excludeEdit->text(), false);
    return QJsonDocument(cfg).toJson(QJsonDocument::Compact);
}

namespace {
// Runs on an engine thread: hop to the UI thread; the wizard may be gone by then.
void spiderDone(void* user, int32_t rc, const char* json)
{
    auto* target = static_cast<QPointer<SiteGrabberWizard>*>(user);
    const QString text = QString::fromUtf8(json ? json : "");
    QMetaObject::invokeMethod(qApp, [target, rc, text]() {
        if (*target) (*target)->onCrawlDone(rc, text);
        delete target;
    }, Qt::QueuedConnection);
}
}

void SiteGrabberWizard::onStartCrawl() {
    const QString url = startUrl();
    showStep(2);
    m_scanTitle->setText(tr("Scanning the site"));
    if (url.isEmpty()) {
        m_scanTitle->setText(tr("No start page"));
        m_statusLabel->setText(tr("Please provide a starting URL."));
        m_startBtn->setText(tr("Scan again"));
        return;
    }
    if (!url.startsWith("http://", Qt::CaseInsensitive) && !url.startsWith("https://", Qt::CaseInsensitive)) {
        m_scanTitle->setText(tr("Scan stopped"));
        m_statusLabel->setText(tr("Only http:// and https:// URLs are supported."));
        m_startBtn->setText(tr("Scan again"));
        return;
    }
    if (!m_engineHandle) {
        m_statusLabel->setText(tr("Engine is not initialized."));
        return;
    }

    // Returns at once; the result arrives through spiderDone (A5.4).
    const QByteArray cfg = configJson();
    auto* target = new QPointer<SiteGrabberWizard>(this);
    if (df_spider_crawl(m_engineHandle, cfg.constData(), &spiderDone, target) != DF_OK) {
        delete target;
        m_statusLabel->setText(tr("Could not start the crawl."));
        return;
    }
    m_startBtn->setEnabled(false);
    m_backBtn->setEnabled(false);
    m_statusLabel->setText(tr("Crawling website, please wait..."));
}

void SiteGrabberWizard::onCrawlDone(int rc, const QString& json)
{
    m_startBtn->setEnabled(true);
    m_backBtn->setEnabled(true);
    m_startBtn->setText(tr("Scan again"));
    m_scanTitle->setText(tr("Scan stopped"));
    if (rc == DF_OK) {
        m_statusLabel->clear();
        emit crawlFinished(json);
        accept();
        return;
    }
    const QJsonObject err = QJsonDocument::fromJson(json.toUtf8()).object();
    if (err.value("error_code").toString() == "POLICY_BLOCKED") {
        m_statusLabel->setText(tr("Blocked: the Site Grabber only visits public internet addresses."));
    } else {
        m_statusLabel->setText(tr("Failed to crawl the website: %1").arg(err.value("message").toString()));
    }
}

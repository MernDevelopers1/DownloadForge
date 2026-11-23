#include "SiteGrabberWizard.h"
#include "DialogStyle.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QFormLayout>
#include <QMessageBox>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QApplication>
#include "AppTheme.h"
#include <QPointer>
#include <QRegularExpression>

SiteGrabberWizard::SiteGrabberWizard(df_engine_handle_t engineHandle, QWidget* parent)
    : QDialog(parent), m_engineHandle(engineHandle)
{
    setWindowTitle(tr("DownloadForge Site Grabber"));
    setMinimumWidth(460);
    setStyleSheet(
        "QDialog { background-color: #0D1117; color: #E6EDF3; }"
        "QLabel { color: #E6EDF3; font-size: 13px; }"
        "QLineEdit, QSpinBox { background-color: #161B22; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 6px; font-size: 13px; }"
        "QLineEdit:focus, QSpinBox:focus { border: 1px solid #00E5FF; }"
        "QCheckBox { color: #E6EDF3; font-size: 13px; spacing: 6px; }"
        "QPushButton { background-color: #21262D; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 6px 14px; font-weight: bold; font-size: 13px; }"
        "QPushButton:hover { background-color: #30363D; border-color: #8B949E; }"
        "QPushButton#startBtn { background-color: #00E5FF; color: #0D1117; border: 1px solid #00E5FF; }"
        "QPushButton#startBtn:hover { background-color: #33EBFF; }"
        + DialogStyle::disabledButtons({"startBtn"})
    );

    auto* rootLayout = new QVBoxLayout(this);
    rootLayout->setSpacing(14);
    rootLayout->setContentsMargins(16, 16, 16, 16);

    auto* header = new QLabel(tr("Configure Site Grabber exploration parameters:"), this);
    header->setStyleSheet("font-weight: bold; font-size: 14px; color: #00E5FF;");
    rootLayout->addWidget(header);

    auto* formLayout = new QFormLayout();
    formLayout->setSpacing(10);
    formLayout->setLabelAlignment(Qt::AlignRight);

    m_urlEdit = new QLineEdit(this);
    m_urlEdit->setObjectName("startUrl");
    m_urlEdit->setPlaceholderText("https://example.com/gallery/");
    formLayout->addRow(tr("Start URL:"), m_urlEdit);

    m_depthSpin = new QSpinBox(this);
    m_depthSpin->setRange(0, 5);
    m_depthSpin->setValue(1);
    formLayout->addRow(tr("Explore Depth:"), m_depthSpin);

    m_sameDomainCheck = new QCheckBox(tr("Stay within start domain only"), this);
    m_sameDomainCheck->setChecked(true);
    formLayout->addRow(QString(), m_sameDomainCheck);

    m_fileTypesEdit = new QLineEdit(this);
    m_fileTypesEdit->setPlaceholderText("e.g. png, jpg, zip, pdf (leave empty for all)");
    formLayout->addRow(tr("File Types:"), m_fileTypesEdit);

    m_includeEdit = new QLineEdit(this);
    m_includeEdit->setObjectName("includePatterns");
    m_includeEdit->setPlaceholderText(tr("e.g. /gallery/ (files whose address contains one of these)"));
    formLayout->addRow(tr("Include:"), m_includeEdit);

    m_excludeEdit = new QLineEdit(this);
    m_excludeEdit->setObjectName("excludePatterns");
    m_excludeEdit->setPlaceholderText(tr("e.g. /logout, ?sort= (skipped pages and files)"));
    formLayout->addRow(tr("Exclude:"), m_excludeEdit);

    m_maxPagesSpin = new QSpinBox(this);
    m_maxPagesSpin->setObjectName("maxPages");
    m_maxPagesSpin->setRange(1, 1000);
    m_maxPagesSpin->setValue(50);
    formLayout->addRow(tr("Max pages:"), m_maxPagesSpin);

    m_maxFilesSpin = new QSpinBox(this);
    m_maxFilesSpin->setObjectName("maxFiles");
    m_maxFilesSpin->setRange(1, 10000);
    m_maxFilesSpin->setValue(500);
    formLayout->addRow(tr("Max files:"), m_maxFilesSpin);

    m_delaySpin = new QSpinBox(this);
    m_delaySpin->setObjectName("crawlDelayMs");
    m_delaySpin->setRange(0, 60000);
    m_delaySpin->setSingleStep(250);
    m_delaySpin->setSuffix(tr(" ms"));
    formLayout->addRow(tr("Delay between pages:"), m_delaySpin);

    m_robotsCheck = new QCheckBox(tr("Respect robots.txt disallow rules"), this);
    m_robotsCheck->setChecked(true);
    formLayout->addRow(QString(), m_robotsCheck);

    rootLayout->addLayout(formLayout);

    m_statusLabel = new QLabel(this);
    m_statusLabel->setStyleSheet("color: #8B949E; font-size: 12px;");
    rootLayout->addWidget(m_statusLabel);

    auto* btnLayout = new QHBoxLayout();
    btnLayout->addStretch();

    m_cancelBtn = new QPushButton(tr("Cancel"), this);
    connect(m_cancelBtn, &QPushButton::clicked, this, &QDialog::reject);
    btnLayout->addWidget(m_cancelBtn);

    m_startBtn = new QPushButton(tr("Explore"), this);
    m_startBtn->setObjectName("startBtn");
    connect(m_startBtn, &QPushButton::clicked, this, &SiteGrabberWizard::onStartCrawl);
    btnLayout->addWidget(m_startBtn);

    rootLayout->addLayout(btnLayout);
}

QString SiteGrabberWizard::startUrl() const {
    return m_urlEdit ? m_urlEdit->text().trimmed() : QString();
}

int SiteGrabberWizard::maxDepth() const {
    return m_depthSpin ? m_depthSpin->value() : 1;
}

bool SiteGrabberWizard::sameDomainOnly() const {
    return m_sameDomainCheck && m_sameDomainCheck->isChecked();
}

QString SiteGrabberWizard::fileTypes() const {
    return m_fileTypesEdit ? m_fileTypesEdit->text().trimmed() : QString();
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
    if (url.isEmpty()) {
        m_statusLabel->setText(tr("Please provide a starting URL."));
        return;
    }
    if (!url.startsWith("http://", Qt::CaseInsensitive) && !url.startsWith("https://", Qt::CaseInsensitive)) {
        m_statusLabel->setText(tr("Only http:// and https:// URLs are supported."));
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
    m_statusLabel->setText(tr("Crawling website, please wait..."));
}

void SiteGrabberWizard::onCrawlDone(int rc, const QString& json)
{
    m_startBtn->setEnabled(true);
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

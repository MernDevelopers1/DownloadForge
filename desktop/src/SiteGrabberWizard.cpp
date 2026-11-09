#include "SiteGrabberWizard.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QFormLayout>
#include <QMessageBox>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QApplication>
#include "AppTheme.h"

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

void SiteGrabberWizard::onStartCrawl() {
    const QString url = startUrl();
    if (url.isEmpty()) {
        QMessageBox::warning(this, tr("Site Grabber"), tr("Please provide a starting URL."));
        return;
    }

    if (!url.startsWith("http://", Qt::CaseInsensitive) && !url.startsWith("https://", Qt::CaseInsensitive)) {
        QMessageBox::warning(this, tr("Site Grabber"), tr("Only http:// and https:// URLs are supported."));
        return;
    }

    if (!m_engineHandle) {
        QMessageBox::warning(this, tr("Site Grabber"), tr("Engine is not initialized."));
        return;
    }

    m_startBtn->setEnabled(false);
    m_statusLabel->setText(tr("Crawling website, please wait..."));
    QApplication::processEvents();

    QJsonObject cfg;
    cfg["start_url"] = url;
    cfg["max_depth"] = maxDepth();
    cfg["same_domain_only"] = sameDomainOnly();
    cfg["respect_robots_txt"] = respectRobotsTxt();
    cfg["public_only"] = true; // Always keep public_only for external input (A5.15)
    cfg["max_pages"] = 50;
    cfg["max_files"] = 500;

    const QString types = fileTypes();
    if (!types.isEmpty()) {
        QJsonArray inc;
        const QStringList exts = types.split(QRegularExpression("[,\\s]+"), Qt::SkipEmptyParts);
        for (const QString& ext : exts) {
            inc.append("." + ext.trimmed().toLower());
        }
        cfg["include_patterns"] = inc;
    }

    const QByteArray cfgBytes = QJsonDocument(cfg).toJson(QJsonDocument::Compact);
    char* outJson = nullptr;

    int rc = df_spider_crawl(m_engineHandle, cfgBytes.constData(), &outJson);

    m_startBtn->setEnabled(true);
    m_statusLabel->clear();

    if (rc == DF_OK && outJson) {
        QString results = QString::fromUtf8(outJson);
        df_string_free(outJson);
        emit crawlFinished(results);
        accept();
    } else {
        QMessageBox::critical(this, tr("Site Grabber Error"), tr("Failed to crawl the target website."));
    }
}


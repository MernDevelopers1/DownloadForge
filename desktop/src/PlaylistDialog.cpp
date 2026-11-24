#include "PlaylistDialog.h"
#include "AppTheme.h"
#include "AppPaths.h"
#include "EngineSettings.h"
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QFormLayout>
#include <QTableWidget>
#include <QHeaderView>
#include <QLineEdit>
#include <QComboBox>
#include <QCheckBox>
#include <QLabel>
#include <QPushButton>
#include <QFileDialog>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QUrl>
#include <QUrlQuery>
#include <QRegularExpression>

static QString sanitizeFolderName(const QString& name) {
    QString clean = name;
    clean.replace(QRegularExpression(R"([<>:"/\\|?*])"), "_");
    clean = clean.trimmed();
    if (clean.isEmpty()) clean = "Playlist";
    return clean;
}

static QString formatSeconds(double sec) {
    if (sec <= 0.0) return QStringLiteral("--:--");
    int total = static_cast<int>(sec);
    int h = total / 3600;
    int m = (total % 3600) / 60;
    int s = total % 60;
    if (h > 0) {
        return QStringLiteral("%1:%2:%3")
            .arg(h)
            .arg(m, 2, 10, QLatin1Char('0'))
            .arg(s, 2, 10, QLatin1Char('0'));
    }
    return QStringLiteral("%1:%2")
        .arg(m)
        .arg(s, 2, 10, QLatin1Char('0'));
}

PlaylistDialog::PlaylistDialog(df_engine_handle_t engineHandle, const QString& playlistJson, QWidget *parent)
    : QDialog(parent), m_engineHandle(engineHandle)
{
    setWindowTitle(tr("Download Playlist"));
    resize(700, 520);

    QJsonParseError err;
    QJsonDocument doc = QJsonDocument::fromJson(playlistJson.toUtf8(), &err);
    if (err.error == QJsonParseError::NoError && doc.isObject()) {
        QJsonObject root = doc.object();
        m_playlistId = root.value("id").toString();
        m_playlistTitle = root.value("title").toString();
        m_webpageUrl = root.value("webpage_url").toString();

        QJsonArray arr = root.value("entries").toArray();
        for (const auto& val : arr) {
            QJsonObject obj = val.toObject();
            PlaylistDialogEntry entry;
            entry.id = obj.value("id").toString();
            entry.title = obj.value("title").toString();
            entry.url = obj.value("url").toString();
            if (obj.contains("duration") && !obj.value("duration").isNull()) {
                entry.duration = obj.value("duration").toDouble();
            }
            if (obj.contains("unavailable_reason") && !obj.value("unavailable_reason").isNull()) {
                entry.unavailableReason = obj.value("unavailable_reason").toString();
                entry.selected = false;
            } else {
                entry.selected = true;
            }
            m_entries.append(entry);
        }
    }

    if (m_playlistTitle.isEmpty()) {
        m_playlistTitle = tr("Untitled Playlist");
    }

    setupUi();
    populateTable();
    updateButtons();
}

QSet<int> PlaylistDialog::parseRangeString(const QString& rangeStr, int maxIndex)
{
    QSet<int> result;
    if (maxIndex <= 0) return result;

    const QStringList parts = rangeStr.split(QLatin1Char(','), Qt::SkipEmptyParts);
    for (const QString& part : parts) {
        const QString p = part.trimmed();
        if (p.isEmpty()) continue;

        if (p.contains(QLatin1Char('-'))) {
            const QStringList dash = p.split(QLatin1Char('-'));
            if (dash.size() == 2) {
                bool ok1 = false;
                bool ok2 = false;
                int start = dash[0].trimmed().toInt(&ok1);
                int end = dash[1].trimmed().toInt(&ok2);
                if (ok1 && ok2) {
                    start = qMax(1, start);
                    end = qMin(maxIndex, end);
                    for (int i = start; i <= end; ++i) {
                        result.insert(i);
                    }
                }
            }
        } else {
            bool ok = false;
            int val = p.toInt(&ok);
            if (ok && val >= 1 && val <= maxIndex) {
                result.insert(val);
            }
        }
    }
    return result;
}

QString PlaylistDialog::formatPlaylistFilename(int index, int totalCount, const QString& title)
{
    const int pad = totalCount >= 1000 ? 4 : 3;
    return QStringLiteral("%1 - %2").arg(index, pad, 10, QLatin1Char('0')).arg(title);
}

namespace {
// YouTube only: other sites' links are never routed to the playlist flow by their query string.
bool isYoutubeHost(const QString& host)
{
    return host == QLatin1String("youtube.com") || host.endsWith(QLatin1String(".youtube.com"))
        || host == QLatin1String("youtu.be");
}
}

bool PlaylistDialog::isPlaylistUrl(const QString& url)
{
    const QUrl u(url.trimmed());
    const QString host = u.host().toLower();
    if (!isYoutubeHost(host)) return false;
    if (!QUrlQuery(u).queryItemValue(QStringLiteral("list")).isEmpty()) return true;
    // A channel's tab (/@name/videos, /channel/ID/shorts, ...), not a single /shorts/ID.
    static const QRegularExpression channelTab(
        QStringLiteral("^/(@[^/]+|channel/[^/]+|c/[^/]+|user/[^/]+)/(videos|shorts|streams)/?$"),
        QRegularExpression::CaseInsensitiveOption);
    return channelTab.match(u.path()).hasMatch();
}

bool PlaylistDialog::isVideoInPlaylistUrl(const QString& url)
{
    const QUrl u(url.trimmed());
    const QString host = u.host().toLower();
    const QUrlQuery q(u);
    if (!isYoutubeHost(host) || q.queryItemValue(QStringLiteral("list")).isEmpty()) return false;
    if (host == QLatin1String("youtu.be")) return u.path().size() > 1;
    return !q.queryItemValue(QStringLiteral("v")).isEmpty();
}

QByteArray PlaylistDialog::browserHeadersJson(const QJsonObject& headers)
{
    return headers.isEmpty() ? QByteArray("{}") : QJsonDocument(headers).toJson(QJsonDocument::Compact);
}

void PlaylistDialog::setupUi()
{
    auto *mainLayout = new QVBoxLayout(this);

    // Header info
    m_lblTitle = new QLabel(m_playlistTitle, this);
    QFont titleFont = m_lblTitle->font();
    titleFont.setPointSize(titleFont.pointSize() + 2);
    titleFont.setBold(true);
    m_lblTitle->setFont(titleFont);
    mainLayout->addWidget(m_lblTitle);

    double totalDur = 0.0;
    int availableCount = 0;
    for (const auto& e : m_entries) {
        if (e.unavailableReason.isEmpty()) {
            totalDur += e.duration;
            availableCount++;
        }
    }

    m_lblInfo = new QLabel(tr("%1 videos (%2 available) • Total duration: %3")
                               .arg(m_entries.size())
                               .arg(availableCount)
                               .arg(formatSeconds(totalDur)), this);
    mainLayout->addWidget(m_lblInfo);

    // Entries Table
    m_tableEntries = new QTableWidget(this);
    m_tableEntries->setColumnCount(3);
    m_tableEntries->setHorizontalHeaderLabels({tr("#"), tr("Title"), tr("Duration")});
    m_tableEntries->horizontalHeader()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
    m_tableEntries->horizontalHeader()->setSectionResizeMode(1, QHeaderView::Stretch);
    m_tableEntries->horizontalHeader()->setSectionResizeMode(2, QHeaderView::ResizeToContents);
    m_tableEntries->setSelectionBehavior(QAbstractItemView::SelectRows);
    mainLayout->addWidget(m_tableEntries);

    // Selection Controls
    auto *selLayout = new QHBoxLayout();
    m_btnSelectAll = new QPushButton(tr("Select All"), this);
    m_btnSelectNone = new QPushButton(tr("Select None"), this);
    selLayout->addWidget(m_btnSelectAll);
    selLayout->addWidget(m_btnSelectNone);

    selLayout->addSpacing(15);
    selLayout->addWidget(new QLabel(tr("Range:"), this));
    m_editRange = new QLineEdit(this);
    m_editRange->setPlaceholderText(tr("e.g. 1-10, 15"));
    selLayout->addWidget(m_editRange);

    m_btnApplyRange = new QPushButton(tr("Apply Range"), this);
    selLayout->addWidget(m_btnApplyRange);
    mainLayout->addLayout(selLayout);

    // Options form
    auto *formLayout = new QFormLayout();

    // Destination Directory
    auto *dirLayout = new QHBoxLayout();
    m_editDestDir = new QLineEdit(this);
    // Video/<playlist> (Music/<playlist> for audio only), like IDM's category folders.
    m_autoDestDir = autoDestination(false);
    m_editDestDir->setText(m_autoDestDir);
    m_btnBrowse = new QPushButton(tr("Browse..."), this);
    dirLayout->addWidget(m_editDestDir);
    dirLayout->addWidget(m_btnBrowse);
    formLayout->addRow(tr("Save to folder:"), dirLayout);

    // Numbering
    m_chkNumberFiles = new QCheckBox(tr("Number the files (e.g. 001 - Title)"), this);
    m_chkNumberFiles->setChecked(true);
    formLayout->addRow(QString(), m_chkNumberFiles);

    // Quality Selection
    m_comboQuality = new QComboBox(this);
    m_comboQuality->addItem(tr("Choose a quality..."), QString());
    m_comboQuality->addItem(tr("Best up to 2160p (4K)"), QStringLiteral("2160p"));
    m_comboQuality->addItem(tr("Best up to 1440p (2K)"), QStringLiteral("1440p"));
    m_comboQuality->addItem(tr("Best up to 1080p (Full HD)"), QStringLiteral("1080p"));
    m_comboQuality->addItem(tr("Best up to 720p (HD)"), QStringLiteral("720p"));
    m_comboQuality->addItem(tr("Best up to 480p (SD)"), QStringLiteral("480p"));
    m_comboQuality->addItem(tr("Best up to 360p"), QStringLiteral("360p"));
    m_comboQuality->addItem(tr("Audio only (M4A)"), QStringLiteral("audio_m4a"));
    m_comboQuality->addItem(tr("Audio only (MP3)"), QStringLiteral("audio_mp3"));
    formLayout->addRow(tr("Quality:"), m_comboQuality);

    mainLayout->addLayout(formLayout);

    // Dialog buttons
    auto *btnLayout = new QHBoxLayout();
    btnLayout->addStretch();
    m_btnDownload = new QPushButton(tr("Download"), this);
    m_btnDownload->setProperty("accent", true); // the dialog's main action (P13-3)
    m_btnDownload->setDefault(true);
    m_btnDownload->setEnabled(false); // Only enabled when quality is selected and entries > 0
    m_btnCancel = new QPushButton(tr("Cancel"), this);
    btnLayout->addWidget(m_btnDownload);
    btnLayout->addWidget(m_btnCancel);
    mainLayout->addLayout(btnLayout);

    // Connections
    connect(m_btnSelectAll, &QPushButton::clicked, this, &PlaylistDialog::onSelectAll);
    connect(m_btnSelectNone, &QPushButton::clicked, this, &PlaylistDialog::onSelectNone);
    connect(m_btnApplyRange, &QPushButton::clicked, this, &PlaylistDialog::onApplyRange);
    connect(m_editRange, &QLineEdit::returnPressed, this, &PlaylistDialog::onApplyRange);
    // The range applies as it is typed: "1-3" then Download (no Enter) queued every video.
    connect(m_editRange, &QLineEdit::textChanged, this, [this](const QString& text) {
        if (!text.trimmed().isEmpty()) onApplyRange();
    });
    connect(m_btnBrowse, &QPushButton::clicked, this, &PlaylistDialog::onBrowseDirectory);
    connect(m_tableEntries, &QTableWidget::itemChanged, this, &PlaylistDialog::onTableItemChanged);
    connect(m_comboQuality, &QComboBox::currentIndexChanged, this, &PlaylistDialog::updateButtons);
    connect(m_comboQuality, &QComboBox::currentIndexChanged, this, [this]() {
        // Follow the quality while the folder is still the one we suggested.
        if (m_editDestDir->text() != m_autoDestDir) return;
        m_autoDestDir = autoDestination(qualityRule().startsWith(QLatin1String("audio")));
        m_editDestDir->setText(m_autoDestDir);
    });
    connect(m_btnDownload, &QPushButton::clicked, this, &QDialog::accept);
    connect(m_btnCancel, &QPushButton::clicked, this, &QDialog::reject);
}

void PlaylistDialog::populateTable()
{
    m_tableEntries->blockSignals(true);
    m_tableEntries->setRowCount(m_entries.size());

    for (int i = 0; i < m_entries.size(); ++i) {
        const auto& e = m_entries[i];

        auto *itemIndex = new QTableWidgetItem(QString::number(i + 1));
        itemIndex->setFlags(Qt::ItemIsUserCheckable | Qt::ItemIsEnabled | Qt::ItemIsSelectable);
        itemIndex->setCheckState(e.selected ? Qt::Checked : Qt::Unchecked);
        m_tableEntries->setItem(i, 0, itemIndex);

        QString titleDisplay = e.title;
        if (!e.unavailableReason.isEmpty()) {
            titleDisplay += QStringLiteral(" [%1]").arg(e.unavailableReason);
        }
        auto *itemTitle = new QTableWidgetItem(titleDisplay);
        itemTitle->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
        if (!e.unavailableReason.isEmpty()) {
            itemTitle->setForeground(QColor(currentThemeColours().muted));
        }
        m_tableEntries->setItem(i, 1, itemTitle);

        auto *itemDur = new QTableWidgetItem(formatSeconds(e.duration));
        itemDur->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
        itemDur->setTextAlignment(Qt::AlignRight | Qt::AlignVCenter);
        m_tableEntries->setItem(i, 2, itemDur);
    }
    m_tableEntries->blockSignals(false);
}

void PlaylistDialog::onSelectAll()
{
    m_tableEntries->blockSignals(true);
    for (int i = 0; i < m_entries.size(); ++i) {
        if (m_entries[i].unavailableReason.isEmpty()) {
            m_entries[i].selected = true;
            if (auto *item = m_tableEntries->item(i, 0)) {
                item->setCheckState(Qt::Checked);
            }
        }
    }
    m_tableEntries->blockSignals(false);
    updateButtons();
}

void PlaylistDialog::onSelectNone()
{
    m_tableEntries->blockSignals(true);
    for (int i = 0; i < m_entries.size(); ++i) {
        m_entries[i].selected = false;
        if (auto *item = m_tableEntries->item(i, 0)) {
            item->setCheckState(Qt::Unchecked);
        }
    }
    m_tableEntries->blockSignals(false);
    updateButtons();
}

void PlaylistDialog::onApplyRange()
{
    const QSet<int> indices = parseRangeString(m_editRange->text(), m_entries.size());
    m_tableEntries->blockSignals(true);
    for (int i = 0; i < m_entries.size(); ++i) {
        const int oneBased = i + 1;
        const bool shouldCheck = indices.contains(oneBased) && m_entries[i].unavailableReason.isEmpty();
        m_entries[i].selected = shouldCheck;
        if (auto *item = m_tableEntries->item(i, 0)) {
            item->setCheckState(shouldCheck ? Qt::Checked : Qt::Unchecked);
        }
    }
    m_tableEntries->blockSignals(false);
    updateButtons();
}

void PlaylistDialog::onBrowseDirectory()
{
    const QString dir = QFileDialog::getExistingDirectory(
        this,
        tr("Select Destination Directory"),
        m_editDestDir->text()
    );
    if (!dir.isEmpty()) {
        m_editDestDir->setText(dir);
    }
}

void PlaylistDialog::onTableItemChanged()
{
    for (int i = 0; i < m_entries.size(); ++i) {
        if (auto *item = m_tableEntries->item(i, 0)) {
            m_entries[i].selected = (item->checkState() == Qt::Checked);
        }
    }
    updateButtons();
}

void PlaylistDialog::updateButtons()
{
    const bool hasQuality = !qualityRule().isEmpty();
    const bool hasSelected = selectedCount() > 0;
    m_btnDownload->setEnabled(hasQuality && hasSelected);
}

QString PlaylistDialog::autoDestination(bool audioOnly) const
{
    const QString base = m_engineHandle
        ? EngineSettings::destinationFor(m_engineHandle, audioOnly ? QStringLiteral("Music") : QStringLiteral("Video"))
        : QDir(AppPaths::downloadsDir()).filePath(audioOnly ? QStringLiteral("Music") : QStringLiteral("Video"));
    return QDir(base).filePath(sanitizeFolderName(m_playlistTitle));
}

QString PlaylistDialog::destinationDirectory() const
{
    return m_editDestDir ? m_editDestDir->text().trimmed() : QString();
}

QString PlaylistDialog::qualityRule() const
{
    if (!m_comboQuality) return QString();
    return m_comboQuality->currentData().toString();
}

bool PlaylistDialog::numberFiles() const
{
    return m_chkNumberFiles && m_chkNumberFiles->isChecked();
}

int PlaylistDialog::selectedCount() const
{
    int count = 0;
    for (const auto& e : m_entries) {
        if (e.selected) count++;
    }
    return count;
}

QString PlaylistDialog::playlistTitle() const
{
    return m_playlistTitle;
}

QString PlaylistDialog::queueName() const
{
    return sanitizeFolderName(m_playlistTitle);
}

QByteArray PlaylistDialog::buildBatchJson() const
{
    QJsonObject root;
    root["playlist_title"] = m_playlistTitle;
    root["queue_name"] = queueName();
    root["destination_dir"] = destinationDirectory();
    root["quality_rule"] = qualityRule();
    root["number_files"] = numberFiles();

    QJsonArray entriesArr;
    const int total = m_entries.size();
    for (int i = 0; i < total; ++i) {
        const auto& e = m_entries[i];
        if (!e.selected) continue;

        QJsonObject obj;
        obj["id"] = e.id;
        obj["url"] = e.url;
        obj["title"] = e.title;
        obj["index"] = i + 1;
        if (numberFiles()) {
            obj["filename"] = formatPlaylistFilename(i + 1, total, e.title);
        } else {
            obj["filename"] = e.title;
        }
        entriesArr.append(obj);
    }
    root["entries"] = entriesArr;

    return QJsonDocument(root).toJson(QJsonDocument::Compact);
}

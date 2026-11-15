#ifndef PLAYLISTDIALOG_H
#define PLAYLISTDIALOG_H

#include <QDialog>
#include <QString>
#include <QStringList>
#include <QSet>
#include <QVector>
#include <downloadforge.h>

class QTableWidget;
class QLineEdit;
class QComboBox;
class QCheckBox;
class QLabel;
class QPushButton;

struct PlaylistDialogEntry {
    QString id;
    QString title;
    QString url;
    double duration{0.0};
    QString unavailableReason;
    bool selected{true};
};

class PlaylistDialog : public QDialog {
    Q_OBJECT

public:
    explicit PlaylistDialog(df_engine_handle_t engineHandle, const QString& playlistJson, QWidget *parent = nullptr);
    ~PlaylistDialog() override = default;

    static QSet<int> parseRangeString(const QString& rangeStr, int maxIndex);
    static QString formatPlaylistFilename(int index, int totalCount, const QString& title);
    static bool isPlaylistUrl(const QString& url);
    static bool isVideoInPlaylistUrl(const QString& url);
    // Headers for a playlist the browser sent: never NULL (NULL turns public_only off, A5.15).
    static QByteArray browserHeadersJson(const class QJsonObject& headers);

    QString destinationDirectory() const;
    QString qualityRule() const;
    bool numberFiles() const;
    int selectedCount() const;
    QString playlistTitle() const;
    QString queueName() const;

    QByteArray buildBatchJson() const;

private slots:
    void onSelectAll();
    void onSelectNone();
    void onApplyRange();
    void onBrowseDirectory();
    void onTableItemChanged();
    void updateButtons();

private:
    void setupUi();
    void populateTable();

    df_engine_handle_t m_engineHandle{nullptr};
    QString m_playlistId;
    QString m_playlistTitle;
    QString m_webpageUrl;
    QVector<PlaylistDialogEntry> m_entries;

    QLabel *m_lblTitle{nullptr};
    QLabel *m_lblInfo{nullptr};
    QTableWidget *m_tableEntries{nullptr};
    QPushButton *m_btnSelectAll{nullptr};
    QPushButton *m_btnSelectNone{nullptr};
    QLineEdit *m_editRange{nullptr};
    QPushButton *m_btnApplyRange{nullptr};
    QLineEdit *m_editDestDir{nullptr};
    QPushButton *m_btnBrowse{nullptr};
    QCheckBox *m_chkNumberFiles{nullptr};
    QComboBox *m_comboQuality{nullptr};
    QPushButton *m_btnDownload{nullptr};
    QPushButton *m_btnCancel{nullptr};
    QString autoDestination(bool audioOnly) const;
    QString m_autoDestDir;
};

#endif // PLAYLISTDIALOG_H

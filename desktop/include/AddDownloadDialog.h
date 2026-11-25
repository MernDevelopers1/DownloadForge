#ifndef ADDDOWNLOADDIALOG_H
#define ADDDOWNLOADDIALOG_H

#include <QDialog>
#include <QLineEdit>
#include <QComboBox>
#include <QPushButton>
#include <QLabel>
#include <QCheckBox>
#include <QTimer>
#include <atomic>
#include <functional>
#include <memory>
#include <downloadforge.h>

// "Download File Info" dialog (P4-2): address, name, folder, category, live probe results, and the
// duplicate-file question asked *before* the download starts when the policy is "ask".
class AddDownloadDialog : public QDialog {
    Q_OBJECT

public:
    enum class ExistsChoice { None, Overwrite, Rename, Cancel };
    // Asked when the destination already exists and downloads.duplicate_policy is "ask".
    using ExistsPrompt = std::function<ExistsChoice(const QString& name, const QString& dir)>;

    explicit AddDownloadDialog(df_engine_handle_t engineHandle = nullptr, QWidget *parent = nullptr);
    ~AddDownloadDialog() override;

    // Pre-fill from a browser click. A browser-supplied name is sent to the engine as given.
    void setInitialUrl(const QString& url);
    void setSuggestedFilename(const QString& name);
    void setInitialCategory(const QString& category);

    QString url() const;
    QString filename() const;
    // True when the user typed the name; false while it is the derived or suggested one.
    bool filenameEdited() const;
    // The name to hand to the engine: the typed one, else the browser's, else empty so the
    // engine resolves it (Content-Disposition, final URL, MIME type).
    QString requestedFilename() const;
    QString destinationDir() const;
    QString category() const;
    uint32_t connections() const;
    QString selectedQueue() const;
    bool startImmediately() const;
    // P7-6: resolve the page with yt-dlp ("extended site support").
    bool useExtendedSites() const;
    // True when the link's host is (a subdomain of) a site yt-dlp handles; ticks the box.
    static bool isExtendedSiteUrl(const QString& url);
    // yt-dlp's answer for an Instagram post without a video: "There is no video in this post"
    // (one photo) or "No video formats found!" (a photo carousel).
    static bool isInstagramPhotoPost(const QString& url, const QString& ytdlpError);
    // Arguments for the photo-post check; false (no check) for other links and when a manual
    // proxy is set (the check runs yt-dlp outside the engine, so it must not bypass the proxy).
    static bool photoProbeArgs(const QString& url, const QString& proxyMode, QStringList* args);
    // How long the photo-post check may run: yt-dlp needs ~25 s for a real Instagram carousel.
    static constexpr int kPhotoProbeTimeoutMs = 60000;
    // Format selector for yt-dlp of the row the user chose; empty when none is chosen.
    QString ytdlpFormat() const;
    // Output conversion of the chosen row ("mp3" for Audio only), else empty.
    QString ytdlpConversion() const;
    void setYtdlpError(const QString& error);
    void resetQualityCombo();
    // The user's answer to the duplicate question (None when it was not asked).
    ExistsChoice existsChoice() const { return m_existsChoice; }
    // "overwrite"/"rename" for df_download_set_file_exists_policy, or empty.
    QString fileExistsOverride() const;

    void setExistsPrompt(ExistsPrompt prompt) { m_existsPrompt = std::move(prompt); }
    // Validates, asks the duplicate question if needed, remembers the category folder and
    // accepts. Returns false (dialog stays open) on an empty URL or when the user cancels.
    bool confirm(bool startNow);

signals:
    void probeFinished(bool success, quint64 totalBytes, bool resumable, QString validator);

private slots:
    void onBrowseClicked();
    void onUrlChanged(const QString& text);
    void onCategoryChanged(const QString& category);
    void onStartNowClicked();
    void onDownloadLaterClicked();
    void handleProbeResult(bool success, quint64 totalBytes, bool resumable, QString validator);
    void updateConfirmButtons();

private:
    void setupUi();
    class QCheckBox* m_chkExtendedSites{nullptr};
    class QComboBox* m_comboQuality{nullptr};
    void triggerProbe();
    bool checkDuplicateAndAsk();
    ExistsChoice askExists(const QString& name, const QString& dir);

    df_engine_handle_t m_engineHandle{nullptr};

    QLineEdit *m_editUrl{nullptr};
    QLineEdit *m_editFilename{nullptr};
    QLineEdit *m_editSaveTo{nullptr};
    QComboBox *m_comboCategory{nullptr};
    QCheckBox *m_chkRememberCategory{nullptr};
    QComboBox *m_comboConnections{nullptr};
    QComboBox *m_comboQueue{nullptr};

    // Probe display
    QLabel *m_lblFileSize{nullptr};
    QLabel *m_lblResumable{nullptr};
    QLabel *m_lblProbeStatus{nullptr};
    // Board "AddUrl": the file card (type badge, name) and its status chip.
    QLabel *m_lblFileType{nullptr};
    QLabel *m_lblCardName{nullptr};
    QLabel *m_lblProbeChip{nullptr};
    void setProbeState(const char* role);
    void updateFileCard();

    QPushButton *m_btnBrowse{nullptr};
    QPushButton *m_btnDownloadNow{nullptr};
    QPushButton *m_btnDownloadLater{nullptr};
    QPushButton *m_btnCancel{nullptr};

    bool m_startNow{true};
    // Last filename derived from the URL (or suggested by the browser); the field keeps
    // following the URL until the user edits it.
    QString m_autoFilename;
    bool m_autoIsSuggested{false};
    ExistsChoice m_existsChoice{ExistsChoice::None};
    ExistsPrompt m_existsPrompt;

    // Probing runs on a worker thread. It is debounced (one probe per pause in typing) and its
    // result is delivered on the GUI thread only if this dialog still exists and the URL has not
    // changed since (the generation is shared, so the worker never touches `this`).
    QTimer m_probeDebounce;
    std::shared_ptr<std::atomic<int>> m_probeGen{std::make_shared<std::atomic<int>>(0)};
};

#endif // ADDDOWNLOADDIALOG_H

#ifndef ADDDOWNLOADDIALOG_H
#define ADDDOWNLOADDIALOG_H

#include <QDialog>
#include <QLineEdit>
#include <QComboBox>
#include <QPushButton>
#include <QLabel>
#include <QCheckBox>
#include <downloadforge.h>

class AddDownloadDialog : public QDialog {
    Q_OBJECT

public:
    explicit AddDownloadDialog(df_engine_handle_t engineHandle = nullptr, QWidget *parent = nullptr);
    ~AddDownloadDialog() override;

    QString url() const;
    QString filename() const;
    // True when the user typed the name; false while it is the one derived from the URL.
    bool filenameEdited() const;
    QString destinationDir() const;
    QString category() const;
    uint32_t connections() const;
    bool startImmediately() const;

signals:
    void probeFinished(bool success, quint64 totalBytes, bool resumable, QString validator);

private slots:
    void onBrowseClicked();
    void onUrlChanged(const QString& text);
    void onCategoryChanged(const QString& category);
    void onStartNowClicked();
    void onDownloadLaterClicked();
    void handleProbeResult(bool success, quint64 totalBytes, bool resumable, QString validator);

private:
    void setupUi();
    void triggerProbe(const QString& url);
    bool checkDuplicateAndAsk();
    QString readSetting(const char* key, const QString& defaultVal = QString());
    bool writeSetting(const char* key, const QString& val);

    df_engine_handle_t m_engineHandle{nullptr};

    QLineEdit *m_editUrl{nullptr};
    QLineEdit *m_editFilename{nullptr};
    QLineEdit *m_editSaveTo{nullptr};
    QComboBox *m_comboCategory{nullptr};
    QCheckBox *m_chkRememberCategory{nullptr};
    QComboBox *m_comboConnections{nullptr};

    // Probe display
    QLabel *m_lblFileSize{nullptr};
    QLabel *m_lblResumable{nullptr};
    QLabel *m_lblProbeStatus{nullptr};

    QPushButton *m_btnBrowse{nullptr};
    QPushButton *m_btnDownloadNow{nullptr};
    QPushButton *m_btnDownloadLater{nullptr};
    QPushButton *m_btnCancel{nullptr};

    bool m_startNow{true};
    // Last filename derived from the URL; the field keeps following the URL until the user edits it.
    QString m_autoFilename;
    int m_probeGen{0};
};

#endif // ADDDOWNLOADDIALOG_H

#pragma once

#include <QDialog>
#include <QLabel>
#include <QPushButton>
#include <QCheckBox>
#include <downloadforge.h>

class DownloadCompleteDialog : public QDialog {
    Q_OBJECT

public:
    explicit DownloadCompleteDialog(
        df_engine_handle_t engineHandle,
        const QString& filePath,
        const QString& filename,
        quint64 totalBytes,
        QWidget *parent = nullptr
    );
    ~DownloadCompleteDialog() override = default;

    // How long the transfer took; the summary then reads "412 MB in 33 s · avg 12.5 MB/s".
    void setTransferTime(qint64 msecs);

    bool dontShowAgain() const;

private slots:
    void onOpenClicked();
    void onOpenWithClicked();
    void onOpenFolderClicked();
    void onCloseClicked();

private:
    void setupUi();
    // Linux: the desktop portal's "Open with" chooser; false when there is no portal.
    static bool openWithPortal(const QString& path);
    QString formatBytes(quint64 bytes) const;

    df_engine_handle_t m_engineHandle{nullptr};
    QString m_filePath;
    QString m_filename;
    quint64 m_totalBytes{0};

    QLabel *m_lblFileName{nullptr};
    QLabel *m_lblFilePath{nullptr};
    QLabel *m_lblFileSize{nullptr};

    QPushButton *m_btnOpen{nullptr};
    QPushButton *m_btnOpenWith{nullptr};
    QPushButton *m_btnOpenFolder{nullptr};
    QPushButton *m_btnClose{nullptr};

    QCheckBox *m_chkDontShowAgain{nullptr};
};

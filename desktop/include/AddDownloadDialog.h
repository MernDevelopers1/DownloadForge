#ifndef ADDDOWNLOADDIALOG_H
#define ADDDOWNLOADDIALOG_H

#include <QDialog>
#include <QLineEdit>
#include <QComboBox>
#include <QPushButton>

class AddDownloadDialog : public QDialog {
    Q_OBJECT

public:
    explicit AddDownloadDialog(QWidget *parent = nullptr);
    ~AddDownloadDialog() override = default;

    QString url() const;
    QString filename() const;
    // True when the user typed the name; false while it is the one derived from the URL.
    bool filenameEdited() const;
    QString destinationDir() const;
    QString category() const;
    uint32_t connections() const;
    bool startImmediately() const;

private slots:
    void onBrowseClicked();
    void onUrlChanged(const QString& text);

private:
    void setupUi();

    QLineEdit *m_editUrl{nullptr};
    QLineEdit *m_editFilename{nullptr};
    QLineEdit *m_editSaveTo{nullptr};
    QComboBox *m_comboCategory{nullptr};
    QComboBox *m_comboConnections{nullptr};
    QPushButton *m_btnBrowse{nullptr};
    QPushButton *m_btnDownloadNow{nullptr};
    QPushButton *m_btnDownloadLater{nullptr};
    QPushButton *m_btnCancel{nullptr};

    bool m_startNow{true};
    // Last filename derived from the URL; the field keeps following the URL until the user edits it.
    QString m_autoFilename;
};

#endif // ADDDOWNLOADDIALOG_H

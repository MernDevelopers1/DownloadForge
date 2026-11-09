#pragma once

#include <QDialog>
#include <QLineEdit>
#include <QListWidget>
#include <QPushButton>
#include <QLabel>
#include <QComboBox>
#include <QStringList>

class BatchDownloadDialog : public QDialog {
    Q_OBJECT

public:
    explicit BatchDownloadDialog(QWidget* parent = nullptr);

    QLineEdit* patternEdit() const { return m_patternEdit; }
    QStringList expandedUrls() const;
    QString destinationDirectory() const;
    QString targetQueue() const;

private slots:
    void onPatternChanged();
    void onBrowseDirectory();
    void onAccept();

private:
    QLineEdit* m_patternEdit = nullptr;
    QLabel* m_countLabel = nullptr;
    QListWidget* m_previewList = nullptr;
    QLineEdit* m_dirEdit = nullptr;
    QPushButton* m_browseBtn = nullptr;
    QComboBox* m_queueCombo = nullptr;
    QPushButton* m_okBtn = nullptr;
    QPushButton* m_cancelBtn = nullptr;

    QStringList m_urls;
};

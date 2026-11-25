#pragma once

#include <QDialog>
#include <downloadforge.h>
#include <QLineEdit>
#include <QListWidget>
#include <QPushButton>
#include <QLabel>
#include <QComboBox>
#include <QStringList>

class BatchDownloadDialog : public QDialog {
    Q_OBJECT

public:
    // `engine` supplies the queue list (the real queue names, including the user's own).
    explicit BatchDownloadDialog(df_engine_handle_t engine = nullptr, QWidget* parent = nullptr);
    // df_engine_handle_t is a void*: without this, `BatchDownloadDialog(&window)` compiled and
    // passed the window as the engine handle.
    explicit BatchDownloadDialog(QWidget* parent) = delete;

    QLineEdit* patternEdit() const { return m_patternEdit; }
    QStringList expandedUrls() const;
    QString destinationDirectory() const;
    // Empty when the downloads should not join a queue (they start at once).
    QString targetQueue() const;

private slots:
    void onPatternChanged();
    // "Add N to queue" / "Download N files" (board "Batch"), disabled with nothing to add.
    void updateMainButton();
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

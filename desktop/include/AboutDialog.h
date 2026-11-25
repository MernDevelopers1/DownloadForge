#ifndef ABOUTDIALOG_H
#define ABOUTDIALOG_H

// Phase 13 (P13-3): the About and First run boards. Colours from the app style sheet.

#include <QDialog>
#include "downloadforge.h"

class QAbstractButton;
class QCheckBox;
class QLabel;
class QPushButton;
class UpdateChecker;

// Board "About": logo, name, the real build version and engine ABI, a one-line description, the
// result of an update check, Check for updates | Close.
class AboutDialog : public QDialog {
    Q_OBJECT

public:
    explicit AboutDialog(QWidget* parent = nullptr);
    UpdateChecker* updateChecker() const { return m_checker; }

private:
    void showUpdateState(const QString& text, const char* tone);

    UpdateChecker* m_checker{nullptr};
    QLabel* m_lblUpdate{nullptr};
    QPushButton* m_btnCheck{nullptr};
    QString m_releasePage;
};

// Board "FirstRun": shown once, on the first start. Three steps (download folder, browser,
// start at sign-in) and the theme; Get started saves, Skip keeps the defaults.
class FirstRunDialog : public QDialog {
    Q_OBJECT

public:
    explicit FirstRunDialog(df_engine_handle_t engine, QWidget* parent = nullptr);
    // True until a first-run dialog has been closed once (QSettings "ui/firstRunDone").
    static bool isPending();
    static void markDone();

signals:
    void settingsApplied();

public slots:
    void reject() override;

private:
    void chooseFolder();
    void pickTheme(const QString& value);
    void finish();

    df_engine_handle_t m_engine{nullptr};
    QString m_folder;
    QString m_theme;
    QString m_themeAtOpen;
    QLabel* m_lblFolder{nullptr};
    QLabel* m_lblFolderState{nullptr};
    QCheckBox* m_chkLogin{nullptr};
    QAbstractButton* m_themeButtons[3]{};
};

#endif // ABOUTDIALOG_H

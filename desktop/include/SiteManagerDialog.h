#ifndef SITEMANAGERDIALOG_H
#define SITEMANAGERDIALOG_H

// In MERN stack terms:
// This is like an `<AuthVaultModal />` or `<SiteManagerModal />` in React.
// It displays a list of websites/domains with custom credentials (username, password, cookies)
// and provides a form to Add, Edit, or Delete credentials stored in SQLite.

#include <QDialog>
#include <QListWidget>
#include <QLineEdit>
#include <QPushButton>
#include <QLabel>
#include <QTextEdit>
#include <QCheckBox>
#include "downloadforge.h"

class SiteManagerDialog : public QDialog {
    Q_OBJECT

public:
    explicit SiteManagerDialog(df_engine_handle_t engineHandle, QWidget *parent = nullptr);
    ~SiteManagerDialog() override = default;

private slots:
    // Event handlers (like React onClick handlers)
    void onNewClicked();
    void onSaveClicked();
    void onDeleteClicked();
    void onSiteSelected(int currentRow);

private:
    void setupUi();

    df_engine_handle_t m_engineHandle{nullptr};

    // UI form controls
    QListWidget *m_listSites{nullptr};
    QLineEdit *m_editPattern{nullptr};
    QLineEdit *m_editUsername{nullptr};
    QLineEdit *m_editPassword{nullptr};
    QTextEdit *m_editHeadersJson{nullptr};
    QCheckBox *m_chkAllowInsecureBasic{nullptr};

    QPushButton *m_btnNew{nullptr};
    QPushButton *m_btnSave{nullptr};
    QPushButton *m_btnDelete{nullptr};
    QPushButton *m_btnClose{nullptr};
};

#endif // SITEMANAGERDIALOG_H

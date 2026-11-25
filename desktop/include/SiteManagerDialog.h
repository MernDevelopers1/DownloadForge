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

    uint64_t currentSelectionId() const { return m_currentSelectionId; }
    QString patternText() const;
    QString usernameText() const;
    QListWidget *listWidget() const { return m_listSites; }

    void applyCredentialResult(uint64_t reqId, int32_t rc, const QString &pattern,
                               const QString &username, const QString &password,
                               const QString &headers, int allowInsecure);

private slots:
    // Event handlers (like React onClick handlers)
    void onNewClicked();
    void onSaveClicked();
    void onDeleteClicked();
    void onSiteSelected(int currentRow);

private:
    void setupUi();
    // The desktop index of saved sites (address -> user name; no password), QSettings.
    void rememberSite(const QString& pattern, const QString& username);
    void forgetSite(const QString& pattern);

    df_engine_handle_t m_engineHandle{nullptr};

    // UI form controls
    QListWidget *m_listSites{nullptr};
    QLineEdit *m_editPattern{nullptr};
    QLineEdit *m_editUsername{nullptr};
    QLineEdit *m_editPassword{nullptr};
    QTextEdit *m_editHeadersJson{nullptr};
    QCheckBox *m_chkAllowInsecureBasic{nullptr};
    QLabel *m_lblKeyringNote{nullptr};

    QPushButton *m_btnNew{nullptr};
    QPushButton *m_btnSave{nullptr};
    QPushButton *m_btnDelete{nullptr};
    QPushButton *m_btnClose{nullptr};

    uint64_t m_currentSelectionId{0};
};

#endif // SITEMANAGERDIALOG_H

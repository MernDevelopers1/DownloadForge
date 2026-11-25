#pragma once

#include <QDialog>
#include <QListWidget>
#include <QStackedWidget>
#include "AppTheme.h"
#include <QCheckBox>
#include <QSpinBox>
#include <QLineEdit>
#include <QComboBox>
#include <QPushButton>
#include <QLabel>
#include <downloadforge.h>

class OptionsDialog : public QDialog {
    Q_OBJECT

public:
    explicit OptionsDialog(df_engine_handle_t engineHandle, QWidget* parent = nullptr);
    ~OptionsDialog() override = default;

    bool saveSettings();
    // Closing without saving puts back the theme a card may have previewed.
    void reject() override;

signals:
    // Emitted after OK/Apply stored everything, so the main window can re-apply UI-side settings.
    void settingsApplied();

private slots:
    void onAccept();
    void onApply();
    void onOpenSiteManager();
    void onBrowseDefaultDir();
    void onBrowseTempDir();
    void onBrowseCategoryDir(QLineEdit* edit);
    void onBrowseAntivirusCommand();
    void onBrowseSound(QLineEdit* edit);

private:
    void setupUi();
    void createGeneralTab();
    void createFileTypesTab();
    void createSaveToTab();
    void createDownloadsTab();
    void createConnectionTab();
    void createProxyTab();
    void createSiteLoginsTab();
    void createSoundsTab();
    void createAppearanceTab();
    // A sidebar entry and its page (board "Options": no tabs, a title on each page).
    void addPage(QWidget* content, const QString& title);
    void onThemeCard(const QString& value);

    void loadSettings();
    QString readSetting(const char* key, const QString& defaultVal = QString());
    bool writeSetting(const char* key, const QString& val);

    df_engine_handle_t m_engineHandle{nullptr};
    QListWidget* m_nav{nullptr};
    QStackedWidget* m_pages{nullptr};
    Appearance m_appearanceAtOpen{Appearance::Dark};
    QPushButton* m_themeCards[3]{nullptr, nullptr, nullptr}; // system, dark, light

    // General
    QCheckBox* m_chkBrowserIntegration{nullptr};
    QPushButton* m_btnRepairIntegration{nullptr};
    QCheckBox* m_chkStartOnLogin{nullptr};
    QCheckBox* m_chkShowFileInfoDialog{nullptr};
    QCheckBox* m_chkMonitorClipboard{nullptr};

    // File Types
    QLineEdit* m_editMonitoredExtensions{nullptr};
    QSpinBox* m_spinMinFileSize{nullptr};
    QLineEdit* m_editExcludedSites{nullptr};

    // Save To
    QLineEdit* m_editDefaultDir{nullptr};
    QLineEdit* m_editTempDir{nullptr};
    QLineEdit* m_editCatCompressed{nullptr};
    QLineEdit* m_editCatDocuments{nullptr};
    QLineEdit* m_editCatMusic{nullptr};
    QLineEdit* m_editCatPrograms{nullptr};
    QLineEdit* m_editCatVideo{nullptr};
    QCheckBox* m_chkRememberCatFolder{nullptr};

    // Downloads
    QCheckBox* m_chkStartImmediately{nullptr};
    QCheckBox* m_chkShowCompleteDialog{nullptr};
    QCheckBox* m_chkOpenFileOnComplete{nullptr};
    QCheckBox* m_chkOpenFolderOnComplete{nullptr};
    QComboBox* m_comboDuplicatePolicy{nullptr};
    QCheckBox* m_chkAntivirusEnabled{nullptr};
    QLineEdit* m_editAntivirusCommand{nullptr};
    QLineEdit* m_editAntivirusArgs{nullptr};

    // Connection
    QSpinBox* m_spinMaxConnPerDownload{nullptr};
    QSpinBox* m_spinMaxConnPerServer{nullptr};
    QSpinBox* m_spinGlobalSpeedLimit{nullptr};
    QSpinBox* m_spinTimeoutSeconds{nullptr};
    QSpinBox* m_spinMaxRetries{nullptr};
    QLineEdit* m_editYtdlpPath{nullptr}; // P7-6

    // Proxy (P7-4): engine settings proxy.*; the password goes to the keyring (P7-5).
    QComboBox* m_comboProxyMode{nullptr};
    QComboBox* m_comboProxyType{nullptr};
    QLineEdit* m_editProxyHost{nullptr};
    QSpinBox* m_spinProxyPort{nullptr};
    QLineEdit* m_editProxyUser{nullptr};
    QLineEdit* m_editProxyBypass{nullptr};
    QLineEdit* m_editProxyPassword{nullptr};
    QPushButton* m_btnForgetProxyPassword{nullptr};
    bool m_forgetProxyPassword{false};
    QWidget* m_proxyManualBox{nullptr};
    void updateProxyFields();

    // Site Logins
    QPushButton* m_btnSiteManager{nullptr};

    // Sounds
    QCheckBox* m_chkSoundsEnabled{nullptr};
    QLineEdit* m_editSoundComplete{nullptr};
    QLineEdit* m_editSoundError{nullptr};
    QLineEdit* m_editSoundQueueFinished{nullptr};

    // Appearance
    QComboBox* m_comboTheme{nullptr};
    QComboBox* m_comboLanguage{nullptr};
};


#pragma once

#include <QDialog>
#include <QLineEdit>
#include <QSpinBox>
#include <QCheckBox>
#include <QPushButton>
#include <QLabel>
#include <QString>
#include "downloadforge.h"

class SiteGrabberWizard : public QDialog {
    Q_OBJECT

public:
    explicit SiteGrabberWizard(df_engine_handle_t engineHandle = nullptr, QWidget* parent = nullptr);
    ~SiteGrabberWizard() override = default;

    QString startUrl() const;
    int maxDepth() const;
    bool sameDomainOnly() const;
    QString fileTypes() const;
    bool respectRobotsTxt() const;

signals:
    void crawlFinished(const QString& resultsJson);

private slots:
    void onStartCrawl();

private:
    df_engine_handle_t m_engineHandle = nullptr;
    QLineEdit* m_urlEdit = nullptr;
    QSpinBox* m_depthSpin = nullptr;
    QCheckBox* m_sameDomainCheck = nullptr;
    QLineEdit* m_fileTypesEdit = nullptr;
    QCheckBox* m_robotsCheck = nullptr;
    QPushButton* m_startBtn = nullptr;
    QPushButton* m_cancelBtn = nullptr;
    QLabel* m_statusLabel = nullptr;
};


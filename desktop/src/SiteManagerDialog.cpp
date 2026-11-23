#include "SiteManagerDialog.h"
#include "DialogStyle.h"
#include <QHBoxLayout>
#include <QVBoxLayout>
#include <QFormLayout>
#include <QGroupBox>
#include <QMessageBox>
#include <QThread>
#include <QPointer>
#include <QCoreApplication>

// MERN Stack Explanation:
// In React, you'd manage state with `const [sites, setSites] = useState([])` and render:
// `<div className="site-manager-modal"><Sidebar list={sites} /><Form details={selected} /></div>`
// In Qt, we use `QDialog` with layouts (`QHBoxLayout`, `QFormLayout`) and connect buttons directly
// to our C-ABI backend (`df_site_credential_save` / `df_site_credential_delete`).

SiteManagerDialog::SiteManagerDialog(df_engine_handle_t engineHandle, QWidget *parent)
    : QDialog(parent), m_engineHandle(engineHandle) {
    setupUi();
}

void SiteManagerDialog::setupUi() {
    setWindowTitle("Site Logins / Site Manager - DownloadForge");
    resize(640, 420);

    // Cyber-Industrial styling matching DownloadForge Design System
    setStyleSheet(
        "QDialog { background-color: #0D1117; color: #E6EDF3; }"
        "QGroupBox { color: #00E5FF; font-weight: bold; border: 1px solid #30363D; border-radius: 6px; margin-top: 10px; padding-top: 10px; }"
        "QListWidget { background-color: #161B22; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; }"
        "QLineEdit, QTextEdit { background-color: #161B22; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 4px; }"
        "QLineEdit:focus, QTextEdit:focus { border: 1px solid #00E5FF; }"
        "QPushButton { background-color: #21262D; color: #E6EDF3; border: 1px solid #30363D; border-radius: 4px; padding: 6px 14px; font-weight: bold; }"
        "QPushButton:hover { background-color: #30363D; border-color: #00E5FF; }"
        "QPushButton:pressed { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnSave { background-color: #00E5FF; color: #0D1117; }"
        "QPushButton#btnSave:hover { background-color: #33EBFF; }"
        + DialogStyle::disabledButtons({"btnSave"})
    );

    auto *mainLayout = new QVBoxLayout(this);
    auto *contentLayout = new QHBoxLayout();

    // Left column: Site list
    auto *leftGroup = new QGroupBox("Saved Sites & Servers", this);
    auto *leftLayout = new QVBoxLayout(leftGroup);
    m_listSites = new QListWidget(this);
    leftLayout->addWidget(m_listSites);

    auto *leftBtnLayout = new QHBoxLayout();
    m_btnNew = new QPushButton("New Site", this);
    m_btnDelete = new QPushButton("Delete", this);
    leftBtnLayout->addWidget(m_btnNew);
    leftBtnLayout->addWidget(m_btnDelete);
    leftLayout->addLayout(leftBtnLayout);

    contentLayout->addWidget(leftGroup, 1);

    // Right column: Credential details form
    auto *rightGroup = new QGroupBox("Authentication & Headers", this);
    auto *formLayout = new QFormLayout(rightGroup);

    m_editPattern = new QLineEdit(this);
    m_editPattern->setPlaceholderText("e.g. rapidgator.net or *.corp.internal");
    formLayout->addRow("Server / Pattern:", m_editPattern);

    m_editUsername = new QLineEdit(this);
    m_editUsername->setPlaceholderText("Login / Username");
    formLayout->addRow("Username:", m_editUsername);

    m_editPassword = new QLineEdit(this);
    m_editPassword->setEchoMode(QLineEdit::Password);
    m_editPassword->setPlaceholderText("Password / Token");
    formLayout->addRow("Password:", m_editPassword);

    m_editHeadersJson = new QTextEdit(this);
    m_editHeadersJson->setPlaceholderText("{\"Cookie\": \"session=...\", \"User-Agent\": \"...\"}");
    m_editHeadersJson->setMaximumHeight(100);
    formLayout->addRow("Custom Headers (JSON):", m_editHeadersJson);

    m_chkAllowInsecureBasic = new QCheckBox("Allow Basic authentication over unencrypted HTTP", this);
    formLayout->addRow("", m_chkAllowInsecureBasic);

    contentLayout->addWidget(rightGroup, 2);
    mainLayout->addLayout(contentLayout);

    // Bottom action row
    auto *bottomLayout = new QHBoxLayout();
    bottomLayout->addStretch();
    m_btnSave = new QPushButton("Save / Update", this);
    m_btnSave->setObjectName("btnSave");
    m_btnClose = new QPushButton("Close", this);

    bottomLayout->addWidget(m_btnSave);
    bottomLayout->addWidget(m_btnClose);
    mainLayout->addLayout(bottomLayout);

    // Connect event handlers (signals & slots)
    connect(m_btnNew, &QPushButton::clicked, this, &SiteManagerDialog::onNewClicked);
    connect(m_btnSave, &QPushButton::clicked, this, &SiteManagerDialog::onSaveClicked);
    connect(m_btnDelete, &QPushButton::clicked, this, &SiteManagerDialog::onDeleteClicked);
    connect(m_btnClose, &QPushButton::clicked, this, &QDialog::accept);
    connect(m_listSites, &QListWidget::currentRowChanged, this, &SiteManagerDialog::onSiteSelected);

    // Populate initial site entries (like fetching from db in useEffect)
    onNewClicked();
}

void SiteManagerDialog::onNewClicked() {
    m_editPattern->clear();
    m_editUsername->clear();
    m_editPassword->clear();
    m_editHeadersJson->clear();
    if (m_chkAllowInsecureBasic) {
        m_chkAllowInsecureBasic->setChecked(false);
    }
    m_editPattern->setFocus();
}

void SiteManagerDialog::onSaveClicked() {
    QString pattern = m_editPattern->text().trimmed();
    QString user = m_editUsername->text().trimmed();
    QString pass = m_editPassword->text();
    QString headers = m_editHeadersJson->toPlainText().trimmed();

    if (pattern.isEmpty() || user.isEmpty()) {
        QMessageBox::warning(this, "Validation Error", "Please provide both Server Pattern and Username.");
        return;
    }

    if (m_engineHandle) {
        m_btnSave->setEnabled(false);
        int allowInsecure = (m_chkAllowInsecureBasic && m_chkAllowInsecureBasic->isChecked()) ? 1 : 0;
        const QByteArray patBytes = pattern.toUtf8();
        const QByteArray userBytes = user.toUtf8();
        const QByteArray passBytes = pass.toUtf8();
        const QByteArray hdrBytes = headers.toUtf8();
        const char *hdr = headers.isEmpty() ? nullptr : hdrBytes.constData();

        struct SaveContext {
            QPointer<SiteManagerDialog> guard;
            QString pattern;
        };
        auto *ctx = new SaveContext{QPointer<SiteManagerDialog>(this), pattern};

        int rc = df_site_credential_save_async(
            m_engineHandle,
            patBytes.constData(),
            userBytes.constData(),
            passBytes.constData(),
            hdr,
            allowInsecure,
            [](void *userData, int32_t rc) {
                auto *ctx = static_cast<SaveContext*>(userData);
                QMetaObject::invokeMethod(qApp, [ctx, rc]() {
                    if (ctx->guard) {
                        ctx->guard->m_btnSave->setEnabled(true);
                        if (rc == DF_OK) {
                            bool exists = false;
                            for (int i = 0; i < ctx->guard->m_listSites->count(); ++i) {
                                if (ctx->guard->m_listSites->item(i)->text() == ctx->pattern) {
                                    exists = true;
                                    break;
                                }
                            }
                            if (!exists) {
                                ctx->guard->m_listSites->addItem(ctx->pattern);
                            }
                            QMessageBox::information(ctx->guard, tr("Saved"),
                                tr("The login is saved. The password is kept in the system keyring, not in DownloadForge's files."));
                        } else {
                            QMessageBox::critical(ctx->guard, tr("Not saved"),
                                tr("The login could not be saved. Passwords are stored only in the system keyring "
                                   "(GNOME Keyring / KWallet); check that it is running and unlocked."));
                        }
                    }
                    delete ctx;
                }, Qt::QueuedConnection);
            },
            ctx
        );
        if (rc != DF_OK) {
            m_btnSave->setEnabled(true);
            delete ctx;
        }
    }
}

void SiteManagerDialog::onDeleteClicked() {
    auto *item = m_listSites->currentItem();
    if (!item) return;

    QString pattern = item->text();
    if (m_engineHandle) {
        m_btnDelete->setEnabled(false);
        const QByteArray patBytes = pattern.toUtf8();

        struct DeleteContext {
            QPointer<SiteManagerDialog> guard;
            QString pattern;
        };
        auto *ctx = new DeleteContext{QPointer<SiteManagerDialog>(this), pattern};

        int rc = df_site_credential_delete_async(
            m_engineHandle,
            patBytes.constData(),
            [](void *userData, int32_t rc) {
                auto *ctx = static_cast<DeleteContext*>(userData);
                QMetaObject::invokeMethod(qApp, [ctx, rc]() {
                    if (ctx->guard) {
                        ctx->guard->m_btnDelete->setEnabled(true);
                        if (rc == DF_OK) {
                            for (int i = 0; i < ctx->guard->m_listSites->count(); ++i) {
                                if (ctx->guard->m_listSites->item(i)->text() == ctx->pattern) {
                                    delete ctx->guard->m_listSites->takeItem(i);
                                    break;
                                }
                            }
                            ctx->guard->onNewClicked();
                        }
                    }
                    delete ctx;
                }, Qt::QueuedConnection);
            },
            ctx
        );
        if (rc != DF_OK) {
            m_btnDelete->setEnabled(true);
            delete ctx;
        }
    }
}

QString SiteManagerDialog::patternText() const {
    return m_editPattern ? m_editPattern->text() : QString();
}

QString SiteManagerDialog::usernameText() const {
    return m_editUsername ? m_editUsername->text() : QString();
}

void SiteManagerDialog::applyCredentialResult(uint64_t reqId, int32_t rc, const QString &pattern,
                                             const QString &username, const QString &password,
                                             const QString &headers, int allowInsecure) {
    if (m_currentSelectionId != reqId) {
        return; // Out-of-order response from an earlier selection: drop it
    }
    if (rc == DF_OK) {
        if (m_editPattern) m_editPattern->setText(pattern);
        if (m_editUsername) m_editUsername->setText(username);
        if (m_editPassword) m_editPassword->setText(password);
        if (m_editHeadersJson) m_editHeadersJson->setText(headers);
        if (m_chkAllowInsecureBasic) {
            m_chkAllowInsecureBasic->setChecked(allowInsecure != 0);
        }
    }
}

void SiteManagerDialog::onSiteSelected(int currentRow) {
    if (currentRow < 0) return;
    auto *item = m_listSites->item(currentRow);
    if (!item || !m_engineHandle) return;

    QString host = item->text();
    const QByteArray hostBytes = host.toUtf8();
    const uint64_t reqId = ++m_currentSelectionId;

    struct GetContext {
        QPointer<SiteManagerDialog> guard;
        uint64_t reqId{0};
    };
    auto *ctx = new GetContext{QPointer<SiteManagerDialog>(this), reqId};

    int rc = df_site_credential_get_async(
        m_engineHandle,
        hostBytes.constData(),
        [](void *userData, int32_t rc, const df_site_credential_t *cred) {
            auto *ctx = static_cast<GetContext*>(userData);
            QString pattern = (cred && cred->pattern) ? QString::fromUtf8(cred->pattern) : QString();
            QString username = (cred && cred->username) ? QString::fromUtf8(cred->username) : QString();
            QString password = (cred && cred->password) ? QString::fromUtf8(cred->password) : QString();
            QString headers = (cred && cred->custom_headers_json) ? QString::fromUtf8(cred->custom_headers_json) : QString();
            int allowInsecure = cred ? cred->allow_unencrypted_http : 0;
            const uint64_t reqId = ctx->reqId;

            QMetaObject::invokeMethod(qApp, [ctx, rc, pattern, username, password, headers, allowInsecure, reqId]() {
                if (ctx->guard) {
                    ctx->guard->applyCredentialResult(reqId, rc, pattern, username, password, headers, allowInsecure);
                }
                delete ctx;
            }, Qt::QueuedConnection);
        },
        ctx
    );
    if (rc != DF_OK) {
        delete ctx;
    }
}

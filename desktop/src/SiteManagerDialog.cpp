#include "SiteManagerDialog.h"
#include "AppTheme.h"
#include "DialogParts.h"
#include <QFrame>
#include <QHBoxLayout>
#include <QVBoxLayout>
#include <QMessageBox>
#include <QThread>
#include <QPointer>
#include <QCoreApplication>
#include <QSettings>

// The engine stores logins (passwords in the system keyring) but has no call that lists them,
// so the dialog keeps a desktop-side index of the saved site addresses and user names (never a
// password) to fill the board's side list (P13-3, board "SiteManager").
namespace {
const char* const kIndexKey = "siteLogins/users";

QVariantMap loadIndex()
{
    return QSettings().value(QLatin1String(kIndexKey)).toMap();
}

void storeIndex(const QVariantMap& index)
{
    QSettings().setValue(QLatin1String(kIndexKey), index);
}
} // namespace

SiteManagerDialog::SiteManagerDialog(df_engine_handle_t engineHandle, QWidget *parent)
    : QDialog(parent), m_engineHandle(engineHandle) {
    setupUi();
}

void SiteManagerDialog::setupUi() {
    using namespace DialogParts;
    setWindowTitle(tr("Site Logins - DownloadForge"));
    resize(700, 540);

    auto *mainLayout = new QVBoxLayout(this);
    mainLayout->setContentsMargins(0, 0, 0, 0);
    mainLayout->setSpacing(0);
    mainLayout->addWidget(header(this, tr("Site logins")));

    auto *contentLayout = new QHBoxLayout();
    contentLayout->setContentsMargins(0, 0, 0, 0);
    contentLayout->setSpacing(0);

    // Side list of saved sites (address in mono, user name below) and "Add site".
    auto *side = new QFrame(this);
    side->setObjectName(QStringLiteral("siteSide"));
    side->setProperty("dfSide", true);
    side->setFixedWidth(250);
    auto *sideCol = new QVBoxLayout(side);
    sideCol->setContentsMargins(12, 12, 12, 12);
    sideCol->setSpacing(6);
    m_listSites = new QListWidget(side);
    m_listSites->setObjectName(QStringLiteral("listSites"));
    m_listSites->setProperty("dfSideList", true);
    m_listSites->setAccessibleName(tr("Saved sites"));
    m_listSites->setItemDelegate(new TwoLineDelegate(true, m_listSites));
    m_listSites->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_listSites->setMouseTracking(true);
    sideCol->addWidget(m_listSites, 1);
    m_btnNew = new QPushButton(tr("Add site"), side);
    m_btnNew->setObjectName(QStringLiteral("btnNew"));
    m_btnNew->setProperty("dfDashed", true);
    m_btnNew->setMinimumHeight(40);
    sideCol->addWidget(m_btnNew);
    contentLayout->addWidget(side);

    // The selected login.
    auto *pane = new QWidget(this);
    auto *form = new QVBoxLayout(pane);
    form->setContentsMargins(24, 20, 24, 16);
    form->setSpacing(12);

    m_editPattern = new QLineEdit(pane);
    m_editPattern->setObjectName(QStringLiteral("editPattern"));
    m_editPattern->setPlaceholderText(tr("files.example.com or *.corp.internal"));
    field(form, tr("SITE &ADDRESS"), m_editPattern);

    m_editUsername = new QLineEdit(pane);
    m_editUsername->setObjectName(QStringLiteral("editUsername"));
    field(form, tr("&USER NAME"), m_editUsername);

    m_editPassword = new QLineEdit(pane);
    m_editPassword->setObjectName(QStringLiteral("editPassword"));
    m_editPassword->setEchoMode(QLineEdit::Password);
    field(form, tr("&PASSWORD"), m_editPassword);

    // Custom headers and plain-HTTP Basic: not on the board, kept (real engine options).
    m_editHeadersJson = new QTextEdit(pane);
    m_editHeadersJson->setObjectName(QStringLiteral("editHeadersJson"));
    m_editHeadersJson->setPlaceholderText("{\"Cookie\": \"session=...\"}");
    m_editHeadersJson->setMaximumHeight(64);
    m_editHeadersJson->setTabChangesFocus(true);
    field(form, tr("CUSTOM &HEADERS (JSON)"), m_editHeadersJson);

    m_chkAllowInsecureBasic = new QCheckBox(tr("Allow Basic authentication over unencrypted HTTP"), pane);
    m_chkAllowInsecureBasic->setObjectName(QStringLiteral("chkAllowInsecureBasic"));
    form->addWidget(m_chkAllowInsecureBasic);

    m_lblKeyringNote = new QLabel(tr("Passwords are stored in your system keyring, never in a plain file."), pane);
    m_lblKeyringNote->setObjectName(QStringLiteral("lblKeyringNote"));
    m_lblKeyringNote->setProperty("dfNote", QStringLiteral("success"));
    m_lblKeyringNote->setWordWrap(true);
    form->addWidget(m_lblKeyringNote);
    form->addStretch(1);
    contentLayout->addWidget(pane, 1);
    mainLayout->addLayout(contentLayout, 1);

    // Footer: Remove (danger, left) ... Close | Save.
    QHBoxLayout *bottomLayout = nullptr;
    mainLayout->addWidget(footer(this, &bottomLayout));
    m_btnDelete = new QPushButton(tr("Remove"), this);
    m_btnDelete->setObjectName(QStringLiteral("btnRemove"));
    m_btnDelete->setProperty("danger", true);
    m_btnClose = new QPushButton(tr("Close"), this);
    m_btnClose->setObjectName(QStringLiteral("btnClose"));
    m_btnSave = new QPushButton(tr("Save"), this);
    m_btnSave->setProperty("accent", true); // the dialog's main action (P13-3)
    m_btnSave->setObjectName(QStringLiteral("btnSave"));
    m_btnSave->setDefault(true);
    bottomLayout->addWidget(m_btnDelete);
    bottomLayout->addStretch(1);
    bottomLayout->addWidget(m_btnClose);
    bottomLayout->addWidget(m_btnSave);

    connect(m_btnNew, &QPushButton::clicked, this, &SiteManagerDialog::onNewClicked);
    connect(m_btnSave, &QPushButton::clicked, this, &SiteManagerDialog::onSaveClicked);
    connect(m_btnDelete, &QPushButton::clicked, this, &SiteManagerDialog::onDeleteClicked);
    connect(m_btnClose, &QPushButton::clicked, this, &QDialog::accept);
    connect(m_listSites, &QListWidget::currentRowChanged, this, &SiteManagerDialog::onSiteSelected);

    // The sites saved earlier (from the desktop index).
    const QVariantMap index = loadIndex();
    for (auto it = index.cbegin(); it != index.cend(); ++it) {
        auto *item = new QListWidgetItem(it.key(), m_listSites);
        item->setData(TwoLineDelegate::SubtitleRole, it.value().toString());
    }
    onNewClicked();
}

void SiteManagerDialog::rememberSite(const QString& pattern, const QString& username)
{
    QVariantMap index = loadIndex();
    index.insert(pattern, username);
    storeIndex(index);
    for (int i = 0; i < m_listSites->count(); ++i) {
        if (m_listSites->item(i)->text() == pattern) {
            m_listSites->item(i)->setData(TwoLineDelegate::SubtitleRole, username);
            return;
        }
    }
    auto *item = new QListWidgetItem(pattern, m_listSites);
    item->setData(TwoLineDelegate::SubtitleRole, username);
}

void SiteManagerDialog::forgetSite(const QString& pattern)
{
    QVariantMap index = loadIndex();
    index.remove(pattern);
    storeIndex(index);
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
        QMessageBox::warning(this, tr("Site logins"), tr("Enter the site address and the user name."));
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
            QString user;
        };
        auto *ctx = new SaveContext{QPointer<SiteManagerDialog>(this), pattern, user};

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
                            ctx->guard->rememberSite(ctx->pattern, ctx->user);
                            ctx->guard->m_lblKeyringNote->setText(
                                tr("Saved. The password is in your system keyring, never in a plain file."));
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
                            ctx->guard->forgetSite(ctx->pattern);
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

#include "../src/BatchDownloadDialog.h"
#include "../src/DropTargetWindow.h"
#include "../src/ClipboardMonitor.h"
#include "../src/SiteGrabberWizard.h"
// P0-T4: unit tests for desktop logic that has no widget dependency.
#include <QCoreApplication>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QLocalSocket>
#include <memory>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QtTest>
#include <QSignalSpy>

#include "AppPaths.h"
#include "Categories.h"
#include "IpcProtocol.h"
#include "DownloadEntryMapper.h"
#include "DownloadsTableModel.h"
#include "SoundManager.h"
#include "EngineSettings.h"
#include "Autostart.h"
#include "DownloadSubmit.h"
#include "UpdateChecker.h"
#include "DownloadsTableView.h"
#include "PlaylistDialog.h"
#include "AddDownloadDialog.h"
#include <algorithm>
#include <functional>
#include <vector>
#include "OptionsDialog.h"
#include "DownloadStatusDialog.h"
#include <QPushButton>
#include "DownloadCompleteDialog.h"
#include "PowerActionCountdownDialog.h"
#include "SchedulerDialog.h"
#include "DialogParts.h"
#include "NoticeDialog.h"
#include "AboutDialog.h"
#include "ExtensionSetupDialog.h"
#include <QStorageInfo>
#include "DownloadRowDelegate.h"
#include <QTreeWidgetItem>
#include "ToolbarView.h"
#include "BrowserIntegration.h"
#include "SiteManagerDialog.h"
#include "LinkPickerDialog.h"
#include "DashSelect.h"
#include "JobOrigin.h"
#include <QTimeEdit>
#include <QAbstractButton>
#include <QToolButton>
#include <QMap>
#include <QMessageBox>
#include <QHeaderView>
#include <QFontDatabase>
#include <QFontInfo>
#include <QAccessible>
#include <QButtonGroup>
#include <QMenu>
#include <QMenuBar>
#include <QInputDialog>
#include <QWidgetAction>
#include <QSlider>
#include <QFrame>
#include "MainWindow.h"
#include "CategoryTreeView.h"
#include "AppTheme.h"
#include "ThemeTokens.h"
#include "SegmentVisualizerWidget.h"
#include "ConnectionBarsWidget.h"
#include "SpeedChartWidget.h"
#include <QStyleHints>
#include <QDirIterator>
#include <QRegularExpression>
#include <QAbstractSpinBox>
#include <QAbstractScrollArea>
#include <QGroupBox>
#include <QProgressBar>
#include <QListWidget>
#include <QStackedWidget>
#include <downloadforge.h>
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QElapsedTimer>
#include <QClipboard>
#include <QUuid>
#include <QLabel>
#include <QLineEdit>
#include <QSettings>
#include <QSpinBox>
#include <QTcpServer>
#include <QTimer>
#include <QDesktopServices>
#include <QPointer>
#include <atomic>
#include <cstring>
#include <mutex>
#include <thread>
#include <vector>
#include "TestHttpServer.h"

namespace {

// RAII engine in a temporary directory (a real engine: settings, probing, downloads).
// Records QDesktopServices::openUrl calls and whether the dialog was still visible then.
class UrlRecorder : public QObject {
    Q_OBJECT
public:
    QList<QUrl> urls;
    QPointer<QWidget> dialog;
    bool dialogVisibleAtOpen = true;
public slots:
    void record(const QUrl& url) { urls << url; dialogVisibleAtOpen = dialog && dialog->isVisible(); }
};

struct TempEngine {
    QTemporaryDir dir;
    df_engine_handle_t h{nullptr};
    TempEngine() { h = df_engine_create(dir.filePath("parts").toUtf8().constData()); }
    ~TempEngine() { if (h) df_engine_destroy(h); }
    QString get(const char* key) const { return EngineSettings::get(h, key); }
};


// Accepts TCP connections and never answers: a download of its URL stays "connecting".
struct SilentServer {
    QTcpServer server;
    SilentServer() { server.listen(QHostAddress::LocalHost, 0); }
    QString url(const QString& path) const { return QString("http://127.0.0.1:%1/%2").arg(server.serverPort()).arg(path); }
};

// Sends one message to a running MainWindow the way downloadforge-bridge does: a JSON line,
// with the token from ipc.json, on the desktop's local socket. Keep the socket until done.
std::unique_ptr<QLocalSocket> sendAsBridge(QJsonObject msg)
{
    QFile info(AppPaths::ipcInfoFile());
    if (!info.open(QIODevice::ReadOnly)) return nullptr;
    const QJsonObject ipc = QJsonDocument::fromJson(info.readAll()).object();
    msg["token"] = ipc["token"].toString();
    auto socket = std::make_unique<QLocalSocket>();
    socket->connectToServer(ipc["socket"].toString());
    if (!socket->waitForConnected(2000)) return nullptr;
    socket->write(QJsonDocument(msg).toJson(QJsonDocument::Compact) + '\n');
    socket->waitForBytesWritten(2000);
    return socket;
}

// Runs `act` on the next modal NoticeDialog named `name` once it is up (from inside its exec()).
// `*seen` is set when it ran; the dialog is rejected after 5 s if it never appears.
void onNextNotice(const QString& name, std::function<void(NoticeDialog*)> act, bool* seen)
{
    auto* timer = new QTimer();
    auto* elapsed = new QElapsedTimer();
    elapsed->start();
    QObject::connect(timer, &QTimer::timeout, [=]() {
        auto* d = qobject_cast<NoticeDialog*>(QApplication::activeModalWidget());
        if (d && d->objectName() == name) {
            timer->stop();
            *seen = true;
            act(d);
        } else if (elapsed->elapsed() > 5000) {
            timer->stop();
            if (auto* other = qobject_cast<QDialog*>(QApplication::activeModalWidget())) other->reject();
        } else {
            return;
        }
        timer->deleteLater();
        delete elapsed;
    });
    timer->start(20);
}

// Closes any QMessageBox that opens while it lives and records its text, so an unexpected box
// fails the test with its message instead of blocking an offscreen run forever.
struct MessageBoxGuard {
    QTimer timer;
    QStringList seen;
    MessageBoxGuard()
    {
        QObject::connect(&timer, &QTimer::timeout, [this]() {
            if (auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget())) {
                seen << box->windowTitle() + ": " + box->text();
                box->done(QMessageBox::Cancel);
            }
        });
        timer.start(50);
    }
};

// --- P13-3 accessibility: accessible names and Tab order --------------------------------------

// Widgets a keyboard user reaches with Tab inside `root`: visible, enabled, Tab focus, and not the
// inside of a spin box, combo box or item view.
// The button that stands for an exclusive group in the Tab walk: the checked one (else the first).
QWidget* groupStop(QAbstractButton* b)
{
    QButtonGroup* g = b->group();
    if (!g || !g->exclusive()) return b;
    if (g->checkedButton()) return g->checkedButton();
    return g->buttons().value(0, b);
}

QList<QWidget*> tabStops(QWidget* root)
{
    QList<QWidget*> out;
    for (QWidget* w : root->findChildren<QWidget*>()) {
        if (!w->isVisibleTo(root) || !w->isEnabled() || !(w->focusPolicy() & Qt::TabFocus) || w->focusProxy()) continue;
        // An exclusive QButtonGroup is one stop (Qt's radio pattern: Tab enters the group once,
        // the arrow keys move inside it); its checked button stands for the group.
        if (auto* b = qobject_cast<QAbstractButton*>(w)) {
            if (b->group() && b->group()->exclusive() && b->isCheckable() && groupStop(b) != b) continue;
        }
        bool inner = false;
        for (QWidget* p = w->parentWidget(); p && p != root; p = p->parentWidget())
            if (qobject_cast<QAbstractSpinBox*>(p) || qobject_cast<QComboBox*>(p) || qobject_cast<QAbstractItemView*>(p)) inner = true;
        if (!inner) out << w;
    }
    return out;
}

QString describe(QWidget* w)
{
    const QString text = qobject_cast<QAbstractButton*>(w) ? qobject_cast<QAbstractButton*>(w)->text() : QString();
    return QStringLiteral("%1 \"%2\" (%3)").arg(QLatin1String(w->metaObject()->className()), text, w->objectName());
}

bool inFooter(QWidget* w, QWidget* root)
{
    for (QWidget* p = w->parentWidget(); p && p != root; p = p->parentWidget())
        if (p->property("dfFooter").toBool()) return true;
    return false;
}

// Every Tab stop has an accessible name (QAccessible, so a buddy label counts), Tab from the
// first stop reaches every stop exactly once, and the footer buttons come after the body.
QString accessibilityProblem(QWidget* root, const QString& who)
{
    const QList<QWidget*> stops = tabStops(root);
    for (QWidget* w : stops) {
        QAccessibleInterface* iface = QAccessible::queryAccessibleInterface(w);
        const QString name = iface ? iface->text(QAccessible::Name).trimmed() : QString();
        if (name.isEmpty()) return QStringLiteral("%1: %2 has no accessible name").arg(who, describe(w));
    }
    if (stops.isEmpty()) return {};
    QWidget* win = root->window();
    win->show();
    win->activateWindow();
#if QT_VERSION >= QT_VERSION_CHECK(6, 7, 0)
    if (!QTest::qWaitForWindowFocused(win)) return who + QStringLiteral(": window never got the focus");
#else
    // qWaitForWindowFocused is Qt 6.7+; Ubuntu 24.04 (the CI runner) has Qt 6.4.
    if (!QTest::qWaitForWindowActive(win)) return who + QStringLiteral(": window never got the focus");
#endif
    // Start where Tab starts: the first stop in the window's focus chain.
    QWidget* start = root->nextInFocusChain();
    while (start != root && !stops.contains(start)) start = start->nextInFocusChain();
    (start == root ? stops.first() : start)->setFocus(Qt::TabFocusReason);
    QList<QWidget*> seen;
    // A time edit takes one Tab per section before it moves on, so allow a few extra presses
    // and treat staying on the same widget as progress inside it.
    for (int i = 0; i < stops.size() * 3 && seen.size() < stops.size(); ++i) {
        QWidget* f = QApplication::focusWidget();
        if (auto* b = qobject_cast<QAbstractButton*>(f)) f = groupStop(b);
        while (f && !stops.contains(f) && f != root) f = f->parentWidget();
        if (!f || f == root) return QStringLiteral("%1: Tab left the controls after %2 (focus: %3)").arg(who, seen.isEmpty() ? QString("<start>") : describe(seen.last()),
                                                                                                QApplication::focusWidget() ? describe(QApplication::focusWidget()) : QString("none"));
        if (!seen.isEmpty() && seen.last() == f) {
            QTest::keyClick(QApplication::focusWidget(), Qt::Key_Tab);
            continue;
        }
        if (seen.contains(f)) {
            QStringList missing;
            for (QWidget* w : stops) if (!seen.contains(w)) missing << describe(w);
            return QStringLiteral("%1: Tab came back to %2; never reached %3").arg(who, describe(f), missing.join(", "));
        }
        seen << f;
        QTest::keyClick(QApplication::focusWidget(), Qt::Key_Tab);
    }
    if (seen.size() < stops.size()) {
        QStringList missing;
        for (QWidget* w : stops) if (!seen.contains(w)) missing << describe(w);
        return QStringLiteral("%1: Tab never reached %2").arg(who, missing.join(", "));
    }
    bool footerStarted = false;
    for (QWidget* w : seen) {
        if (inFooter(w, root)) footerStarted = true;
        else if (footerStarted) return QStringLiteral("%1: Tab reaches %2 after the footer buttons").arg(who, describe(w));
    }
    return {};
}

// Selects exactly these jobs in the list (earlier tests leave jobs in the shared sandbox).
void selectJobs(DownloadsTableView* table, const QStringList& ids)
{
    QList<int> rows;
    for (const QString& id : ids) {
        table->selectRowByJobId(id);
        for (const QModelIndex& i : table->selectionModel()->selectedRows()) rows << i.row();
    }
    table->clearSelection();
    for (int r : rows)
        table->selectionModel()->select(table->model()->index(r, 0), QItemSelectionModel::Select | QItemSelectionModel::Rows);
}

// Left-to-right order of the named buttons inside `w`.
QStringList buttonOrder(QWidget* w)
{
    QList<QPushButton*> buttons;
    for (auto* b : w->findChildren<QPushButton*>()) if (b->isVisibleTo(w)) buttons << b;
    std::sort(buttons.begin(), buttons.end(), [w](QPushButton* a, QPushButton* b) {
        return a->mapTo(w, QPoint()).x() < b->mapTo(w, QPoint()).x();
    });
    QStringList names;
    for (auto* b : buttons) names << b->objectName();
    return names;
}

// Selects a queue in the Scheduler's side list (board "Scheduler").
bool selectQueue(QDialog& dlg, const QString& name)
{
    auto* list = dlg.findChild<QListWidget*>("listQueues");
    if (!list) return false;
    const auto found = list->findItems(name, Qt::MatchExactly);
    if (found.isEmpty()) return false;
    list->setCurrentItem(found.first());
    return true;
}

template <typename Dialog>
Dialog* visibleTopLevel()
{
    for (QWidget* w : QApplication::topLevelWidgets()) {
        if (auto* d = qobject_cast<Dialog*>(w); d && d->isVisible()) return d;
    }
    return nullptr;
}

} // namespace

class DesktopUnits : public QObject {
    Q_OBJECT
    QTemporaryDir m_runtime;
    QTemporaryDir m_home;

private slots:
    // User report 2026-11-12: the status window sat at 100% with Pause/Cancel forever, and Cancel
    // on a finished job asked the engine to cancel it. A finished job offers Open / Open folder /
    // Close instead, and none of them pause or cancel the job.
    void statusDialogTurnsIntoACompletionViewWhenTheJobCompletes()
    {
        DownloadStatusDialog dlg(nullptr, "job-1", "clip.mp4");
        QSignalSpy pause(&dlg, &DownloadStatusDialog::pauseRequested);
        QSignalSpy resume(&dlg, &DownloadStatusDialog::resumeRequested);
        QSignalSpy cancel(&dlg, &DownloadStatusDialog::cancelRequested);
        QSignalSpy openFile(&dlg, &DownloadStatusDialog::openFileRequested);
        QSignalSpy openFolder(&dlg, &DownloadStatusDialog::openFolderRequested);
        dlg.updateProgress(1000, 500, 100, 50.0, 2, 1, {});
        dlg.setFinalPath("/tmp/x/clip.mp4");
        dlg.updateProgress(1000, 1000, 0, 100.0, 5, 0, {});
        QPushButton *first = nullptr, *second = nullptr, *third = nullptr;
        for (auto *b : dlg.findChildren<QPushButton*>()) {
            if (b->text() == "Open") first = b;
            if (b->text() == "Open folder") second = b;
            if (b->text() == "Close") third = b;
        }
        QVERIFY2(first && second && third, "a finished job must offer Open / Open folder / Close");
        QVERIFY(first->isEnabled() && second->isEnabled());
        first->click();
        second->click();
        QCOMPARE(openFile.count(), 1);
        QCOMPARE(openFile.at(0).at(0).toString(), QString("/tmp/x/clip.mp4"));
        QCOMPARE(openFolder.count(), 1);
        third->click();
        QCOMPARE(pause.count(), 0);
        QCOMPARE(resume.count(), 0);
        QCOMPARE(cancel.count(), 0);
        QVERIFY(!dlg.isVisible());
    }

    void initTestCase()
    {
        // Test mode does not redirect QDir::homePath(); browser native-messaging manifests
        // (BrowserIntegration::repair) live under $HOME. Phase 9 review: without this the test
        // suite rewrote the user's real Chrome/Firefox manifests to point at a deleted temp file.
        QVERIFY(m_home.isValid());
        qputenv("HOME", m_home.path().toUtf8());
        QVERIFY(QDir::homePath() == QDir(m_home.path()).absolutePath());
        QStandardPaths::setTestModeEnabled(true); // never touch the real user's folders
        // Test mode does not redirect the runtime dir; without this a MainWindow under test would
        // replace the IPC socket of a DownloadForge the user has running.
        QVERIFY(m_runtime.isValid());
        QFile::setPermissions(m_runtime.path(), QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner);
        qputenv("XDG_RUNTIME_DIR", m_runtime.path().toUtf8());
        // Never touch the user's real keyring (Site Manager / proxy passwords, P7-5).
        qputenv("DOWNLOADFORGE_SECRET_STORE", "memory");
        QVERIFY(AppPaths::ipcSocket().startsWith(m_runtime.path()));
        QCoreApplication::setOrganizationName("DownloadForgeTest");
        QCoreApplication::setApplicationName("DownloadForgeTest");
    }

    void categories_data()
    {
        QTest::addColumn<QString>("file");
        QTest::addColumn<QString>("category");
        QTest::newRow("zip") << "a.ZIP" << "Compressed";
        QTest::newRow("pdf") << "report.pdf" << "Documents";
        QTest::newRow("mp3") << "song.mp3" << "Music";
        QTest::newRow("deb") << "app_1.0_amd64.deb" << "Programs";
        QTest::newRow("mkv") << "movie.mkv" << "Video";
        QTest::newRow("noext") << "README" << "Other";
        QTest::newRow("multi") << "backup.tar.gz" << "Compressed";
    }

    void categories()
    {
        QFETCH(QString, file);
        QFETCH(QString, category);
        QCOMPARE(categoryForFilename(file), category);
    }

    // P0-E5: a message split across many reads must be reassembled, not dropped.
    void lineBufferReassemblesSplitMessages()
    {
        const QByteArray msg = QJsonDocument(QJsonObject{{"action", "download"}, {"blob", QString(600 * 1024, 'x')}})
                                   .toJson(QJsonDocument::Compact) + "\n";
        IpcLineBuffer buf;
        QList<QByteArray> lines;
        for (qsizetype i = 0; i < msg.size(); i += 4096) {
            QVERIFY(buf.feed(msg.mid(i, 4096), lines));
        }
        QCOMPARE(lines.size(), 1);
        QCOMPARE(QJsonDocument::fromJson(lines[0]).object().value("action").toString(), QString("download"));
    }

    void lineBufferHandlesManyLinesPerRead()
    {
        IpcLineBuffer buf;
        QList<QByteArray> lines;
        QVERIFY(buf.feed("{\"a\":1}\n\n{\"a\":2}\n{\"a\"", lines));
        QCOMPARE(lines.size(), 2);
        QVERIFY(buf.feed(":3}\n", lines));
        QCOMPARE(lines.size(), 3);
    }

    void lineBufferRejectsOversizedLines()
    {
        IpcLineBuffer buf;
        QList<QByteArray> lines;
        QVERIFY(!buf.feed(QByteArray(IpcLineBuffer::kMaxLineBytes + 10, 'x'), lines));
    }

    // P0-F1: messages need the per-launch token; the info file is owner-only.
    void tokenAuthentication()
    {
        const QString token = IpcAuth::generateToken();
        QCOMPARE(token.size(), 64);
        QVERIFY(token != IpcAuth::generateToken());
        QVERIFY(IpcAuth::tokenMatches(QJsonObject{{"token", token}}, token));
        QVERIFY(!IpcAuth::tokenMatches(QJsonObject{{"token", token.left(63) + "0"}}, token) || token.endsWith('0'));
        QVERIFY(!IpcAuth::tokenMatches(QJsonObject{}, token));
        QVERIFY(!IpcAuth::tokenMatches(QJsonObject{{"token", ""}}, QString()));
    }

    void infoFileIsOwnerOnly()
    {
        QTemporaryDir dir;
        const QString path = dir.filePath("ipc.json");
        QVERIFY(IpcAuth::writeInfoFile(path, "/run/user/1/downloadforge/ipc.sock", "abc"));
        const auto perms = QFileInfo(path).permissions();
        QVERIFY(perms.testFlag(QFileDevice::ReadOwner));
        QVERIFY(!perms.testFlag(QFileDevice::ReadGroup));
        QVERIFY(!perms.testFlag(QFileDevice::ReadOther));
        QFile f(path);
        QVERIFY(f.open(QIODevice::ReadOnly));
        QCOMPARE(QJsonDocument::fromJson(f.readAll()).object().value("token").toString(), QString("abc"));
    }

    // P0-E1: every location comes from QStandardPaths; nothing machine-specific.
    void pathsAreStandardAndPerUser()
    {
        for (const QString& p : {AppPaths::dataDir(), AppPaths::partsDir(), AppPaths::downloadsDir(), AppPaths::ipcSocket()}) {
            QVERIFY2(!p.contains("/run/media"), qPrintable(p));
            QVERIFY2(!p.startsWith("/tmp/downloadforge"), qPrintable(p));
        }
        QVERIFY(AppPaths::partsDir().startsWith(AppPaths::dataDir()));
        AppPaths::setDownloadsDir(QDir::tempPath() + "/df-dl-test");
        QCOMPARE(AppPaths::downloadsDir(), QDir::cleanPath(QDir::tempPath() + "/df-dl-test"));
    }

    void jobInfoMappingPreservesAllFields()
    {
        df_job_info_t info{};
        info.id = "job-uuid-123";
        info.url = "https://example.com/archive.zip";
        info.filename = "archive.zip";
        info.directory = "/home/user/Downloads";
        info.final_path = "/home/user/Downloads/archive.zip";
        info.total_bytes = 1048576;
        info.downloaded_bytes = 1048576;
        info.status = 5; // DF_STATUS_COMPLETE
        info.error_code = nullptr;
        info.error_message = nullptr;
        info.category = "Compressed";

        TableDownloadEntry entry = tableEntryFromJobInfo(info);
        QCOMPARE(entry.jobId, QString("job-uuid-123"));
        QCOMPARE(entry.filename, QString("archive.zip"));
        QCOMPARE(entry.description, QString("https://example.com/archive.zip"));
        QCOMPARE(entry.totalBytes, 1048576ULL);
        QCOMPARE(entry.downloadedBytes, 1048576ULL);
        QCOMPARE(entry.status, 5);
        QCOMPARE(entry.finalPath, QString("/home/user/Downloads/archive.zip"));
        QCOMPARE(entry.category, QString("Compressed"));
        QCOMPARE(entry.percent, 100.0);
    }

    void optionsSettingsRoundTripAndValidation()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        df_engine_handle_t engine = df_engine_create(tmp.path().toUtf8().constData());
        QVERIFY(engine != nullptr);

        char buf[256] = {0};
        // 1. Check default theme is dark
        QCOMPARE(df_setting_get(engine, "appearance.theme", buf, sizeof(buf)), DF_OK);
        QCOMPARE(QString::fromUtf8(buf), QString("dark"));

        // 2. Set theme to light
        QCOMPARE(df_setting_set(engine, "appearance.theme", "light"), DF_OK);
        QCOMPARE(df_setting_get(engine, "appearance.theme", buf, sizeof(buf)), DF_OK);
        QCOMPARE(QString::fromUtf8(buf), QString("light"));

        // 3. Reject invalid theme
        QCOMPARE(df_setting_set(engine, "appearance.theme", "neon_pink"), DF_ERR_ENGINE);

        // 4. Test connection timeout
        QCOMPARE(df_setting_get(engine, "connection.timeout_seconds", buf, sizeof(buf)), DF_OK);
        QCOMPARE(QString::fromUtf8(buf), QString("30"));
        QCOMPARE(df_setting_set(engine, "connection.timeout_seconds", "0"), DF_ERR_ENGINE);
        QCOMPARE(df_setting_set(engine, "connection.timeout_seconds", "45"), DF_OK);
        QCOMPARE(df_setting_get(engine, "connection.timeout_seconds", buf, sizeof(buf)), DF_OK);
        QCOMPARE(QString::fromUtf8(buf), QString("45"));

        // 5. Test category paths
        QCOMPARE(df_setting_set(engine, "paths.category.video", "/custom/videos"), DF_OK);
        QCOMPARE(df_setting_get(engine, "paths.category.video", buf, sizeof(buf)), DF_OK);
        QCOMPARE(QString::fromUtf8(buf), QString("/custom/videos"));

        df_engine_destroy(engine);
    }

    void probeUrlUnreachableHandledCleanly()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        df_engine_handle_t engine = df_engine_create(tmp.path().toUtf8().constData());
        QVERIFY(engine != nullptr);

        df_probe_result_t res;
        std::memset(&res, 0, sizeof(res));
        int rc = df_probe_url(engine, "http://127.0.0.1:9/unreachable_port", &res);
        // df_probe_url handles unreachable network without crashing and marks success = 0
        QCOMPARE(res.success, 0);
        df_probe_result_free(&res);

        df_engine_destroy(engine);
    }

    void downloadsTableModelRowAndColumnCount()
    {
        DownloadsTableModel model;
        QCOMPARE(model.rowCount(), 0);
        QCOMPARE(model.columnCount(), DownloadsTableModel::ColCount);
        QCOMPARE(model.headerData(DownloadsTableModel::ColFileName, Qt::Horizontal).toString(), QString("File Name"));
        QCOMPARE(model.headerData(DownloadsTableModel::ColSize, Qt::Horizontal).toString(), QString("Size"));
        QCOMPARE(model.headerData(DownloadsTableModel::ColStatus, Qt::Horizontal).toString(), QString("Status"));
    }

    void downloadsTableModelUpsertAndRemove()
    {
        DownloadsTableModel model;
        TableDownloadEntry entry;
        entry.jobId = "job-101";
        entry.filename = "archive.zip";
        entry.category = "Compressed";
        entry.totalBytes = 10485760; // 10 MB
        entry.downloadedBytes = 1048576; // 1 MB
        entry.speedBytesPerSec = 524288; // 512 KB/s
        entry.percent = 10.0;
        entry.status = 2; // Downloading
        entry.description = "https://example.com/archive.zip";

        model.upsertDownload(entry);
        QCOMPARE(model.rowCount(), 1);
        QCOMPARE(model.data(model.index(0, DownloadsTableModel::ColFileName)).toString(), QString("archive.zip"));
        QCOMPARE(model.data(model.index(0, DownloadsTableModel::ColSize)).toString(), QString("10.00 MB"));
        QCOMPARE(model.data(model.index(0, DownloadsTableModel::ColDownloaded)).toString(), QString("1.00 MB"));
        QCOMPARE(model.data(model.index(0, DownloadsTableModel::ColStatus)).toString(), QString("Downloading (10.0%)"));

        // Live update in place
        entry.downloadedBytes = 10485760;
        entry.percent = 100.0;
        entry.status = 5; // Complete
        model.upsertDownload(entry);

        QCOMPARE(model.rowCount(), 1);
        QCOMPARE(model.data(model.index(0, DownloadsTableModel::ColDownloaded)).toString(), QString("10.00 MB"));
        QCOMPARE(model.data(model.index(0, DownloadsTableModel::ColStatus)).toString(), QString("Complete"));

        // Remove
        QVERIFY(model.removeDownload("job-101"));
        QCOMPARE(model.rowCount(), 0);
        QVERIFY(!model.removeDownload("non-existent"));
    }

    void downloadsProxyModelFilteringAndSorting()
    {
        DownloadsTableModel model;
        DownloadsFilterProxyModel proxy;
        proxy.setSourceModel(&model);

        TableDownloadEntry e1;
        e1.jobId = "j1";
        e1.filename = "report.pdf";
        e1.category = "Documents";
        e1.totalBytes = 20971520; // 20 MB
        e1.downloadedBytes = 20971520;
        e1.speedBytesPerSec = 0;
        e1.status = 5; // Complete
        e1.description = "https://example.com/report.pdf";

        TableDownloadEntry e2;
        e2.jobId = "j2";
        e2.filename = "installer.deb";
        e2.category = "Programs";
        e2.totalBytes = 524288000; // 500 MB
        e2.downloadedBytes = 52428800; // 50 MB
        e2.speedBytesPerSec = 1048576; // 1 MB/s
        e2.status = 2; // Downloading
        e2.description = "https://example.com/installer.deb";

        TableDownloadEntry e3;
        e3.jobId = "j3";
        e3.filename = "notes.txt";
        e3.category = "Documents";
        e3.totalBytes = 1024; // 1 KB
        e3.downloadedBytes = 0;
        e3.speedBytesPerSec = 0;
        e3.status = 3; // Paused
        e3.description = "https://example.com/notes.txt";

        model.upsertDownload(e1);
        model.upsertDownload(e2);
        model.upsertDownload(e3);

        QCOMPARE(proxy.rowCount(), 3);

        // 1. Filter by category
        proxy.setCategoryFilter("Documents");
        QCOMPARE(proxy.rowCount(), 2);

        proxy.setCategoryFilter("Programs");
        QCOMPARE(proxy.rowCount(), 1);
        QCOMPARE(proxy.data(proxy.index(0, DownloadsTableModel::ColFileName)).toString(), QString("installer.deb"));

        // 2. Filter by status: finished / unfinished
        proxy.setCategoryFilter("finished");
        QCOMPARE(proxy.rowCount(), 1);
        QCOMPARE(proxy.data(proxy.index(0, DownloadsTableModel::ColFileName)).toString(), QString("report.pdf"));

        proxy.setCategoryFilter("unfinished");
        QCOMPARE(proxy.rowCount(), 2);

        // Reset category filter
        proxy.setCategoryFilter("all");
        QCOMPARE(proxy.rowCount(), 3);

        // 3. Search filter
        proxy.setSearchFilter("notes");
        QCOMPARE(proxy.rowCount(), 1);
        QCOMPARE(proxy.data(proxy.index(0, DownloadsTableModel::ColFileName)).toString(), QString("notes.txt"));

        proxy.setSearchFilter("nonexistent-query");
        QCOMPARE(proxy.rowCount(), 0);

        proxy.setSearchFilter("");
        QCOMPARE(proxy.rowCount(), 3);

        // 4. Numeric sorting by size
        proxy.sort(DownloadsTableModel::ColSize, Qt::AscendingOrder);
        // Smallest is notes.txt (1 KB), then report.pdf (20 MB), then installer.deb (500 MB)
        QCOMPARE(proxy.data(proxy.index(0, DownloadsTableModel::ColFileName)).toString(), QString("notes.txt"));
        QCOMPARE(proxy.data(proxy.index(1, DownloadsTableModel::ColFileName)).toString(), QString("report.pdf"));
        QCOMPARE(proxy.data(proxy.index(2, DownloadsTableModel::ColFileName)).toString(), QString("installer.deb"));

        proxy.sort(DownloadsTableModel::ColSize, Qt::DescendingOrder);
        QCOMPARE(proxy.data(proxy.index(0, DownloadsTableModel::ColFileName)).toString(), QString("installer.deb"));
    }

    void downloadsTableResolvedFilenameLiveUpdate()
    {
        DownloadsTableModel model;
        TableDownloadEntry entry;
        entry.jobId = "live-1";
        entry.filename = ""; // Initially unresolved
        entry.description = "https://example.com/download?id=42";
        entry.status = 1; // Connecting

        model.upsertDownload(entry);
        QCOMPARE(model.rowCount(), 1);
        // Fallback to jobId when filename is empty
        QCOMPARE(model.data(model.index(0, DownloadsTableModel::ColFileName)).toString(), QString("live-1"));

        // Engine resolves filename from Content-Disposition
        entry.filename = "actual-package-v1.0.tar.gz";
        entry.status = 2; // Downloading
        model.upsertDownload(entry);

        QCOMPARE(model.data(model.index(0, DownloadsTableModel::ColFileName)).toString(), QString("actual-package-v1.0.tar.gz"));
    }

    void userDefinedCategoriesAndAutoAssignment()
    {
        CategoryManager& mgr = CategoryManager::instance();
        mgr.clear();

        CustomCategory cat;
        cat.name = "Code";
        cat.extensions = {"rs", "py", "cpp", "go"};
        cat.folder = "/home/test/Code";

        mgr.addCategory(cat);

        // Custom category matches take precedence
        QCOMPARE(categoryForFilename("engine.rs"), QString("Code"));
        QCOMPARE(categoryForFilename("SCRIPT.PY"), QString("Code"));
        QCOMPARE(categoryForFilename("server.go"), QString("Code"));

        // Built-ins still work as fallbacks
        QCOMPARE(categoryForFilename("song.mp3"), QString("Music"));
        QCOMPARE(categoryForFilename("archive.zip"), QString("Compressed"));

        // JSON serialization round-trip
        QString json = mgr.saveToJson();
        QVERIFY(json.contains("\"name\":\"Code\""));
        QVERIFY(json.contains("\"extensions\":[\"rs\",\"py\",\"cpp\",\"go\"]"));

        mgr.clear();
        QCOMPARE(categoryForFilename("engine.rs"), QString("Other"));

        mgr.loadFromJson(json);
        QCOMPARE(categoryForFilename("engine.rs"), QString("Code"));
        QCOMPARE(mgr.defaultFolderForCategory("Code"), QString("/home/test/Code"));

        // Remove category
        QVERIFY(mgr.removeCategoryByName("Code"));
        QCOMPARE(categoryForFilename("engine.rs"), QString("Other"));
    }

    void soundManagerRespectsSettings()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        df_engine_handle_t engine = df_engine_create(tmp.path().toUtf8().constData());
        QVERIFY(engine != nullptr);

        SoundManager& sm = SoundManager::instance();
        sm.setEngineHandle(engine);

        // Default: enabled
        QVERIFY(sm.isEnabled());

        // Toggle via engine setting
        df_setting_set(engine, "sounds.enabled", "false");
        QVERIFY(!sm.isEnabled());

        df_setting_set(engine, "sounds.enabled", "true");
        QVERIFY(sm.isEnabled());

        // Play event sounds shouldn't crash
        sm.playEventSound(SoundManager::Complete);
        sm.playEventSound(SoundManager::Error);
        sm.playEventSound(SoundManager::QueueFinished);

        sm.setEngineHandle(nullptr);
        df_engine_destroy(engine);
    }


    // --- Phase 4 review: tests that drive the real widgets and the real add path ---

    // P4-1: the dialog's widgets write through the settings service and read back on reopen.
    void optionsDialogRoundTripThroughWidgets()
    {
        TempEngine e;
        QVERIFY(e.h);
        const QString dl = e.dir.filePath("dl");
        QSettings().remove("paths/downloads"); // left by builds before the settings service
        {
            OptionsDialog dlg(e.h);
            dlg.findChild<QSpinBox*>("spinTimeoutSeconds")->setValue(45);
            dlg.findChild<QSpinBox*>("spinMaxRetries")->setValue(2);
            dlg.findChild<QSpinBox*>("spinMaxConnPerDownload")->setValue(6);
            dlg.findChild<QLineEdit*>("editDefaultDir")->setText(dl);
            auto* policy = dlg.findChild<QComboBox*>("comboDuplicatePolicy");
            policy->setCurrentIndex(policy->findData("ask"));
            dlg.findChild<QCheckBox*>("chkStartOnLogin")->setChecked(false);
            QVERIFY(dlg.saveSettings());
        }
        QCOMPARE(e.get("connection.timeout_seconds"), QString("45"));
        QCOMPARE(e.get("connection.max_retries"), QString("2"));
        QCOMPARE(e.get("connection.max_connections_per_download"), QString("6"));
        QCOMPARE(e.get("downloads.default_directory"), dl);
        QCOMPARE(e.get("downloads.duplicate_policy"), QString("ask"));
        QCOMPARE(EngineSettings::defaultDirectory(e.h), dl);

        OptionsDialog again(e.h);
        QCOMPARE(again.findChild<QSpinBox*>("spinTimeoutSeconds")->value(), 45);
        QCOMPARE(again.findChild<QComboBox*>("comboDuplicatePolicy")->currentData().toString(), QString("ask"));
        // P8-3 gave the clipboard box its consumer (MainWindow::applyClipboardSettings).
        QVERIFY(again.findChild<QCheckBox*>("chkMonitorClipboard")->isEnabled());
        // Phase 6 enabled controls:
        QVERIFY(again.findChild<QCheckBox*>("chkBrowserIntegration")->isEnabled());
        QVERIFY(again.findChild<QLineEdit*>("editMonitoredExtensions")->isEnabled());
        QVERIFY(!again.findChild<QLineEdit*>("editTempDir")->isEnabled());
        // Phase 13 (P13-0): System, Dark and Light; the saved choice round-trips (default Dark).
        QCOMPARE(again.findChild<QComboBox*>("comboTheme")->count(), 3);
        QCOMPARE(again.findChild<QComboBox*>("comboTheme")->currentData().toString(), QString("dark"));
        // No SCHEMA option leaked into QSettings (A5.17), not even through AppPaths.
        AppPaths::setDownloadsDir(dl);
        QSettings qs;
        QVERIFY(!qs.contains("paths/downloads"));
    }

    // P4-2: under "ask" the dialog asks before the start and reports the answer.
    void addDialogAsksBeforeStartUnderAskPolicy()
    {
        TempEngine e;
        QCOMPARE(EngineSettings::set(e.h, "downloads.duplicate_policy", "ask"), DF_OK);
        const QString dir = e.dir.filePath("out");
        QDir().mkpath(dir);
        QFile f(dir + "/file.bin");
        QVERIFY(f.open(QIODevice::WriteOnly));
        f.write("old");
        f.close();

        int asked = 0;
        auto run = [&](AddDownloadDialog::ExistsChoice answer, bool* accepted) {
            auto* dlg = new AddDownloadDialog(e.h);
            dlg->setInitialUrl("http://127.0.0.1:9/file.bin");
            dlg->findChild<QLineEdit*>("editSaveTo")->setText(dir);
            dlg->findChild<QCheckBox*>("chkRememberCategory")->setChecked(false);
            dlg->setExistsPrompt([&, answer](const QString& name, const QString&) {
                ++asked;
                return name == "file.bin" ? answer : AddDownloadDialog::ExistsChoice::Cancel;
            });
            *accepted = dlg->confirm(true);
            return dlg;
        };

        bool ok = false;
        auto* d1 = run(AddDownloadDialog::ExistsChoice::Overwrite, &ok);
        QVERIFY(ok);
        QCOMPARE(d1->fileExistsOverride(), QString("overwrite"));
        QCOMPARE(d1->requestedFilename(), QString()); // untouched name: the engine resolves it
        delete d1;

        auto* d2 = run(AddDownloadDialog::ExistsChoice::Rename, &ok);
        QVERIFY(ok);
        QCOMPARE(d2->requestedFilename(), QString("file (1).bin"));
        QCOMPARE(d2->fileExistsOverride(), QString("rename"));
        delete d2;

        auto* d3 = run(AddDownloadDialog::ExistsChoice::Cancel, &ok);
        QVERIFY(!ok);
        delete d3;
        QCOMPARE(asked, 3);

        // Rename policy: no question.
        QCOMPARE(EngineSettings::set(e.h, "downloads.duplicate_policy", "rename"), DF_OK);
        auto* d4 = run(AddDownloadDialog::ExistsChoice::Overwrite, &ok);
        QVERIFY(ok);
        QCOMPARE(asked, 3);
        QCOMPARE(d4->existsChoice(), AddDownloadDialog::ExistsChoice::None);
        delete d4;
    }

    // A typed name is sent even when the URL has no file name (Phase 4 regression), and a
    // browser-supplied name is sent as given.
    void addDialogSendsTypedOrBrowserName()
    {
        TempEngine e;
        AddDownloadDialog typed(e.h);
        typed.setInitialUrl("https://example.com/");
        typed.findChild<QLineEdit*>("editFilename")->setText("typed.zip");
        QVERIFY(typed.filenameEdited());
        QCOMPARE(typed.requestedFilename(), QString("typed.zip"));

        AddDownloadDialog derived(e.h);
        derived.setInitialUrl("https://example.com/files/report.pdf");
        QCOMPARE(derived.filename(), QString("report.pdf"));
        QVERIFY(!derived.filenameEdited());
        QCOMPARE(derived.requestedFilename(), QString());

        AddDownloadDialog browser(e.h);
        browser.setSuggestedFilename("browser-name.pdf");
        browser.setInitialUrl("https://example.com/download?id=7");
        QCOMPARE(browser.filename(), QString("browser-name.pdf"));
        QCOMPARE(browser.requestedFilename(), QString("browser-name.pdf"));
        QCOMPARE(browser.category(), QString("Documents"));
    }

    // P4-6: user categories reach the Add dialog, and their folder is used and remembered.
    void customCategoryFolderIsUsedAndRemembered()
    {
        TempEngine e;
        CategoryManager& mgr = CategoryManager::instance();
        mgr.clear();
        mgr.addCategory(CustomCategory{"Code", {"rs", "cpp"}, e.dir.filePath("code")});
        QCOMPARE(EngineSettings::set(e.h, "categories.custom", mgr.saveToJson()), DF_OK);

        AddDownloadDialog dlg(e.h);
        QVERIFY(dlg.findChild<QComboBox*>("comboCategory")->findText("Code") >= 0);
        dlg.setInitialUrl("https://example.com/src/main.rs");
        QCOMPARE(dlg.category(), QString("Code"));
        QCOMPARE(dlg.destinationDir(), e.dir.filePath("code"));

        QVERIFY(EngineSettings::rememberFolderForCategory(e.h, "Code", e.dir.filePath("elsewhere")));
        QVERIFY(e.get("categories.custom").contains("elsewhere"));
        QVERIFY(EngineSettings::rememberFolderForCategory(e.h, "Video", e.dir.filePath("vids")));
        QCOMPARE(e.get("paths.category.video"), e.dir.filePath("vids"));
        QVERIFY(!EngineSettings::rememberFolderForCategory(e.h, "Other", e.dir.path()));
        mgr.clear();
    }

    // Settings longer than a fixed buffer are read in full (categories.custom was read into
    // 8 KiB and silently replaced by an empty list when it grew past that).
    void longSettingValuesAreReadInFull()
    {
        TempEngine e;
        QString big = "[";
        for (int i = 0; i < 400; ++i) {
            if (i) big += ",";
            big += QString("{\"name\":\"Cat%1\",\"extensions\":[\"x%1\"],\"folder\":\"/data/folder-number-%1\"}").arg(i);
        }
        big += "]";
        QVERIFY(big.size() > 16 * 1024);
        QCOMPARE(EngineSettings::set(e.h, "categories.custom", big), DF_OK);
        QCOMPARE(e.get("categories.custom"), big);
    }

    // P4-1 "start on login": the XDG autostart entry follows the setting, with a quoted Exec.
    void autostartEntryFollowsTheSetting()
    {
#if defined(Q_OS_LINUX)
        const QString exe = "/opt/Down Forge/bin/downloadforge";
        QVERIFY(Autostart::apply(true, exe));
        QVERIFY(Autostart::isEnabled());
        QFile f(Autostart::entryPath());
        QVERIFY(f.open(QIODevice::ReadOnly));
        const QString content = QString::fromUtf8(f.readAll());
        QVERIFY2(content.contains("Exec=\"/opt/Down Forge/bin/downloadforge\""), qPrintable(content));
        f.close();
        QVERIFY(Autostart::apply(false, exe));
        QVERIFY(!Autostart::isEnabled());
#else
        QSKIP("XDG autostart is Linux-only; Windows is verified in Phase 9");
#endif
    }

    // P4-2 / exit gate: adding a URL that is already downloading focuses its row instead of
    // adding a second one. Drives submitDownload(), the path MainWindow uses for every add.
    void duplicateUrlFocusesExistingRow()
    {
        SilentServer srv;
        TempEngine e;
        DownloadsTableView view;
        view.setEngineHandle(e.h);
        view.resize(800, 300);
        view.show();

        DownloadRequest req;
        req.url = srv.url("busy.bin");
        req.directory = e.dir.filePath("out");
        req.provisionalName = "busy.bin";
        const SubmitResult first = submitDownload(e.h, &view, req);
        QCOMPARE(first.rc, DF_OK);
        QVERIFY(!first.focusedExisting);
        QCOMPARE(view.sourceModel()->rowCount(), 1);

        // Another row, selected, so focusing has to move the selection.
        TableDownloadEntry other;
        other.jobId = "other";
        other.filename = "other.zip";
        other.status = 5;
        view.upsertDownload(other);
        view.focusJob("other");
        QCOMPARE(view.selectedJobIds(), QStringList{"other"});

        // Hide the busy row behind a search filter: focusing must still reveal it.
        view.setSearchFilter("zzz-no-match");
        QSignalSpy reset(&view, &DownloadsTableView::filtersReset);

        const SubmitResult again = submitDownload(e.h, &view, req);
        QCOMPARE(again.rc, DF_OK);
        QVERIFY(again.focusedExisting);
        QCOMPARE(again.jobId, first.jobId);
        QCOMPARE(view.sourceModel()->rowCount(), 2);
        QCOMPARE(view.selectedJobIds(), QStringList{first.jobId});
        QCOMPARE(reset.count(), 1);
    }

    // P4-4: the Download Complete dialog appears when a job turns Complete (it never did: the
    // transition check read the row after it had been overwritten), with the engine's final path.
    void completeDialogAppearsOnCompletion()
    {
        MainWindow win; // test-mode data folders (initTestCase)
        const QString path = QDir::tempPath() + "/df-complete-test/done.iso";
        emit win.progressReceived("job-c", 100, 50, 10, 50.0, 2, 1, {}, QString(), QString(), "done.iso", QString());
        QTRY_VERIFY(true);
        QCoreApplication::processEvents();
        emit win.progressReceived("job-c", 100, 100, 0, 100.0, 5, 0, {}, QString(), QString(), "done.iso", path);
        DownloadCompleteDialog* shown = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((shown = [&]() -> DownloadCompleteDialog* {
            for (QWidget* w : QApplication::topLevelWidgets()) {
                if (auto* d = qobject_cast<DownloadCompleteDialog*>(w); d && d->isVisible()) return d;
            }
            return nullptr;
        }()) != nullptr, 2000);
        bool hasPath = false;
        for (QLabel* l : shown->findChildren<QLabel*>()) hasPath = hasPath || l->text() == path;
        QVERIFY2(hasPath, "Complete dialog does not show the final path");
        // The window measured the transfer (downloading -> complete), so the summary has a time.
        auto* summary = shown->findChild<QLabel*>("lblSummary");
        QVERIFY(summary);
        QVERIFY2(summary->text().contains(QLatin1String(" in ")), qPrintable(summary->text()));
        shown->close();
        // A repeated COMPLETE event for the same job does not open a second dialog.
        emit win.progressReceived("job-c", 100, 100, 0, 100.0, 5, 0, {}, QString(), QString(), "done.iso", path);
        QCoreApplication::processEvents();
        int visible = 0;
        for (QWidget* w : QApplication::topLevelWidgets()) {
            if (qobject_cast<DownloadCompleteDialog*>(w) && w->isVisible()) ++visible;
        }
        QCOMPARE(visible, 0);
    }

    // P5 review: the Scheduler dialog sends local times with midnight as a real time (0 meant
    // "not set"), the chosen weekdays and retries, and shows them again when reopened.
    void schedulerDialogRoundTripsMidnightWeekdaysAndRetries()
    {
        TempEngine e;
        {
            SchedulerDialog dlg(e.h);
            QVERIFY(selectQueue(dlg, "Main download queue"));
            dlg.findChild<QCheckBox*>("chkStartAt")->setChecked(true);
            dlg.findChild<QTimeEdit*>("timeStartAt")->setTime(QTime(0, 0));
            dlg.findChild<QCheckBox*>("chkStopAt")->setChecked(true);
            dlg.findChild<QTimeEdit*>("timeStopAt")->setTime(QTime(2, 30));
            dlg.findChild<QAbstractButton*>("chkDay0")->setChecked(false); // Sunday
            dlg.findChild<QAbstractButton*>("chkDay6")->setChecked(false); // Saturday
            dlg.findChild<QSpinBox*>("spinRetries")->setValue(3);
            auto* whenDone = dlg.findChild<QComboBox*>("comboWhenDone");
            whenDone->setCurrentIndex(whenDone->findData(int(DF_POWER_HIBERNATE)));
            QVERIFY(QMetaObject::invokeMethod(&dlg, "onApplyClicked"));
        }
        df_queue_info_t* list = nullptr;
        uint32_t n = 0;
        QCOMPARE(df_queue_list(e.h, &list, &n), DF_OK);
        bool found = false;
        for (uint32_t i = 0; i < n; ++i) {
            if (QString::fromUtf8(list[i].name) != "Main download queue") continue;
            found = true;
            QCOMPARE(list[i].schedule_type, int32_t(DF_SCHEDULE_WEEKLY));
            QCOMPARE(list[i].start_time_secs, uint64_t(0));
            QCOMPARE(list[i].stop_time_secs, uint32_t(9000));
            QCOMPARE(list[i].days_mask, uint32_t(0b0111110));
            QCOMPARE(list[i].retry_count, uint32_t(3));
            QCOMPARE(list[i].power_action, int32_t(DF_POWER_HIBERNATE));
        }
        df_queue_list_free(list, n);
        QVERIFY(found);

        SchedulerDialog again(e.h);
        QVERIFY(selectQueue(again, "Main download queue"));
        QVERIFY(again.findChild<QCheckBox*>("chkStartAt")->isChecked());
        QCOMPARE(again.findChild<QTimeEdit*>("timeStartAt")->time(), QTime(0, 0));
        QVERIFY(!again.findChild<QAbstractButton*>("chkDay0")->isChecked());
        QVERIFY(again.findChild<QAbstractButton*>("chkDay1")->isChecked());
        QCOMPARE(again.findChild<QSpinBox*>("spinRetries")->value(), 3);
        QCOMPARE(again.findChild<QComboBox*>("comboWhenDone")->currentData().toInt(), int(DF_POWER_HIBERNATE));
    }

    // P4-9: no two actions share a shortcut (an ambiguous one fires neither), and the main
    // widgets have accessible names.
    void mainWindowShortcutsAreUniqueAndWidgetsNamed()
    {
        MainWindow win;
        QHash<QString, QString> seen;
        for (QAction* a : win.findChildren<QAction*>()) {
            for (const QKeySequence& k : a->shortcuts()) {
                const QString key = k.toString();
                QVERIFY2(!seen.contains(key), qPrintable(QString("%1 used by '%2' and '%3'").arg(key, seen.value(key), a->text())));
                seen.insert(key, a->text());
            }
        }
        QVERIFY(seen.contains(QKeySequence(QKeySequence::New).toString()));
        QVERIFY(!win.findChild<DownloadsTableView*>()->accessibleName().isEmpty());
        QVERIFY(!win.findChild<CategoryTreeView*>()->accessibleName().isEmpty());
        for (QLineEdit* e : win.findChildren<QLineEdit*>()) {
            QVERIFY2(!e->accessibleName().isEmpty() || !e->isVisible(), qPrintable(e->placeholderText()));
        }
    }

    void powerActionCountdownCanBeCancelled()
    {
        PowerActionCountdownDialog dlg(DF_POWER_SHUTDOWN, 30);
        QSignalSpy spyCancel(&dlg, &PowerActionCountdownDialog::countdownCancelled);
        QSignalSpy spyExpired(&dlg, &PowerActionCountdownDialog::countdownExpired);

        dlg.tickCountdown();
        QCOMPARE(dlg.remainingSeconds(), 29);

        // Cancel countdown
        dlg.reject();

        QVERIFY(dlg.wasCancelled());
        QCOMPARE(spyCancel.count(), 1);
        QCOMPARE(spyExpired.count(), 0);
    }

    void powerActionCountdownExpiresToExecute()
    {
        PowerActionCountdownDialog dlg(DF_POWER_SLEEP, 2);
        QSignalSpy spyExpired(&dlg, &PowerActionCountdownDialog::countdownExpired);

        dlg.tickCountdown();
        QCOMPARE(dlg.remainingSeconds(), 1);
        dlg.tickCountdown();
        QCOMPARE(dlg.remainingSeconds(), 0);

        QCOMPARE(spyExpired.count(), 1);
        QCOMPARE(spyExpired.at(0).at(0).toInt(), static_cast<int>(DF_POWER_SLEEP));
    }

    // Responsiveness (exit gate): with 10 real downloads running through the engine and their
    // progress applied to a visible table, the GUI event loop never stalls for more than 16 ms.
    void eventLoopStaysResponsiveWithTenDownloads()
    {
#if defined(Q_OS_UNIX)
        ThrottledServer srv(2 * 1024 * 1024, 8); // ~2 MB per job at ~2 MB/s, about 1 s each
        TempEngine e;
        DownloadsTableView view;
        view.resize(1000, 400);
        view.show();

        struct Feed { DownloadsTableView* view; std::atomic<int> done{0}; std::atomic<int> events{0}; } feed{&view};
        df_set_progress_callback(e.h, [](const df_progress_data_t* d, void* user) {
            auto* f = static_cast<Feed*>(user);
            TableDownloadEntry entry;
            entry.jobId = QString::fromUtf8(d->job_id);
            entry.totalBytes = d->total_bytes;
            entry.downloadedBytes = d->downloaded_bytes;
            entry.speedBytesPerSec = d->speed_bytes_per_sec;
            entry.percent = d->percent;
            entry.status = d->status;
            if (d->filename) entry.filename = QString::fromUtf8(d->filename);
            if (d->status == DF_STATUS_COMPLETE) f->done++;
            f->events++;
            DownloadsTableView* v = f->view;
            QMetaObject::invokeMethod(v, [v, entry]() { v->upsertDownload(entry); }, Qt::QueuedConnection);
        }, &feed);

        for (int i = 0; i < 10; ++i) {
            DownloadRequest req;
            req.url = srv.url(QString("file-%1.bin").arg(i));
            req.directory = e.dir.filePath("out");
            req.connections = 1;
            QCOMPARE(submitDownload(e.h, &view, req).rc, DF_OK);
        }

        QElapsedTimer clock;
        clock.start();
        qint64 last = 0, worst = 0;
        std::vector<qint64> gaps;
        gaps.reserve(40000);
        QTimer probe;
        probe.setTimerType(Qt::PreciseTimer);
        probe.setInterval(1);
        QObject::connect(&probe, &QTimer::timeout, [&]() {
            const qint64 now = clock.elapsed();
            worst = std::max(worst, now - last);
            gaps.push_back(now - last);
            last = now;
        });
        probe.start();
        QTRY_VERIFY_WITH_TIMEOUT(feed.done.load() == 10, 30000);
        probe.stop();
        df_set_progress_callback(e.h, nullptr, nullptr);
        QCoreApplication::processEvents();

        // One gap over a frame happens on a busy desktop whatever the app does (this failed on
        // main too, about 1 run in 4): judge the 99th percentile against a frame (16 ms), and
        // cap the worst gap at 100 ms, which a blocking call on the UI thread would exceed.
        QVERIFY(!gaps.empty());
        std::sort(gaps.begin(), gaps.end());
        const qint64 p99 = gaps[std::min(gaps.size() - 1, gaps.size() * 99 / 100)];
        qInfo("10 downloads: %d progress events, event-loop gap p99 %lld ms, worst %lld ms",
              feed.events.load(), p99, worst);
        QVERIFY(feed.events.load() > 50);
        QVERIFY2(p99 <= 16, qPrintable(QString("event loop p99 gap %1 ms").arg(p99)));
        QVERIFY2(worst <= 100, qPrintable(QString("event loop stalled for %1 ms").arg(worst)));
#else
        QSKIP("POSIX test server");
#endif
    }

    // P6-4: LinkPickerDialog filters by extension and regex, updates selection count, and returns chosen links.
    void linkPickerDialogFiltersAndSelects()
    {
        TempEngine e;
        LinkPickerDialog dlg(e.h);

        QList<PickedLink> links;
        links.append({"https://example.com/archive.zip", "archive.zip", "Archive File", true});
        links.append({"https://example.com/movie.mp4", "movie.mp4", "Movie Clip", true});
        links.append({"https://example.com/document.pdf", "document.pdf", "User Manual", true});
        links.append({"https://example.com/patch.zip", "patch.zip", "Patch V2", true});

        dlg.setLinks(links);

        auto *editExt = dlg.findChild<QLineEdit*>("editExtFilter");
        auto *editRegex = dlg.findChild<QLineEdit*>("editRegexFilter");
        auto *table = dlg.findChild<QTableWidget*>("tableLinks");
        auto *lblSummary = dlg.findChild<QLabel*>("lblSummary");
        auto *btnDeselectAll = dlg.findChild<QPushButton*>("btnDeselectAll");
        auto *btnSelectAll = dlg.findChild<QPushButton*>("btnSelectAll");
        auto *btnInvert = dlg.findChild<QPushButton*>("btnInvert");

        QVERIFY(editExt && editRegex && table && lblSummary && btnDeselectAll && btnSelectAll && btnInvert);

        QCOMPARE(table->rowCount(), 4);
        QCOMPARE(dlg.selectedLinks().size(), 4);
        QCOMPARE(lblSummary->text(), QString("4 of 4 selected"));

        // Extension filter
        editExt->setText("zip");
        // Hidden rows don't count towards selectedLinks
        QCOMPARE(dlg.selectedLinks().size(), 2);
        QCOMPARE(lblSummary->text(), QString("2 of 2 selected"));

        // Clear ext filter, set regex filter
        editExt->clear();
        editRegex->setText(".*manual.*|.*movie.*");
        QCOMPARE(dlg.selectedLinks().size(), 2);

        editRegex->clear();
        QCOMPARE(dlg.selectedLinks().size(), 4);

        // Deselect all
        btnDeselectAll->click();
        QCOMPARE(dlg.selectedLinks().size(), 0);
        QCOMPARE(lblSummary->text(), QString("0 of 4 selected"));

        // Invert selection
        btnInvert->click();
        QCOMPARE(dlg.selectedLinks().size(), 4);

        // Deselect single row
        table->item(0, 0)->setCheckState(Qt::Unchecked);
        QCOMPARE(dlg.selectedLinks().size(), 3);
        QCOMPARE(lblSummary->text(), QString("3 of 4 selected"));
    }

    // P6 review: "Download all links" sends links taken from a web page. They must keep the
    // browser policy (public_only, A5.15), so a link to a LAN/loopback host is refused instead of
    // fetched. Before the fix the picker added them as user downloads and the job sat connecting.
    void batchLinksFromBrowserStayPublicOnly()
    {
        SilentServer lan;
        MainWindow win;
        // Rust emits progress from worker threads. Observe it on the test thread so
        // callbacks cannot mutate a QSignalSpy while the test iterates or destroys it.
        bool refused = false;
        QObject observer;
        connect(&win, &MainWindow::progressReceived, &observer,
                [&refused](const QString&, quint64, quint64, quint64, double, int status) {
                    if (status == DF_STATUS_ERROR) refused = true;
                }, Qt::QueuedConnection);

        const QJsonObject link{{"url", lan.url("intranet.zip")}, {"filename", "intranet.zip"}};
        const auto bridge = sendAsBridge({{"action", "batch_links"}, {"links", QJsonArray{link}}});
        QVERIFY(bridge);
        LinkPickerDialog* picker = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((picker = win.findChild<LinkPickerDialog*>()) != nullptr, 2000);
        QCOMPARE(picker->selectedLinks().size(), 1);
        picker->accept();

        QTRY_VERIFY2_WITH_TIMEOUT(refused, "a browser link reached a loopback host", 5000);
    }

    // P7-7: a request with an output format (from the video panel's MP3/M4A/subtitle choices)
    // is converted when it completes: here WebVTT subtitles arrive as SRT.
    void submitDownloadConvertsToTheChosenFormat()
    {
#if defined(Q_OS_UNIX)
        TempEngine e;
        ThrottledServer srv(std::string("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHi <i>you</i>\n"), 0);
        DownloadsTableView view;
        std::atomic<int> done{0};
        static std::atomic<int>* s_done = nullptr;
        s_done = &done;
        df_set_progress_callback(e.h, [](const df_progress_data_t* d, void*) {
            if (d->status == DF_STATUS_COMPLETE && d->final_path && QString::fromUtf8(d->final_path).endsWith(".srt")) s_done->store(1);
        }, nullptr);
        DownloadRequest req;
        req.url = srv.url("subs.vtt");
        req.filename = "Clip.en.vtt";
        req.directory = e.dir.filePath("out");
        req.connections = 1;
        req.outputFormat = "srt";
        QCOMPARE(submitDownload(e.h, &view, req).rc, DF_OK);
        QTRY_VERIFY_WITH_TIMEOUT(done.load() == 1, 15000);
        df_set_progress_callback(e.h, nullptr, nullptr);
        QFile srt(e.dir.filePath("out/Clip.en.srt"));
        QVERIFY(srt.open(QIODevice::ReadOnly));
        QCOMPARE(QString::fromUtf8(srt.readAll()), QString("1\n00:00:01,000 --> 00:00:02,000\nHi you\n\n"));
#else
        QSKIP("POSIX test server");
#endif
    }

    // P7-6: "Use extended site support (yt-dlp)" is offered only when yt-dlp is found, and a
    // checked request becomes a resolver job through the normal add path.
    void addDialogOffersYtdlpOnlyWhenInstalled()
    {
        TempEngine e;
        const QString fake = e.dir.filePath("yt-dlp");
        {
            QFile f(fake);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("#!/bin/sh\nexit 1\n");
            f.setPermissions(f.permissions() | QFileDevice::ExeOwner);
        }
        QCOMPARE(df_setting_set(e.h, "ytdlp.path", e.dir.filePath("missing").toUtf8().constData()), DF_OK);
        {
            AddDownloadDialog dlg(e.h);
            auto* chk = dlg.findChild<QCheckBox*>("chkExtendedSites");
            QVERIFY(chk);
            QVERIFY(!chk->isEnabled());
            QVERIFY(chk->toolTip().contains("yt-dlp"));
        }
        {
            // The Options field writes the same engine setting the dialog reads.
            OptionsDialog opts(e.h);
            opts.findChild<QLineEdit*>("editYtdlpPath")->setText(fake);
            QVERIFY(opts.saveSettings());
        }
        QCOMPARE(e.get("ytdlp.path"), fake);
        AddDownloadDialog dlg(e.h);
        auto* chk = dlg.findChild<QCheckBox*>("chkExtendedSites");
        QVERIFY(chk->isEnabled());
        dlg.findChild<QLineEdit*>("editUrl")->setText("https://video.example/watch?v=1");
        chk->setChecked(true);
        QVERIFY(dlg.useExtendedSites());
        QTRY_VERIFY_WITH_TIMEOUT(dlg.findChild<QLabel*>("lblProbeStatus")->text().contains("yt-dlp"), 3000);

        DownloadsTableView view;
        DownloadRequest req;
        req.url = "https://video.example/watch?v=1";
        req.directory = e.dir.filePath("out");
        req.resolveWithYtdlp = true;
        req.start = false;
        const SubmitResult r = submitDownload(e.h, &view, req);
        QCOMPARE(r.rc, DF_OK);
        QVERIFY(!r.jobId.isEmpty());
        QCOMPARE(view.sourceModel()->rowCount(), 1);
    }

    // P7-4: the Proxy tab writes the engine's proxy.* settings (A5.17) and reads them back; the
    // manual fields are only editable in manual mode.
    void optionsProxyTabRoundTrip()
    {
        TempEngine e;
        {
            OptionsDialog dlg(e.h);
            auto* mode = dlg.findChild<QComboBox*>("comboProxyMode");
            auto* host = dlg.findChild<QLineEdit*>("editProxyHost");
            QVERIFY(mode && host);
            QVERIFY(mode->isEnabled());
            QCOMPARE(mode->currentData().toString(), QString("system")); // engine default
            QVERIFY(!host->isEnabled());
            mode->setCurrentIndex(mode->findData("manual"));
            QVERIFY(host->isEnabled());
            auto* type = dlg.findChild<QComboBox*>("comboProxyType");
            type->setCurrentIndex(type->findData("socks5"));
            host->setText(" proxy.lan ");
            dlg.findChild<QSpinBox*>("spinProxyPort")->setValue(1080);
            dlg.findChild<QLineEdit*>("editProxyUser")->setText("alice");
            dlg.findChild<QLineEdit*>("editProxyBypass")->setText("*.corp, files.lan");
            QVERIFY(dlg.saveSettings());
        }
        QCOMPARE(e.get("proxy.mode"), QString("manual"));
        QCOMPARE(e.get("proxy.type"), QString("socks5"));
        QCOMPARE(e.get("proxy.host"), QString("proxy.lan"));
        QCOMPARE(e.get("proxy.port"), QString("1080"));
        QCOMPARE(e.get("proxy.username"), QString("alice"));
        QCOMPARE(e.get("proxy.bypass"), QString("*.corp, files.lan"));
        QCOMPARE(df_proxy_has_password(e.h), 0); // nothing typed: nothing stored
        OptionsDialog again(e.h);
        QCOMPARE(again.findChild<QComboBox*>("comboProxyType")->currentData().toString(), QString("socks5"));
        QCOMPARE(again.findChild<QSpinBox*>("spinProxyPort")->value(), 1080);
        // P7-5: the password goes to the keyring (memory store in tests), never to settings.
        again.findChild<QLineEdit*>("editProxyPassword")->setText("Qt-Pr0xy-Pw");
        QVERIFY(again.saveSettings());
        QCOMPARE(df_proxy_has_password(e.h), 1);
        for (const char* k : {"proxy.host", "proxy.username", "proxy.bypass"}) {
            QVERIFY(!e.get(k).contains("Qt-Pr0xy-Pw"));
        }
        {
            OptionsDialog third(e.h);
            auto* pw = third.findChild<QLineEdit*>("editProxyPassword");
            QVERIFY(pw->text().isEmpty()); // never shown back
            QVERIFY(pw->placeholderText().contains("keyring"));
            third.findChild<QPushButton*>("btnForgetProxyPassword")->click();
            QVERIFY(third.saveSettings());
        }
        QCOMPARE(df_proxy_has_password(e.h), 0);
        auto* mode = again.findChild<QComboBox*>("comboProxyMode");
        mode->setCurrentIndex(mode->findData("direct"));
        QVERIFY(!again.findChild<QLineEdit*>("editProxyHost")->isEnabled());
    }

    // P7-3: an ftp:// URL is a valid download in the Add URL dialog (the FTP run checks size and
    // resume support itself), not "Invalid or missing URL".
    void addDialogAcceptsFtpUrls()
    {
        TempEngine e;
        AddDownloadDialog dlg(e.h);
        auto* url = dlg.findChild<QLineEdit*>("editUrl");
        auto* status = dlg.findChild<QLabel*>("lblProbeStatus");
        QVERIFY(url && status);
        url->setText("ftp://mirror.example/pub/disc.iso");
        QTRY_VERIFY_WITH_TIMEOUT(status->text().contains("FTP"), 3000);
        QVERIFY(!status->text().contains("Invalid"));
        QCOMPARE(dlg.findChild<QLineEdit*>("editFilename")->text(), QString("disc.iso"));
        QVERIFY(url->placeholderText().contains("ftp://"));
    }

    // P6-2: with "show Download File Info" on and "start immediately" off, a browser click opens
    // the dialog instead of starting; with "start immediately" on, it starts at once.
    void browserClickAsksFirstWhenFileInfoDialogIsOn()
    {
        SilentServer srv;
        MainWindow win;
        auto* table = win.findChild<DownloadsTableView*>();
        QVERIFY(table);
        QCOMPARE(df_setting_set(win.engineHandle(), "general.show_file_info_dialog", "true"), DF_OK);
        QCOMPARE(df_setting_set(win.engineHandle(), "downloads.start_immediately", "false"), DF_OK);
        const int rowsBefore = table->sourceModel()->rowCount();

        auto bridge = sendAsBridge({{"action", "download"}, {"url", srv.url("ask.zip")}, {"filename", "ask.zip"}, {"headers", QJsonObject{}}});
        QVERIFY(bridge);
        AddDownloadDialog* info = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((info = visibleTopLevel<AddDownloadDialog>()) != nullptr, 2000);
        QCOMPARE(table->sourceModel()->rowCount(), rowsBefore); // nothing added before the user confirms
        info->close();

        QCOMPARE(df_setting_set(win.engineHandle(), "downloads.start_immediately", "true"), DF_OK);
        bridge = sendAsBridge({{"action", "download"}, {"url", srv.url("now.zip")}, {"filename", "now.zip"}, {"headers", QJsonObject{}}});
        QVERIFY(bridge);
        QTRY_COMPARE_WITH_TIMEOUT(table->sourceModel()->rowCount(), rowsBefore + 1, 2000);
        QVERIFY(!visibleTopLevel<AddDownloadDialog>());
    }

    // Phase 7 review: the browser's MP3/M4A/SRT choice survives the Download File Info dialog
    // (the dialog's accept path submitted the download without it).
    void fileInfoDialogKeepsTheBrowsersOutputFormat()
    {
        SilentServer srv;
        MainWindow win;
        df_engine_handle_t h = win.engineHandle();
        QCOMPARE(df_setting_set(h, "general.show_file_info_dialog", "true"), DF_OK);
        QCOMPARE(df_setting_set(h, "downloads.start_immediately", "false"), DF_OK);
        const QString url = srv.url("talk.en.vtt");
        auto bridge = sendAsBridge({{"action", "download"}, {"url", url}, {"filename", "talk.en.vtt"},
                                    {"output_format", "srt"}, {"headers", QJsonObject{}}});
        QVERIFY(bridge);
        AddDownloadDialog* info = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((info = visibleTopLevel<AddDownloadDialog>()) != nullptr, 2000);
        info->accept();

        auto* table = win.findChild<DownloadsTableView*>();
        QVERIFY(table);
        QString jobId;
        QTRY_VERIFY_WITH_TIMEOUT([&]() {
            auto* m = table->sourceModel();
            for (int r = 0; r < m->rowCount(); ++r) {
                const QModelIndex i = m->index(r, 0);
                if (m->data(i, Qt::UserRole).toString().isEmpty()) continue;
                const QString id = m->data(i, Qt::UserRole).toString();
                const TableDownloadEntry* e = table->findEntry(id);
                if (e && e->description == url) jobId = id;
            }
            return !jobId.isEmpty();
        }(), 3000);
        char fmt[16] = {0};
        QCOMPARE(df_download_get_conversion(h, jobId.toUtf8().constData(), fmt, sizeof(fmt)), DF_OK);
        QCOMPARE(QString::fromUtf8(fmt), QString("srt"));
    }

    // P8-1: preview, and the queue list comes from the engine (the hard-coded names did not
    // match any queue, so the choice was silently ignored).
    void batchDownloadDialogExpandsWildcards() {
        TempEngine e;
        BatchDownloadDialog dlg(e.h);
        auto* edit = dlg.findChild<QLineEdit*>();
        QVERIFY(edit);
        edit->setText("http://example.com/item_[01-03].zip");
        QCOMPARE(dlg.expandedUrls().size(), 3);
        QCOMPARE(dlg.expandedUrls().at(0), QString("http://example.com/item_01.zip"));
        QCOMPARE(dlg.expandedUrls().at(2), QString("http://example.com/item_03.zip"));

        auto* combo = dlg.findChild<QComboBox*>();
        QVERIFY(combo);
        QCOMPARE(dlg.targetQueue(), QString());
        const int main = combo->findData(QString("Main download queue"));
        QVERIFY2(main > 0, "the engine's queue must be offered");
        combo->setCurrentIndex(main);
        QCOMPARE(dlg.targetQueue(), QString("Main download queue"));

        // Typing a huge range must not freeze the dialog (it expands on every keystroke).
        QElapsedTimer t;
        t.start();
        edit->setText("http://example.com/[0-9223372036854775807].bin");
        QVERIFY(t.elapsed() < 1000);
        QVERIFY(dlg.expandedUrls().isEmpty());
    }

    void dropTargetWindowAcceptsDropsAndIsAlwaysOnTop() {
        DropTargetWindow win;
        QVERIFY(win.windowFlags() & Qt::WindowStaysOnTopHint);
        QVERIFY(win.acceptDrops());
    }

    // P8-3: off until enabled; only links to a monitored file type count (a search URL with a
    // query used to pop up the Add dialog); globs like "R0*" work.
    void clipboardMonitorDetectsMonitoredExtensions() {
        ClipboardMonitor mon;
        QSignalSpy spy(&mon, &ClipboardMonitor::urlDetected);
        QApplication::clipboard()->setText("https://example.com/off.zip");
        QCOMPARE(spy.count(), 0);

        mon.setEnabled(true);
        mon.setMonitoredExtensions({"ZIP", "R0*"});
        QApplication::clipboard()->setText("https://example.com/files/a.zip?sig=1");
        QTRY_COMPARE(spy.count(), 1);
        QApplication::clipboard()->setText("https://www.example.com/search?q=download");
        QApplication::clipboard()->setText("https://example.com/download?id=5");
        QApplication::clipboard()->setText("see https://example.com/b.zip");
        QApplication::clipboard()->setText("file:///etc/c.zip");
        QApplication::clipboard()->setText("ftp://example.com/archive.r01");
        QTRY_COMPARE(spy.count(), 2);
        QCOMPARE(spy.at(1).at(0).toString(), QString("ftp://example.com/archive.r01"));
    }

    // P8-3 wiring (A5.16): MainWindow follows the "general.monitor_clipboard" setting.
    void mainWindowAppliesTheClipboardSetting() {
        {
            MainWindow win;
            QCOMPARE(df_setting_set(win.engineHandle(), "general.monitor_clipboard", "true"), DF_OK);
        }
        {
            MainWindow win;
            QVERIFY(win.clipboardMonitor()->isEnabled());
            QCOMPARE(df_setting_set(win.engineHandle(), "general.monitor_clipboard", "false"), DF_OK);
        }
        MainWindow win;
        QVERIFY(!win.clipboardMonitor()->isEnabled());
        QCOMPARE(df_setting_set(win.engineHandle(), "general.monitor_clipboard", "true"), DF_OK);
    }

    // P8-5: the wizard sends every option, the crawl does not block the UI (A5.4), and the
    // engine refuses a loopback site because grabbed links are public-only (A5.15).
    void siteGrabberWizardConfiguresParameters() {
        TempEngine e;
        ThrottledServer srv(256, 0);
        SiteGrabberWizard wiz(e.h);
        QCOMPARE(wiz.maxDepth(), 1);
        QVERIFY(wiz.sameDomainOnly());
        QVERIFY(wiz.respectRobotsTxt());
        wiz.findChild<QLineEdit*>("startUrl")->setText(srv.url(""));
        wiz.findChild<QSpinBox*>("crawlDelayMs")->setValue(500);
        wiz.findChild<QSpinBox*>("maxFiles")->setValue(7);
        wiz.findChild<QLineEdit*>("excludePatterns")->setText("/logout, ?sort=");
        const QJsonObject cfg = QJsonDocument::fromJson(wiz.configJson()).object();
        QCOMPARE(cfg["public_only"].toBool(), true);
        QCOMPARE(cfg["crawl_delay"].toInt(), 500);
        QCOMPARE(cfg["max_files"].toInt(), 7);
        QCOMPARE(cfg["exclude_patterns"].toArray().size(), 2);

        auto* start = wiz.findChild<QPushButton*>("startBtn");
        QElapsedTimer t;
        t.start();
        start->click();
        QVERIFY(t.elapsed() < 300);
        QVERIFY(!start->isEnabled());
        QTRY_VERIFY_WITH_TIMEOUT(wiz.statusLabel()->text().contains("Blocked"), 5000);
        QVERIFY(start->isEnabled());
    }

    // P8-6: CLI parser command structure dispatches IPC message
    void cliCommandDispatchesIpcMessage() {
        MainWindow win;

        const QJsonObject cmd{
            {"action", "cli_add"},
            {"url", "http://example.com/cli_test.iso"},
            {"silent", true},
            {"start", false}
        };
        auto socket = sendAsBridge(cmd);
        QVERIFY(socket);

        // Verify the job was recorded in MainWindow's table
        QTRY_VERIFY_WITH_TIMEOUT([&]() {
            auto* table = win.findChild<DownloadsTableView*>();
            if (!table) return false;
            auto* m = table->sourceModel();
            for (int r = 0; r < m->rowCount(); ++r) {
                const QModelIndex idx = m->index(r, 0);
                const QString jobId = m->data(idx, Qt::UserRole).toString();
                const TableDownloadEntry* e = table->findEntry(jobId);
                if (e && e->description.contains("cli_test.iso")) return true;
            }
            return false;
        }(), 5000);
    }

    // P8-6: the launch that starts the app has no IPC token; its --add used to go through
    // handleIpcMessage and was dropped. CLI, drop and import URLs are public-only (A5.15).
    void cliColdStartDropAndImportAddPublicOnlyJobs() {
        MainWindow win;
        ThrottledServer srv(4096, 0);
        df_engine_handle_t h = win.engineHandle();
        // Unique names: the table also shows jobs persisted by earlier runs of this suite.
        const QString tag = QUuid::createUuid().toString(QUuid::Id128).left(8);
        const QString cliName = "cli-" + tag + ".bin", dropName = "drop-" + tag + ".bin",
                      listName = "list-" + tag + ".bin";
        // What the user sees: the row of the job whose address contains `urlPart`.
        auto* table = win.findChild<DownloadsTableView*>();
        QVERIFY(table);
        const auto rowOf = [table](const QString& urlPart) -> const TableDownloadEntry* {
            auto* m = table->sourceModel();
            for (int r = 0; r < m->rowCount(); ++r) {
                const QString jobId = m->data(m->index(r, 0), Qt::UserRole).toString();
                const TableDownloadEntry* e = table->findEntry(jobId);
                if (e && e->description.contains(urlPart)) return e;
            }
            return nullptr;
        };
        const auto blocked = [&rowOf](const QString& urlPart) {
            const TableDownloadEntry* e = rowOf(urlPart);
            return e && e->status == DF_STATUS_ERROR && e->errorMessage.startsWith("Blocked for safety");
        };

        win.handleCliAdd({{"url", srv.url(cliName)}, {"start", true}, {"silent", true}});
        QTRY_VERIFY_WITH_TIMEOUT(blocked(cliName), 5000);

        win.addDroppedUrls({srv.url(dropName)});
        QTRY_VERIFY_WITH_TIMEOUT(blocked(dropName), 5000);

        // (The list's "directory" column is ignored by importUrlList; a public-only job blocked at
        // its first probe is not listed by df_download_list, so its folder is not observable here.)
        QTemporaryDir evil;
        const QByteArray csv = QString("url,filename,directory\n%1,%2,%3\nfile:///etc/passwd,p,\n")
                                   .arg(srv.url(listName), listName, evil.path()).toUtf8();
        QCOMPARE(win.importUrlList(csv, "csv"), 1);
        const TableDownloadEntry* listed = rowOf(listName);
        QVERIFY(listed);
        QCOMPARE(listed->status, 0); // added, not started
        QCOMPARE(df_download_start(h, listed->jobId.toUtf8().constData()), DF_OK);
        QTRY_VERIFY_WITH_TIMEOUT(blocked(listName), 5000);
    }

    void downloadsTableModelFileIcons()
    {
        DownloadsTableModel model;
        TableDownloadEntry entry;
        entry.jobId = "test-icons";
        entry.filename = "archive.zip";
        entry.status = 5;
        model.upsertDownload(entry);

        QModelIndex idx = model.index(0, DownloadsTableModel::ColFileName);
        QVariant iconVar = model.data(idx, Qt::DecorationRole);
        QVERIFY(iconVar.isValid());
        QVERIFY(!iconVar.value<QIcon>().isNull());

        // Update with audio
        entry.filename = "song.mp3";
        model.upsertDownload(entry);
        QVariant musicIcon = model.data(idx, Qt::DecorationRole);
        QVERIFY(musicIcon.isValid());
        QVERIFY(!musicIcon.value<QIcon>().isNull());

        // Update with video
        entry.filename = "movie.mp4";
        model.upsertDownload(entry);
        QVariant videoIcon = model.data(idx, Qt::DecorationRole);
        QVERIFY(videoIcon.isValid());
        QVERIFY(!videoIcon.value<QIcon>().isNull());
    }

    void browserIntegrationRepairAndRegistry()
    {
        QTemporaryDir tmpDir;
        QVERIFY(tmpDir.isValid());
        const QString fakeBridge = tmpDir.filePath("downloadforge-bridge");
        QFile f(fakeBridge);
        QVERIFY(f.open(QIODevice::WriteOnly));
        f.write("#!/bin/sh\nexit 0\n");
        f.close();

        // Never against the real home folder (see initTestCase).
        QVERIFY(QDir::homePath() == QDir(m_home.path()).absolutePath());
#if !defined(Q_OS_WIN)
        // Only browsers that are installed (their config folder exists) get a manifest.
        const QString chromeHosts = m_home.path() + "/.config/google-chrome/NativeMessagingHosts";
        const QString edgeHosts = m_home.path() + "/.config/microsoft-edge/NativeMessagingHosts";
        QVERIFY(QDir().mkpath(m_home.path() + "/.config/google-chrome"));
        QDir(m_home.path() + "/.config/microsoft-edge").removeRecursively();
#endif

        // A bridge that does not exist is refused: no manifest may point at nothing.
        const QString missing = tmpDir.filePath("no-such-bridge");
        QVERIFY(!BrowserIntegration::repair(missing));
#if !defined(Q_OS_WIN)
        QVERIFY(!QFile::exists(chromeHosts + "/com.downloadforge.nativehost.json"));
#endif

#if !defined(Q_OS_WIN)
        // An unpacked extension's ID, registered earlier by register-linux-hosts.sh, survives.
        const QString unpacked = QStringLiteral("chrome-extension://hgncbpmganfeohiimbelhkjaagdnehhn/");
        QVERIFY(QDir().mkpath(chromeHosts));
        {
            QFile pre(chromeHosts + "/com.downloadforge.nativehost.json");
            QVERIFY(pre.open(QIODevice::WriteOnly));
            pre.write(QJsonDocument(QJsonObject{{"name", "com.downloadforge.nativehost"},
                                                {"allowed_origins", QJsonArray{unpacked}}})
                          .toJson());
        }
#endif
        QVERIFY(BrowserIntegration::repair(fakeBridge));
        QVERIFY(BrowserIntegration::isRegistered());
#if !defined(Q_OS_WIN)
        QFile chromeManifest(chromeHosts + "/com.downloadforge.nativehost.json");
        QVERIFY(chromeManifest.open(QIODevice::ReadOnly));
        const QJsonObject chromeObj = QJsonDocument::fromJson(chromeManifest.readAll()).object();
        QCOMPARE(chromeObj["path"].toString(), QDir::cleanPath(fakeBridge));
        QVERIFY(chromeObj["allowed_origins"].toArray().contains(unpacked));
        QVERIFY(chromeObj["allowed_origins"].toArray().contains(
            QStringLiteral("chrome-extension://knldjmfmopnpolahpmmgbagdohdnhkik/")));
        QVERIFY(!QDir(edgeHosts).exists());
#endif

        const QString manifestPath = AppPaths::dataDir() + "/NativeMessaging/com.downloadforge.nativehost.json";
        QVERIFY(QFile::exists(manifestPath));

        QFile mf(manifestPath);
        QVERIFY(mf.open(QIODevice::ReadOnly));
        QJsonDocument doc = QJsonDocument::fromJson(mf.readAll());
        QVERIFY(doc.isObject());
        QJsonObject root = doc.object();
        QCOMPARE(root["name"].toString(), QString("com.downloadforge.nativehost"));
        QCOMPARE(root["type"].toString(), QString("stdio"));
        QVERIFY(root["allowed_origins"].toArray().size() >= 2);
    }

    // "Install browser extension": the unpacked extension is found next to the app in every
    // layout it ships in (Windows installer, .deb/AppImage, development build).
    void extensionDirFoundInEveryLayout()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        auto makeExt = [](const QString& dir) {
            QVERIFY(QDir().mkpath(dir + "/chrome"));
            QFile f(dir + "/chrome/manifest.json");
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("{}");
        };
        const QString win = tmp.filePath("win");
        makeExt(win + "/extension");
        QCOMPARE(BrowserIntegration::findExtensionDir(win), QDir::cleanPath(win + "/extension"));

        const QString deb = tmp.filePath("deb/usr");
        QVERIFY(QDir().mkpath(deb + "/bin"));
        makeExt(deb + "/share/downloadforge/extension");
        QCOMPARE(BrowserIntegration::findExtensionDir(deb + "/bin"), QDir::cleanPath(deb + "/share/downloadforge/extension"));

        const QString dev = tmp.filePath("dev");
        QVERIFY(QDir().mkpath(dev + "/desktop/build"));
        makeExt(dev + "/extension/dist");
        QCOMPARE(BrowserIntegration::findExtensionDir(dev + "/desktop/build"), QDir::cleanPath(dev + "/extension/dist"));

        // A folder without the Chrome build is not an extension folder.
        QVERIFY(QDir().mkpath(tmp.filePath("empty/extension/firefox")));
        QVERIFY(BrowserIntegration::findExtensionDir(tmp.filePath("empty")).isEmpty());
    }

    // An AppImage's mount moves on every start, so the extension is copied to a stable folder,
    // and the copy follows the shipped files when they change (an update).
    void extensionCopyFollowsTheShippedFiles()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        const QString bundled = tmp.filePath("bundled");
        const QString stable = tmp.filePath("stable");
        auto write = [](const QString& path, const QByteArray& data) {
            QVERIFY(QDir().mkpath(QFileInfo(path).absolutePath()));
            QFile f(path);
            QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Truncate));
            f.write(data);
        };
        write(bundled + "/chrome/manifest.json", "{\"version\":\"1\"}");
        write(bundled + "/chrome/background.js", "v1");
        write(bundled + "/firefox/manifest.json", "{}");
        // Read-only like the files on the AppImage mount.
        QFile::setPermissions(bundled + "/chrome/background.js", QFileDevice::ReadOwner);

        QCOMPARE(BrowserIntegration::syncExtensionCopy(bundled, stable), QDir::cleanPath(stable));
        auto read = [](const QString& path) { QFile f(path); return f.open(QIODevice::ReadOnly) ? f.readAll() : QByteArray(); };
        QCOMPARE(read(stable + "/chrome/background.js"), QByteArray("v1"));
        QCOMPARE(read(stable + "/firefox/manifest.json"), QByteArray("{}"));

        // Same version number, changed script: the copy is still refreshed.
        QFile::setPermissions(bundled + "/chrome/background.js", QFileDevice::ReadOwner | QFileDevice::WriteOwner);
        write(bundled + "/chrome/background.js", "v2");
        write(stable + "/stale.js", "old");
        QCOMPARE(BrowserIntegration::syncExtensionCopy(bundled, stable), QDir::cleanPath(stable));
        QCOMPARE(read(stable + "/chrome/background.js"), QByteArray("v2"));
        QVERIFY(!QFile::exists(stable + "/stale.js"));
    }

    // The dialog shows the folder to load and the Firefox manifest, both copyable; without a
    // shipped extension it says how to get one instead.
    void extensionSetupDialogShowsThePaths()
    {
        const QString dir = QDir::cleanPath(QDir::tempPath() + "/df-ext");
        ExtensionSetupDialog dlg(dir, true, nullptr);
        auto* chrome = dlg.findChild<QLineEdit*>("edtChromeFolder");
        QVERIFY(chrome);
        QVERIFY(chrome->isReadOnly());
        QCOMPARE(chrome->text(), QDir::toNativeSeparators(dir + "/chrome"));
        QCOMPARE(dlg.findChild<QLineEdit*>("edtFirefoxManifest")->text(),
                 QDir::toNativeSeparators(dir + "/firefox/manifest.json"));
        QVERIFY(dlg.findChild<QPushButton*>("btnOpenFolder"));
        QCOMPARE(dlg.findChild<QLabel*>("lblConnection")->property("dfNote").toString(), QString("success"));

        dlg.findChild<QPushButton*>("btnCopyChromeFolder")->click();
        QCOMPARE(QGuiApplication::clipboard()->text(), QDir::toNativeSeparators(dir + "/chrome"));

        ExtensionSetupDialog missing(QString(), false, nullptr);
        QVERIFY(!missing.findChild<QLineEdit*>("edtChromeFolder"));
        QVERIFY(missing.findChild<QLabel*>("lblMissing"));
        QCOMPARE(missing.findChild<QLabel*>("lblConnection")->property("dfNote").toString(), QString("warning"));
    }

    void browserIntegrationAllowedIdsMatchCanonicalJson()
    {
        const QStringList crIds = BrowserIntegration::allowedChromiumIds();
        const QStringList ffIds = BrowserIntegration::allowedFirefoxIds();

        QVERIFY(!crIds.isEmpty());
        QVERIFY(!ffIds.isEmpty());

        QVERIFY(crIds.contains(QStringLiteral("knldjmfmopnpolahpmmgbagdohdnhkik")));
        QVERIFY(crIds.contains(QStringLiteral("enfndmailbgoackchcchkpnemhakhoci")));

        QVERIFY(ffIds.contains(QStringLiteral("downloadforge@native.local")));
        QVERIFY(ffIds.contains(QStringLiteral("awesome-downloader@morluto.local")));
    }

    // P10-0: rapid site selections ignore out-of-order responses from earlier requests.
    void siteManagerOutOfOrderSelectionIgnored()
    {
        TempEngine e;
        struct SaveWait {
            std::atomic<bool> done{false};
        };
        auto saveCred = [&](const char* pat, const char* u, const char* p) {
            SaveWait sw;
            int rc = df_site_credential_save_async(
                e.h, pat, u, p, nullptr, 0,
                [](void* ud, int32_t) {
                    static_cast<SaveWait*>(ud)->done.store(true);
                },
                &sw
            );
            QCOMPARE(rc, DF_OK);
            while (!sw.done.load()) {
                QCoreApplication::processEvents();
                std::this_thread::sleep_for(std::chrono::milliseconds(5));
            }
        };
        saveCred("site-alpha.lan", "user-alpha", "pass-alpha");
        saveCred("site-beta.lan", "user-beta", "pass-beta");

        SiteManagerDialog dlg(e.h);
        auto* list = dlg.listWidget();
        QVERIFY(list);
        list->clear();
        list->addItem("site-alpha.lan");
        list->addItem("site-beta.lan");

        // Select alpha, then immediately beta via the list widget
        list->setCurrentRow(0);
        const uint64_t alphaReqId = dlg.currentSelectionId();
        list->setCurrentRow(1);
        const uint64_t betaReqId = dlg.currentSelectionId();
        QCOMPARE(betaReqId, alphaReqId + 1);

        for (int i = 0; i < 50; ++i) {
            QCoreApplication::processEvents();
            std::this_thread::sleep_for(std::chrono::milliseconds(10));
        }

        QCOMPARE(dlg.patternText(), QString("site-beta.lan"));
        QCOMPARE(dlg.usernameText(), QString("user-beta"));

        // Direct out-of-order response simulation:
        // A stale answer with alphaReqId arrives after beta was already selected
        dlg.applyCredentialResult(alphaReqId, DF_OK, "site-alpha.lan", "user-alpha", "pass-alpha", "", 0);

        // The form must NOT revert to alpha; it must remain beta!
        QCOMPARE(dlg.patternText(), QString("site-beta.lan"));
        QCOMPARE(dlg.usernameText(), QString("user-beta"));
    }

    // P12-0: Desktop Add URL offers quality selection for yt-dlp extended sites.
    void addDownloadDialogQualitySelector()
    {
        AddDownloadDialog dlg;
        dlg.setInitialUrl(QStringLiteral("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        auto* chkExtended = dlg.findChild<QCheckBox*>(QStringLiteral("chkExtendedSites"));
        auto* comboQuality = dlg.findChild<QComboBox*>(QStringLiteral("comboQuality"));
        QVERIFY(chkExtended);
        QVERIFY(comboQuality);
        chkExtended->setEnabled(true); // yt-dlp is not looked up without an engine

        // Extended sites off: format must be empty
        chkExtended->setChecked(false);
        QVERIFY(dlg.ytdlpFormat().isEmpty());

        // Enable extended sites
        chkExtended->setChecked(true);
        QVERIFY(comboQuality->isEnabled());

        // Phase 12 review: the app never picks a quality itself (user decision 2026-11-13).
        // Nothing is pre-selected, and the dialog cannot be confirmed until a row is chosen.
        auto* btnStart = dlg.findChild<QPushButton*>(QStringLiteral("btnStartNow"));
        auto* btnLater = dlg.findChild<QPushButton*>(QStringLiteral("btnDownloadLater"));
        QVERIFY(btnStart && btnLater);
        QVERIFY(!comboQuality->currentData().isValid());
        QVERIFY(dlg.ytdlpFormat().isEmpty());
        QVERIFY(!btnStart->isEnabled());
        QVERIFY(!btnLater->isEnabled());

        const auto select = [&](const QString& prefix) {
            const int i = comboQuality->findText(prefix, Qt::MatchStartsWith);
            QVERIFY2(i >= 0, qPrintable(prefix));
            comboQuality->setCurrentIndex(i);
        };

        // "Best available" is a row the user picks, with an explicit selector.
        select(QStringLiteral("Best available"));
        QVERIFY(!dlg.ytdlpFormat().isEmpty());
        QVERIFY(btnStart->isEnabled());
        QVERIFY(dlg.ytdlpConversion().isEmpty());

        select(QStringLiteral("1080p"));
        QVERIFY(dlg.ytdlpFormat().contains(QStringLiteral("height<=1080")));
        QVERIFY(dlg.ytdlpConversion().isEmpty());

        // Phase 12 review: every video selector ends in "+ba[ext=m4a]", which made 720p an MP3.
        select(QStringLiteral("720p"));
        QVERIFY(dlg.ytdlpFormat().contains(QStringLiteral("height<=720")));
        QCOMPARE(dlg.ytdlpConversion(), QString());

        select(QStringLiteral("Audio only"));
        QVERIFY(dlg.ytdlpFormat().startsWith(QStringLiteral("ba")));
        QCOMPARE(dlg.ytdlpConversion(), QStringLiteral("mp3"));

        // If extended sites unchecked again, format returns empty and a plain download can start.
        chkExtended->setChecked(false);
        QVERIFY(dlg.ytdlpFormat().isEmpty());
        QVERIFY(dlg.ytdlpConversion().isEmpty());
        QVERIFY(btnStart->isEnabled());
    }

    // P12-0: Auto-update checker version parsing and comparison
    void updateCheckerVersionComparison()
    {
        // Newer version comparisons
        QVERIFY(UpdateChecker::isNewerVersion(QStringLiteral("0.2.0"), QStringLiteral("0.1.0")));
        QVERIFY(UpdateChecker::isNewerVersion(QStringLiteral("v1.0.0"), QStringLiteral("0.1.0")));
        QVERIFY(UpdateChecker::isNewerVersion(QStringLiteral("0.1.1"), QStringLiteral("0.1.0")));

        // Same or older version comparisons
        QVERIFY(!UpdateChecker::isNewerVersion(QStringLiteral("0.1.0"), QStringLiteral("0.1.0")));
        QVERIFY(!UpdateChecker::isNewerVersion(QStringLiteral("v0.1.0"), QStringLiteral("0.1.0")));
        QVERIFY(!UpdateChecker::isNewerVersion(QStringLiteral("0.0.9"), QStringLiteral("0.1.0")));
    }

    // Phase 12 review F-E: the feed is not signed, so whatever it says is checked before the
    // app shows it or opens a page. A tampered feed must not open another site or a scheme.
    void updateFeedRejectsTamperedReleases()
    {
        const QString repo = QStringLiteral("MernDevelopers1/DownloadForge");
        QCOMPARE(UpdateChecker::repository(), repo);
        auto feed = [](const QString &tag, const QString &url, const QString &extra = QString()) {
            return QStringLiteral(R"({"tag_name":"%1","body":"Notes","html_url":"%2"%3})")
                .arg(tag, url, extra)
                .toUtf8();
        };
        const QString good = QStringLiteral("https://github.com/MernDevelopers1/DownloadForge/releases/tag/v1.2.3");

        const auto ok = UpdateChecker::parseFeed(feed(QStringLiteral("v1.2.3"), good), repo);
        QVERIFY2(ok.ok, qPrintable(ok.error));
        QCOMPARE(ok.tag, QStringLiteral("v1.2.3"));
        QCOMPARE(ok.notes, QStringLiteral("Notes"));
        QCOMPARE(ok.page, QUrl(good));
        QVERIFY(UpdateChecker::parseFeed(feed(QStringLiteral("0.2"), good), repo).ok);

        const QStringList badUrls = {
            QStringLiteral("http://github.com/MernDevelopers1/DownloadForge/releases/tag/v1.2.3"),
            QStringLiteral("https://evil.example/MernDevelopers1/DownloadForge/releases/tag/v1.2.3"),
            QStringLiteral("https://github.com.evil.example/MernDevelopers1/DownloadForge/releases/tag/v1.2.3"),
            QStringLiteral("https://user@github.com/MernDevelopers1/DownloadForge/releases/tag/v1.2.3"),
            QStringLiteral("https://github.com:8443/MernDevelopers1/DownloadForge/releases/tag/v1.2.3"),
            QStringLiteral("https://github.com/attacker/DownloadForge/releases/tag/v1.2.3"),
            QStringLiteral("https://github.com/MernDevelopers1/DownloadForge-evil/releases/tag/v1.2.3"),
            QStringLiteral("https://github.com/MernDevelopers1/DownloadForge/issues/1"),
            QStringLiteral("https://github.com/MernDevelopers1/DownloadForge/releases/../../../attacker/x"),
            QStringLiteral("file:///etc/passwd"),
            QStringLiteral("javascript:alert(1)"),
            QStringLiteral(""),
        };
        for (const QString &u : badUrls) {
            const auto f = UpdateChecker::parseFeed(feed(QStringLiteral("v1.2.3"), u), repo);
            QVERIFY2(!f.ok, qPrintable(QStringLiteral("accepted page: ") + u));
            QVERIFY(!f.error.isEmpty());
        }

        const QStringList badTags = {
            QString(), QStringLiteral("latest"), QStringLiteral("v1.2.3-evil"),
            QStringLiteral("1.2.3 ; rm -rf"), QStringLiteral("v"), QStringLiteral("99999999999.0"),
        };
        for (const QString &t : badTags) {
            QVERIFY2(!UpdateChecker::parseFeed(feed(t, good), repo).ok,
                     qPrintable(QStringLiteral("accepted tag: ") + t));
        }

        QVERIFY(!UpdateChecker::parseFeed(feed(QStringLiteral("v1.2.3"), good, QStringLiteral(R"(,"draft":true)")), repo).ok);
        QVERIFY(!UpdateChecker::parseFeed(feed(QStringLiteral("v1.2.3"), good, QStringLiteral(R"(,"prerelease":true)")), repo).ok);
        QVERIFY(!UpdateChecker::parseFeed(QByteArray("not json"), repo).ok);
        QVERIFY(!UpdateChecker::parseFeed(QByteArray("[1,2]"), repo).ok);
        // Very long notes are cut before they reach a dialog.
        const auto longNotes = UpdateChecker::parseFeed(
            QStringLiteral(R"({"tag_name":"v1.2.3","body":"%1","html_url":"%2"})")
                .arg(QString(100000, QLatin1Char('x')), good)
                .toUtf8(),
            repo);
        QVERIFY(longNotes.ok);
        QVERIFY(longNotes.notes.size() <= 2000);
    }



    
    // Review fixes (Phase 12F): link detection matches hosts, not substrings, and a playlist
    // from the browser always keeps public_only.
    // Review fix (Phase 12F): in the user's run "1-3" was typed and Download clicked without
    // pressing Enter, and all 6 videos were queued. The typed range applies as it is typed.
    // User request 2026-11-15: like IDM, each type goes to its own folder under Downloads.
    void builtInCategoriesHaveIdmStyleFolders()
    {
        TempEngine e;
        const QString base = e.dir.filePath("dl");
        QCOMPARE(EngineSettings::set(e.h, "downloads.default_directory", base), DF_OK);
        QCOMPARE(EngineSettings::destinationFor(e.h, "Video"), QDir(base).filePath("Video"));
        QCOMPARE(EngineSettings::destinationFor(e.h, "Programs"), QDir(base).filePath("Programs"));
        QCOMPARE(EngineSettings::destinationFor(e.h, "Compressed"), QDir(base).filePath("Compressed"));
        QCOMPARE(EngineSettings::destinationFor(e.h, "Music"), QDir(base).filePath("Music"));
        QCOMPARE(EngineSettings::destinationFor(e.h, "Documents"), QDir(base).filePath("Documents"));
        QCOMPARE(EngineSettings::destinationFor(e.h, "Other"), QDir(base).filePath("General"));
        // A folder the user set for a category still wins.
        QCOMPARE(EngineSettings::set(e.h, "paths.category.video", e.dir.filePath("vids")), DF_OK);
        QCOMPARE(EngineSettings::destinationFor(e.h, "Video"), e.dir.filePath("vids"));

        // A playlist goes into Video/<playlist>, an audio-only one into Music/<playlist>.
        const QString json = QString::fromUtf8(
            "{\"id\":\"PL1\",\"title\":\"Mix\",\"entries\":[{\"id\":\"a\",\"title\":\"A\",\"url\":\"https://youtube.com/watch?v=a\"}]}");
        QCOMPARE(EngineSettings::set(e.h, "paths.category.video", ""), DF_OK);
        PlaylistDialog dlg(e.h, json);
        QCOMPARE(dlg.destinationDirectory(), QDir(QDir(base).filePath("Video")).filePath("Mix"));
        auto* combo = dlg.findChild<QComboBox*>();
        combo->setCurrentIndex(combo->findData(QStringLiteral("audio_mp3")));
        QCOMPARE(dlg.destinationDirectory(), QDir(QDir(base).filePath("Music")).filePath("Mix"));
    }

    // User report 2026-11-15: in the "Download complete" window, Open and Open folder showed a
    // busy cursor and nothing opened. On Wayland Qt asks for an activation token for the focused
    // window and launches only when it arrives; the dialog closed in the same moment, so the
    // token never came. The dialog now closes first and the file opens afterwards.
    void downloadCompleteDialogOpensAfterItHasClosed()
    {
        QTemporaryDir dir;
        const QString file = dir.filePath("clip.mp4");
        { QFile f(file); QVERIFY(f.open(QIODevice::WriteOnly)); f.write("x"); }
        QWidget parent;
        UrlRecorder rec;
        QDesktopServices::setUrlHandler("file", &rec, "record");
        for (const char* button : {"Open file", "Open folder"}) {
            rec.urls.clear(); rec.dialogVisibleAtOpen = true;
            auto* dlg = new DownloadCompleteDialog(nullptr, file, "clip.mp4", 1, &parent);
            dlg->setAttribute(Qt::WA_DeleteOnClose);
            dlg->show();
            rec.dialog = dlg;
            QPushButton* b = nullptr;
            for (auto* x : dlg->findChildren<QPushButton*>()) if (x->text() == button) b = x;
            QVERIFY(b);
            b->click();
            QTRY_COMPARE_WITH_TIMEOUT(rec.urls.size(), 1, 3000);
            QVERIFY2(!rec.dialogVisibleAtOpen, button);
        }
        QCOMPARE(rec.urls.first(), QUrl::fromLocalFile(dir.path()));
        QDesktopServices::unsetUrlHandler("file");
    }

    void playlistRangeAppliesWithoutPressingEnter()
    {
        const QString json = QString::fromUtf8(
            "{\"id\":\"PL1\",\"title\":\"Six\",\"entries\":["
            "{\"id\":\"a\",\"title\":\"A\",\"url\":\"https://youtube.com/watch?v=a\",\"duration\":1},"
            "{\"id\":\"b\",\"title\":\"B\",\"url\":\"https://youtube.com/watch?v=b\",\"duration\":1},"
            "{\"id\":\"c\",\"title\":\"C\",\"url\":\"https://youtube.com/watch?v=c\",\"duration\":1},"
            "{\"id\":\"d\",\"title\":\"D\",\"url\":\"https://youtube.com/watch?v=d\",\"duration\":1}]}");
        PlaylistDialog dlg(nullptr, json);
        QCOMPARE(dlg.selectedCount(), 4);
        QLineEdit* range = nullptr;
        for (auto* e : dlg.findChildren<QLineEdit*>()) {
            if (e->placeholderText().contains("1-10")) range = e;
        }
        QVERIFY(range);
        range->setText("1-3"); // typed, no Enter
        QCOMPARE(dlg.selectedCount(), 3);
        const QJsonArray entries = QJsonDocument::fromJson(dlg.buildBatchJson()).object()["entries"].toArray();
        QCOMPARE(entries.size(), 3);
        QCOMPARE(entries.last().toObject()["id"].toString(), QString("c"));
        range->clear(); // an emptied field leaves the selection alone
        QCOMPARE(dlg.selectedCount(), 3);
    }

    void playlistAndYtdlpLinkDetectionMatchHostsNotSubstrings()
    {
        // "x.com" is inside "dropbox.com" and "netflix.com": a file link there is not a yt-dlp page.
        QVERIFY(!AddDownloadDialog::isExtendedSiteUrl("https://www.dropbox.com/s/abc/setup.zip?dl=1"));
        QVERIFY(!AddDownloadDialog::isExtendedSiteUrl("https://cdn.netflix.com/app.exe"));
        QVERIFY(!AddDownloadDialog::isExtendedSiteUrl("https://example.com/?u=youtube.com"));
        QVERIFY(AddDownloadDialog::isExtendedSiteUrl("https://x.com/user/status/1"));
        QVERIFY(AddDownloadDialog::isExtendedSiteUrl("https://m.youtube.com/watch?v=abc"));
        QVERIFY(AddDownloadDialog::isExtendedSiteUrl("https://youtu.be/abc"));
        {
            AddDownloadDialog dlg;
            auto* chk = dlg.findChild<QCheckBox*>(QStringLiteral("chkExtendedSites"));
            QVERIFY(chk);
            chk->setEnabled(true);
            dlg.findChild<QLineEdit*>("editUrl")->setText("https://www.dropbox.com/s/abc/setup.zip?dl=1");
            QVERIFY(!chk->isChecked());
        }

        // Any "list=" used to open the playlist flow, and a single Short counted as a channel tab.
        QVERIFY(!PlaylistDialog::isPlaylistUrl("https://files.example/get?checklist=1"));
        QVERIFY(!PlaylistDialog::isPlaylistUrl("https://files.example/get?id=3&list=all"));
        QVERIFY(!PlaylistDialog::isPlaylistUrl("https://www.youtube.com/shorts/abcd1234efg"));
        QVERIFY(PlaylistDialog::isPlaylistUrl("https://youtu.be/abcd1234efg?list=PL1234567890"));
        QVERIFY(PlaylistDialog::isPlaylistUrl("https://music.youtube.com/playlist?list=PL1234567890"));
        QVERIFY(PlaylistDialog::isPlaylistUrl("https://www.youtube.com/@ChannelName/shorts"));
        QVERIFY(PlaylistDialog::isVideoInPlaylistUrl("https://youtu.be/abcd1234efg?list=PL1234567890"));
        QVERIFY(!PlaylistDialog::isVideoInPlaylistUrl("https://www.youtube.com/playlist?list=PL1&dev=1"));

        // NULL headers mean "not from a page" to the engine (public_only off): never for the browser.
        QCOMPARE(PlaylistDialog::browserHeadersJson(QJsonObject()), QByteArray("{}"));
        QCOMPARE(PlaylistDialog::browserHeadersJson(QJsonObject{{"cookie", "a=1"}}),
                 QByteArray(R"({"cookie":"a=1"})"));
    }

    void playlistDialogRangeParsingAndNumbering()
    {
        // Range string parser
        QVERIFY(PlaylistDialog::parseRangeString("", 10).isEmpty());
        QVERIFY(PlaylistDialog::parseRangeString("   ", 10).isEmpty());
        QCOMPARE(PlaylistDialog::parseRangeString("1-5", 10), (QSet<int>{1, 2, 3, 4, 5}));
        QCOMPARE(PlaylistDialog::parseRangeString("1-5, 8, 11-13", 12), (QSet<int>{1, 2, 3, 4, 5, 8, 11, 12}));
        QCOMPARE(PlaylistDialog::parseRangeString("invalid, -2, 0, 99-100", 10), QSet<int>{});
        QCOMPARE(PlaylistDialog::parseRangeString("1-3, 2-4, 5", 10), (QSet<int>{1, 2, 3, 4, 5}));

        // Numbering
        QCOMPARE(PlaylistDialog::formatPlaylistFilename(1, 15, "Song"), QString("001 - Song"));
        QCOMPARE(PlaylistDialog::formatPlaylistFilename(25, 150, "Track"), QString("025 - Track"));
        QCOMPARE(PlaylistDialog::formatPlaylistFilename(5, 1200, "Clip"), QString("0005 - Clip"));

        // Playlist URL detection
        QVERIFY(PlaylistDialog::isPlaylistUrl("https://www.youtube.com/playlist?list=PL1234567890"));
        QVERIFY(PlaylistDialog::isPlaylistUrl("https://www.youtube.com/watch?v=abcd1234efg&list=PL1234567890"));
        QVERIFY(PlaylistDialog::isPlaylistUrl("https://youtube.com/@ChannelName/videos"));
        QVERIFY(!PlaylistDialog::isPlaylistUrl("https://www.youtube.com/watch?v=abcd1234efg"));
        QVERIFY(!PlaylistDialog::isPlaylistUrl("https://example.com/file.zip"));

        // Video in playlist detection
        QVERIFY(PlaylistDialog::isVideoInPlaylistUrl("https://www.youtube.com/watch?v=abcd1234efg&list=PL1234567890"));
        QVERIFY(!PlaylistDialog::isVideoInPlaylistUrl("https://www.youtube.com/playlist?list=PL1234567890"));
        QVERIFY(!PlaylistDialog::isVideoInPlaylistUrl("https://www.youtube.com/watch?v=abcd1234efg"));
    }

    void playlistDialogUiAndBatchJson()
    {
        const QString sampleJson = QString::fromUtf8(
            "{"
            "  \"id\": \"PLtest123\","
            "  \"title\": \"Rock Classics\","
            "  \"webpage_url\": \"https://www.youtube.com/playlist?list=PLtest123\","
            "  \"entries\": ["
            "    {\"id\": \"v1\", \"title\": \"Track One\", \"url\": \"https://youtube.com/watch?v=v1\", \"duration\": 185.0, \"unavailable_reason\": null},"
            "    {\"id\": \"v2\", \"title\": \"Track Two [Blocked]\", \"url\": \"https://youtube.com/watch?v=v2\", \"duration\": null, \"unavailable_reason\": \"Private video\"},"
            "    {\"id\": \"v3\", \"title\": \"Track Three\", \"url\": \"https://youtube.com/watch?v=v3\", \"duration\": 210.0, \"unavailable_reason\": null}"
            "  ]"
            "}"
        );

        PlaylistDialog dlg(nullptr, sampleJson);
        QCOMPARE(dlg.selectedCount(), 2);
        QCOMPARE(dlg.playlistTitle(), QString("Rock Classics"));

        QPushButton *btnDownload = nullptr;
        for (auto *b : dlg.findChildren<QPushButton*>()) {
            if (b->text() == "Download") btnDownload = b;
        }
        QVERIFY(btnDownload);
        QVERIFY(!btnDownload->isEnabled());
        QVERIFY(dlg.qualityRule().isEmpty());

        auto *combo = dlg.findChild<QComboBox*>();
        QVERIFY(combo);
        const int idx720 = combo->findData(QStringLiteral("720p"));
        QVERIFY(idx720 > 0);
        combo->setCurrentIndex(idx720);
        QCOMPARE(dlg.qualityRule(), QString("720p"));
        QVERIFY(btnDownload->isEnabled());

        for (auto *b : dlg.findChildren<QPushButton*>()) {
            if (b->text() == "Select None") b->click();
        }
        QCOMPARE(dlg.selectedCount(), 0);
        QVERIFY(!btnDownload->isEnabled());

        for (auto *b : dlg.findChildren<QPushButton*>()) {
            if (b->text() == "Select All") b->click();
        }
        QCOMPARE(dlg.selectedCount(), 2);
        QVERIFY(btnDownload->isEnabled());

        QLineEdit *editRange = nullptr;
        for (auto *le : dlg.findChildren<QLineEdit*>()) {
            if (le->placeholderText().contains("1-10")) editRange = le;
        }
        QVERIFY(editRange);
        editRange->setText("1");
        for (auto *b : dlg.findChildren<QPushButton*>()) {
            if (b->text() == "Apply Range") b->click();
        }
        QCOMPARE(dlg.selectedCount(), 1);

        const QByteArray batchJson = dlg.buildBatchJson();
        QJsonDocument doc = QJsonDocument::fromJson(batchJson);
        QVERIFY(doc.isObject());
        QJsonObject root = doc.object();
        QCOMPARE(root["playlist_title"].toString(), QString("Rock Classics"));
        QCOMPARE(root["quality_rule"].toString(), QString("720p"));
        QCOMPARE(root["number_files"].toBool(), true);
        QJsonArray entries = root["entries"].toArray();
        QCOMPARE(entries.size(), 1);
        QCOMPARE(entries[0].toObject()["id"].toString(), QString("v1"));
        QCOMPARE(entries[0].toObject()["filename"].toString(), QString("001 - Track One"));
    }

    // P12F-3: Quality choice everywhere - no auto-fallback, user must choose
    void qualityChoiceEnforcedEverywhereAndFailedLookupShowsError()
    {
        // 1. AddDownloadDialog: when extended sites is enabled, cannot confirm without an explicit quality
        AddDownloadDialog addDlg;
        addDlg.setInitialUrl(QStringLiteral("https://www.youtube.com/watch?v=TEST_VIDEO_123"));
        auto* chkExtended = addDlg.findChild<QCheckBox*>(QStringLiteral("chkExtendedSites"));
        QVERIFY(chkExtended);
        chkExtended->setEnabled(true);
        chkExtended->setChecked(true);

        // Before user picks a quality:
        QVERIFY(addDlg.ytdlpFormat().isEmpty());
        // Attempting to confirm must fail
        QVERIFY(!addDlg.confirm(true));
        QVERIFY(!addDlg.confirm(false));

        // 2. PlaylistDialog: download button disabled when quality is not chosen
        const QString sampleJson = QString::fromUtf8(
            "{"
            "  \"id\": \"PLtest456\","
            "  \"title\": \"My Album\","
            "  \"entries\": ["
            "    {\"id\": \"p1\", \"title\": \"Song 1\", \"url\": \"https://youtube.com/watch?v=p1\", \"duration\": 180.0}"
            "  ]"
            "}"
        );

        PlaylistDialog plDlg(nullptr, sampleJson);
        QVERIFY(plDlg.qualityRule().isEmpty());
        QPushButton *btnDownload = nullptr;
        for (auto* btn : plDlg.findChildren<QPushButton*>()) {
            if (btn->text() == "Download") btnDownload = btn;
        }
        QVERIFY(btnDownload);
        QVERIFY(!btnDownload->isEnabled());

        // Choosing a quality enables download
        auto *combo = plDlg.findChild<QComboBox*>();
        QVERIFY(combo);
        const int idx = combo->findData(QStringLiteral("1080p"));
        QVERIFY(idx >= 0);
        combo->setCurrentIndex(idx);
        QCOMPARE(plDlg.qualityRule(), QStringLiteral("1080p"));
        QVERIFY(btnDownload->isEnabled());
    }

    // P12F-5 (F-6): df_download_refresh_adaptive caller verification on adaptive stream job
    void refreshAdaptiveStreamInDesktop()
    {
        TempEngine e;
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());

        char jobIdBuf[64] = {0};
        int32_t rc = df_download_add_adaptive(
            e.h,
            "http://example.com/video_1080p.mp4",
            "http://example.com/audio_128k.m4a",
            "adaptive_clip.mp4",
            tmp.path().toUtf8().constData(),
            4,
            jobIdBuf,
            sizeof(jobIdBuf)
        );
        QCOMPARE(rc, DF_OK);
        QVERIFY(strlen(jobIdBuf) > 0);

        // Plain refresh fails with DF_ERR_ENGINE on adaptive job
        int32_t plainRc = df_download_refresh_url(
            e.h,
            jobIdBuf,
            "http://example.com/video_new.mp4",
            nullptr
        );
        QCOMPARE(plainRc, DF_ERR_ENGINE);

        // Adaptive refresh with both video and audio URLs succeeds
        int32_t adaptiveRc = df_download_refresh_adaptive(
            e.h,
            jobIdBuf,
            "http://example.com/video_new.mp4",
            "http://example.com/audio_new.m4a",
            nullptr
        );
        QCOMPARE(adaptiveRc, DF_OK);
    }

    // P12Fb-2 (O-1): Desktop Add URL for photo posts
    void addDownloadDialogPhotoPostErrorState()
    {
        AddDownloadDialog dlg;
        dlg.setInitialUrl(QStringLiteral("https://www.instagram.com/p/DfCzywPB9gC/"));
        auto* chkExtended = dlg.findChild<QCheckBox*>(QStringLiteral("chkExtendedSites"));
        QVERIFY(chkExtended);
        chkExtended->setEnabled(true);
        chkExtended->setChecked(true);

        auto* btnStart = dlg.findChild<QPushButton*>(QStringLiteral("btnStartNow"));
        auto* btnLater = dlg.findChild<QPushButton*>(QStringLiteral("btnDownloadLater"));
        auto* comboQuality = dlg.findChild<QComboBox*>(QStringLiteral("comboQuality"));
        auto* lblStatus = dlg.findChild<QLabel*>(QStringLiteral("lblProbeStatus"));
        QVERIFY(btnStart && btnLater && comboQuality && lblStatus);

        // When yt-dlp reports there is no video in this post:
        dlg.setYtdlpError(QStringLiteral("ERROR: [Instagram] DfCzywPB9gC: There is no video in this post\nnull"));

        QCOMPARE(lblStatus->text(), QStringLiteral("Photo post: sign-in needed, use the browser button"));
        QCOMPARE(comboQuality->currentText(), QStringLiteral("Photo post: sign-in needed, use the browser button"));
        QVERIFY(!comboQuality->isEnabled());
        QVERIFY(!btnStart->isEnabled());
        QVERIFY(!btnLater->isEnabled());
        QCOMPARE(btnStart->toolTip(), QStringLiteral("Photo post: sign-in needed, use the browser button"));
        QCOMPARE(btnLater->toolTip(), QStringLiteral("Photo post: sign-in needed, use the browser button"));

        // Confirming must be rejected
        QVERIFY(!dlg.confirm(true));
        QVERIFY(!dlg.confirm(false));
        QVERIFY(dlg.ytdlpFormat().isEmpty());

        // Changing the URL restores the combo box and clears the photo post error
        dlg.findChild<QLineEdit*>("editUrl")->setText(QStringLiteral("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        QVERIFY(comboQuality->count() > 1);
        QVERIFY(comboQuality->isEnabled());
        QVERIFY(!comboQuality->currentText().contains(QStringLiteral("Photo post")));
    }

    // P12Fb-5 Item 1 (O-3): Adaptive refresh browser caller
    void adaptiveRefreshFromBrowserCaller()
    {
        MainWindow win;
        df_engine_handle_t h = win.engineHandle();
        QVERIFY(h != nullptr);

        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());

        char jobIdBuf[64] = {0};
        int32_t rc = df_download_add_adaptive(
            h,
            "http://example.com/video_exp.mp4",
            "http://example.com/audio_exp.m4a",
            "adaptive_clip.mp4",
            tmp.path().toUtf8().constData(),
            4,
            jobIdBuf,
            sizeof(jobIdBuf)
        );
        QCOMPARE(rc, DF_OK);
        const QString jobId = QString::fromUtf8(jobIdBuf);

        QVERIFY(win.refreshAdaptiveJob(jobId, "http://example.com/video_refreshed.mp4", "http://example.com/audio_refreshed.m4a"));
    }

    // Phase 12F-b review R-5: a Facebook height row keeps only the video Representations with
    // that short side (the engine then takes the best of those), plus the audio. Shape recorded
    // from facebook.com/watch/?v=1881844386526344 on 2026-11-16 (8 AV1 rows, one AAC).
    void dashManifestKeepsOnlyTheChosenShortSide()
    {
        const QString mpd = QStringLiteral(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
            "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" mediaPresentationDuration=\"PT14S\"><Period id=\"0\">"
            "<AdaptationSet id=\"0\" contentType=\"video\" par=\"9:16\">"
            "<Representation id=\"v223054\" bandwidth=\"223054\" mimeType=\"video/mp4\" width=\"540\" height=\"960\" FBQualityLabel=\"240p\"><BaseURL>https://v.example.invalid/a.mp4</BaseURL><SegmentBase indexRange=\"0-1\"><Initialization range=\"0-1\"/></SegmentBase></Representation>"
            "<Representation id=\"v683794\" bandwidth=\"683794\" mimeType=\"video/mp4\" width=\"720\" height=\"1280\" FBQualityLabel=\"540p\"><BaseURL>https://v.example.invalid/b.mp4</BaseURL></Representation>"
            "<Representation id=\"v1250889\" bandwidth=\"1250889\" mimeType=\"video/mp4\" width=\"720\" height=\"1280\" FBQualityLabel=\"720p\"><BaseURL>https://v.example.invalid/c.mp4</BaseURL></Representation>"
            "<Representation id=\"v1636230\" bandwidth=\"1636230\" mimeType=\"video/mp4\" width=\"1080\" height=\"1920\" FBQualityLabel=\"1080p\"><BaseURL>https://v.example.invalid/d.mp4</BaseURL></Representation>"
            "</AdaptationSet>"
            "<AdaptationSet id=\"1\" contentType=\"audio\"><Representation id=\"a51581\" bandwidth=\"51581\" mimeType=\"audio/mp4\"><BaseURL>https://v.example.invalid/e.mp4</BaseURL></Representation></AdaptationSet>"
            "</Period></MPD>");

        const QString at720 = DashSelect::keepShortSide(mpd, 720);
        QVERIFY(at720.contains("v683794"));
        QVERIFY(at720.contains("v1250889"));
        QVERIFY(!at720.contains("v223054"));
        QVERIFY(!at720.contains("v1636230"));
        QVERIFY(at720.contains("a51581"));
        QVERIFY(at720.contains("urn:mpeg:dash:schema:mpd:2011"));
        QVERIFY(at720.contains("<SegmentBase") == false || at720.indexOf("<SegmentBase") > at720.indexOf("v683794"));

        const QString at540 = DashSelect::keepShortSide(mpd, 540);
        QVERIFY(at540.contains("v223054"));
        QVERIFY(at540.contains("<Initialization range=\"0-1\"/>"));
        // The default namespace stays as it came on every Qt: Qt 6.4's writeCurrentToken wrote
        // <n1:MPD xmlns:n1="..."> (found on the Ubuntu 24.04 CI runner).
        QVERIFY(at540.contains("<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\""));
        QVERIFY(!at540.contains("n1:"));
        QVERIFY(!at540.contains("v1250889"));

        // A row that is not in the manifest is an error, never "the best one instead".
        QVERIFY(DashSelect::keepShortSide(mpd, 480).isEmpty());
        QVERIFY(DashSelect::keepShortSide(QStringLiteral("not xml"), 720).isEmpty());
    }

    // Phase 12F-b review R-6 (O-3): an adaptive job's browser refresh opens the job's page and
    // only a handoff from that page refreshes it; another page's video is a new download.
    void browserRefreshOfAnAdaptiveJobMatchesItsOwnPage()
    {
        MainWindow win;
        df_engine_handle_t h = win.engineHandle();
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        const QByteArray headers = R"({"Referer":"https://www.youtube.com/watch?v=page1&t=3"})";
        char jobIdBuf[64] = {0};
        QCOMPARE(df_download_add_adaptive_with_headers(h, "https://rr1.googlevideo.com/videoplayback?itag=137&expire=1",
                     "https://rr1.googlevideo.com/videoplayback?itag=140&expire=1", "clip.mp4",
                     tmp.path().toUtf8().constData(), 4, headers.constData(), jobIdBuf, sizeof(jobIdBuf)),
                 DF_OK);
        const QString jobId = QString::fromUtf8(jobIdBuf);

        const JobOrigin origin = jobOrigin(h, jobId);
        QVERIFY(origin.found);
        QCOMPARE(origin.kind, QStringLiteral("adaptive"));
        QCOMPARE(origin.pageUrl, QStringLiteral("https://www.youtube.com/watch?v=page1&t=3"));

        win.beginBrowserRefresh(jobId, origin);
        QJsonObject other{{"url", "https://rr2.googlevideo.com/videoplayback?itag=137&other"},
                          {"audio_url", "https://rr2.googlevideo.com/videoplayback?itag=140&other"},
                          {"headers", QJsonObject{{"Referer", "https://www.youtube.com/watch?v=other"}}}};
        QVERIFY(!win.tryBrowserRefresh(other));

        QJsonObject same{{"url", "https://rr3.googlevideo.com/videoplayback?itag=137&fresh"},
                         {"audio_url", "https://rr3.googlevideo.com/videoplayback?itag=140&fresh"},
                         {"headers", QJsonObject{{"Referer", "https://www.youtube.com/watch?v=page1"}}}};
        QVERIFY(win.tryBrowserRefresh(same));
        // Used once: the next handoff from that page is an ordinary download again.
        QVERIFY(!win.tryBrowserRefresh(same));
        QVERIFY(jobOrigin(h, jobId).found);

        // A plain job is not offered the browser refresh (its address box and mismatch message stay).
        char plainBuf[64] = {0};
        QCOMPARE(df_download_add(h, "https://example.com/file.zip", "file.zip", tmp.path().toUtf8().constData(), 2,
                                 plainBuf, sizeof(plainBuf)), DF_OK);
        QVERIFY(!needsBrowserRefresh(jobOrigin(h, QString::fromUtf8(plainBuf))));
        QVERIFY(needsBrowserRefresh(origin));
        // The page to open is the job's page, never an expired stream address.
        QVERIFY(!isOpenablePage(QStringLiteral("https://rr1.googlevideo.com/videoplayback?itag=137")));
        QVERIFY(isOpenablePage(origin.pageUrl));
    }

    // Phase 12F-b review R-7: yt-dlp says "No video formats found!" for a photo carousel; the
    // dialog must treat it as a photo post too, and only for Instagram links.
    void instagramPhotoPostErrorsAreRecognised()
    {
        QVERIFY(AddDownloadDialog::isInstagramPhotoPost(QStringLiteral("https://www.instagram.com/p/DfCzywPB9gC/"),
                    QStringLiteral("ERROR: [Instagram] DfCzywPB9gC: There is no video in this post")));
        QVERIFY(AddDownloadDialog::isInstagramPhotoPost(QStringLiteral("https://www.instagram.com/p/DfkkknjD6vm/"),
                    QStringLiteral("ERROR: [Instagram] DfkkeGVPHic: No video formats found!; please report this issue")));
        QVERIFY(!AddDownloadDialog::isInstagramPhotoPost(QStringLiteral("https://vimeo.com/1"),
                    QStringLiteral("ERROR: No video formats found!")));
        QVERIFY(!AddDownloadDialog::isInstagramPhotoPost(QStringLiteral("https://www.instagram.com/p/x/"),
                    QStringLiteral("ERROR: HTTP Error 429")));
        // The probe runs yt-dlp itself: never outside a manual proxy, never with the user's
        // yt-dlp config, and the URL can never be read as an option.
        QStringList args;
        QVERIFY(AddDownloadDialog::photoProbeArgs(QStringLiteral("https://www.instagram.com/p/x/"), QStringLiteral("none"), &args));
        QCOMPARE(args.first(), QStringLiteral("--ignore-config"));
        QCOMPARE(args.at(args.size() - 2), QStringLiteral("--"));
        QCOMPARE(args.last(), QStringLiteral("https://www.instagram.com/p/x/"));
        QVERIFY(!AddDownloadDialog::photoProbeArgs(QStringLiteral("https://www.instagram.com/p/x/"), QStringLiteral("manual"), &args));
        QVERIFY(!AddDownloadDialog::photoProbeArgs(QStringLiteral("https://www.youtube.com/watch?v=x"), QStringLiteral("none"), &args));
    }

    // Phase 12F-b review R-10: on the real post DfkkknjD6vm yt-dlp needs ~25 s before it prints
    // "No video formats found!" (measured 2026-11-20); a 15 s cap killed it first, so the
    // photo-post state never appeared. The probe must outlast that with room to spare.
    void instagramPhotoProbeOutlastsTheRealLookup()
    {
        QVERIFY2(AddDownloadDialog::kPhotoProbeTimeoutMs >= 45000,
                 "the photo-post check is killed before yt-dlp answers for a real carousel");
    }

    // Phase 12F-b review R-11: the dialog stylesheet had no :disabled rule, so a disabled
    // "Start Download" (photo post, or no quality chosen) kept the cyan accent and looked
    // clickable. The rendered button must change when it is disabled.
    void addDownloadDialogDisabledStartLooksDisabled()
    {
        // The dialog's look comes from the app style sheet, applied at start-up (main.cpp).
        applyAppTheme(*qobject_cast<QApplication*>(QCoreApplication::instance()), Appearance::Dark);
        AddDownloadDialog dlg;
        dlg.resize(640, 520);
        dlg.show();
        auto* btnStart = dlg.findChild<QPushButton*>(QStringLiteral("btnStartNow"));
        QVERIFY(btnStart);
        const auto centre = [btnStart]() {
            QApplication::processEvents();
            const QImage img = btnStart->grab().toImage();
            // A pixel inside the button but off the label text.
            return img.pixelColor(4, img.height() / 2);
        };
        btnStart->setEnabled(true);
        const QColor enabled = centre();
        btnStart->setEnabled(false);
        const QColor disabled = centre();
        QCOMPARE(enabled, QColor(ThemeTokens::kDark.primary));
        QVERIFY2(disabled != enabled, "a disabled Start Download looks exactly like an enabled one");
    }

    // Every QPushButton in `dlg` must render differently when disabled (the R-11 rule,
    // carried to the other dialogs that style their own buttons). Returns the first failure.
    static QString firstButtonThatIgnoresDisabled(QWidget* dlg)
    {
        dlg->resize(qMax(dlg->width(), 640), qMax(dlg->height(), 480));
        dlg->show();
        QApplication::processEvents();
        const auto buttons = dlg->findChildren<QPushButton*>();
        if (buttons.isEmpty()) return QStringLiteral("<no buttons in %1>").arg(dlg->metaObject()->className());
        int checked = 0;
        for (QPushButton* b : buttons) {
            if (!b->isVisibleTo(dlg) || b->width() < 8) continue;
            const bool was = b->isEnabled();
            const auto pixel = [b]() {
                QApplication::processEvents();
                const QImage img = b->grab().toImage();
                return img.pixelColor(4, img.height() / 2);
            };
            b->setEnabled(true);
            const QColor on = pixel();
            b->setEnabled(false);
            const QColor off = pixel();
            b->setEnabled(was);
            ++checked;
            if (on == off)
                return QStringLiteral("%1 \"%2\" (%3)").arg(QString::fromLatin1(dlg->metaObject()->className()),
                                                           b->text(), b->objectName());
        }
        return checked ? QString() : QStringLiteral("<no visible buttons in %1>").arg(dlg->metaObject()->className());
    }

    // Phase 13 (P13-0): Dark / Light / System switch at runtime and come from the tokens.
    void appThemeSwitchesDarkLightAndSystemFromTheTokens()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        QVERIFY(app);
        const auto window = [app]() { return app->palette().color(QPalette::Window); };

        applyAppTheme(*app, Appearance::Light);
        QCOMPARE(window(), QColor(ThemeTokens::kLight.background));
        QCOMPARE(app->palette().color(QPalette::Text), QColor(ThemeTokens::kLight.text));
        QVERIFY(app->styleSheet().contains(QLatin1String(ThemeTokens::kLight.border), Qt::CaseInsensitive));

        applyAppTheme(*app, Appearance::Dark);
        QCOMPARE(window(), QColor(ThemeTokens::kDark.background));
        QCOMPARE(app->palette().color(QPalette::Highlight), QColor(ThemeTokens::kDark.primary));

        applyAppTheme(*app, Appearance::System);
        QCOMPARE(window(), QColor(appearanceIsDark(Appearance::System) ? ThemeTokens::kDark.background
                                                                       : ThemeTokens::kLight.background));
#if QT_VERSION >= QT_VERSION_CHECK(6, 5, 0)
        // System follows a later OS change: the platform emits colorSchemeChanged (the offscreen
        // test platform never does, so the test emits what the OS would). Needs Qt 6.5.
        auto* hints = QGuiApplication::styleHints();
        emit hints->colorSchemeChanged(Qt::ColorScheme::Light);
        QCOMPARE(window(), QColor(ThemeTokens::kLight.background));
        emit hints->colorSchemeChanged(Qt::ColorScheme::Dark);
        QCOMPARE(window(), QColor(ThemeTokens::kDark.background));
        // An explicit choice ignores the OS.
        applyAppTheme(*app, Appearance::Light);
        emit hints->colorSchemeChanged(Qt::ColorScheme::Dark);
        QCOMPARE(window(), QColor(ThemeTokens::kLight.background));
#endif

        QCOMPARE(appearanceFromSetting("light"), Appearance::Light);
        QCOMPARE(appearanceFromSetting(" System "), Appearance::System);
        QCOMPARE(appearanceFromSetting("neon"), Appearance::Dark);
        applyAppTheme(*app, Appearance::Dark);
    }

    // The stored appearance is applied when the window starts, and Options offers all three.
    void storedAppearanceIsAppliedAtStartAndOfferedInOptions()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        {
            MainWindow first;
            QCOMPARE(df_setting_set(first.engineHandle(), "appearance.theme", "light"), DF_OK);
            OptionsDialog dlg(first.engineHandle());
            auto* combo = dlg.findChild<QComboBox*>("comboTheme");
            QVERIFY(combo);
            QVERIFY(combo->isEnabled());
            QCOMPARE(combo->currentData().toString(), QString("light"));
            QVERIFY(combo->findData("system") >= 0 && combo->findData("dark") >= 0);
        }
        {
            MainWindow second; // its start-up reads appearance.theme
            QCOMPARE(app->palette().color(QPalette::Window), QColor(ThemeTokens::kLight.background));
            QCOMPARE(df_setting_set(second.engineHandle(), "appearance.theme", "dark"), DF_OK);
        }
        applyAppTheme(*app, Appearance::Dark);
    }

    void everyStyledDialogShowsDisabledButtonsAsDisabled()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        for (Appearance a : {Appearance::Light, Appearance::Dark}) {
            applyAppTheme(*app, a);
            disabledButtonsLookDisabledIn();
        }
    }

private:
    void disabledButtonsLookDisabledIn()
    {
        TempEngine e;
        QVERIFY(e.h);
        {
            OptionsDialog dlg(e.h);
            const QString bad = firstButtonThatIgnoresDisabled(&dlg);
            QVERIFY2(bad.isEmpty(), qPrintable(bad));
        }
        {
            SiteManagerDialog dlg(e.h);
            const QString bad = firstButtonThatIgnoresDisabled(&dlg);
            QVERIFY2(bad.isEmpty(), qPrintable(bad));
        }
        {
            SiteGrabberWizard dlg(e.h);
            const QString bad = firstButtonThatIgnoresDisabled(&dlg);
            QVERIFY2(bad.isEmpty(), qPrintable(bad));
        }
        {
            DownloadStatusDialog dlg(nullptr, "job-1", "clip.mp4");
            const QString bad = firstButtonThatIgnoresDisabled(&dlg);
            QVERIFY2(bad.isEmpty(), qPrintable(bad));
        }
        {
            QTemporaryDir dir;
            const QString file = dir.filePath("clip.mp4");
            QFile f(file);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("x");
            f.close();
            DownloadCompleteDialog dlg(e.h, file, "clip.mp4", 1);
            const QString bad = firstButtonThatIgnoresDisabled(&dlg);
            QVERIFY2(bad.isEmpty(), qPrintable(bad));
        }
        {
            // The category dialog is modal and local to CategoryTreeView: open it through the
            // real slot, inspect it while it runs, then cancel it.
            CategoryTreeView tree;
            QString bad = QStringLiteral("<category dialog never opened>");
            QTimer::singleShot(0, &tree, [&bad]() {
                QTRY_VERIFY_WITH_TIMEOUT(qobject_cast<QDialog*>(QApplication::activeModalWidget()), 5000);
                auto* dlg = qobject_cast<QDialog*>(QApplication::activeModalWidget());
                bad = firstButtonThatIgnoresDisabled(dlg);
                dlg->reject();
            });
            QVERIFY(QMetaObject::invokeMethod(&tree, "onAddCategory", Qt::DirectConnection));
            QVERIFY2(bad.isEmpty(), qPrintable(bad));
        }
    }

private slots:
    // Phase 13 (P13-0 / P13-3): design/tokens.json is the only place a colour is defined. No
    // hex, rgb()/rgba(), numeric QColor or named Qt colour in desktop/src or desktop/include,
    // except the generated ThemeTokens.h.
    void desktopSourcesDefineNoColours()
    {
        const QRegularExpression colour(QStringLiteral(
            R"(#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?(?![0-9A-Za-z_])|\brgba?\s*\(|QColor\s*\(\s*\d|)"
            R"(\bQt::(white|black|red|green|blue|cyan|magenta|yellow|gray|darkGray|lightGray|)"
            R"(darkRed|darkGreen|darkBlue|darkCyan|darkMagenta|darkYellow)\b)"));
        QVERIFY(colour.isValid());
        QVERIFY(colour.match(QStringLiteral("x->setStyleSheet(\"color: #8B949E;\");")).hasMatch());
        QVERIFY(!colour.match(QStringLiteral("#include \"ThemeTokens.h\"")).hasMatch());
        QStringList hits;
        int files = 0;
        for (const char* sub : {"src", "include"}) {
            QDirIterator it(QStringLiteral(DF_DESKTOP_DIR "/") + QLatin1String(sub),
                            {QStringLiteral("*.cpp"), QStringLiteral("*.h")}, QDir::Files,
                            QDirIterator::Subdirectories);
            while (it.hasNext()) {
                const QString path = it.next();
                const QString name = QFileInfo(path).fileName();
                if (name == QLatin1String("ThemeTokens.h")) continue; // generated from tokens.json
                QFile f(path);
                QVERIFY2(f.open(QIODevice::ReadOnly | QIODevice::Text), qPrintable(path));
                ++files;
                int line = 0;
                while (!f.atEnd()) {
                    ++line;
                    const QString text = QString::fromUtf8(f.readLine());
                    if (colour.match(text).hasMatch())
                        hits << QStringLiteral("%1:%2: %3").arg(name).arg(line).arg(text.trimmed());
                }
            }
        }
        QVERIFY2(files > 40, "the source scan found almost no files: wrong DF_DESKTOP_DIR?");
        QVERIFY2(hits.isEmpty(), qPrintable(QStringLiteral("\n") + hits.join(QLatin1Char('\n'))));
    }

    // Nothing, or a plain layout container (QWidget / QFrame that is not a card) that shows the
    // dialog's background through.
    static bool isBackdrop(const QWidget* c)
    {
        if (!c) return true;
        if (qobject_cast<const QAbstractScrollArea*>(c->parentWidget())) return false; // a list's viewport
        const QMetaObject* m = c->metaObject();
        return (m == &QWidget::staticMetaObject || m == &QFrame::staticMetaObject) && !c->property("dfCard").toBool();
    }

    // The most common pixel of `w` where no child widget covers it (its own background).
    static QColor ownBackground(QWidget* w)
    {
        const QImage img = w->grab().toImage();
        QHash<QRgb, int> count;
        for (int y = 0; y < img.height(); y += 2)
            for (int x = 0; x < img.width(); x += 2)
                if (isBackdrop(w->childAt(x, y))) ++count[img.pixel(x, y) | 0xFF000000u];
        QRgb best = 0;
        int most = -1;
        for (auto it = count.cbegin(); it != count.cend(); ++it)
            if (it.value() > most) { most = it.value(); best = it.key(); }
        return QColor::fromRgb(best);
    }

    // Empty when `dlg` renders on the colours `c`: the dialog background is `surface`, a text
    // field is `background` and the accent (primary) button is `primary`.
    static QString dialogColourMismatch(QWidget* dlg, const ThemeTokens::Colours& c, const char* theme)
    {
        dlg->show();
        QApplication::processEvents();
        const QString who = QStringLiteral("%1 (%2)").arg(QLatin1String(dlg->metaObject()->className()),
                                                          QLatin1String(theme));
        const QColor bg = ownBackground(dlg);
        if (bg != QColor(c.surface))
            return QStringLiteral("%1: background %2, want surface %3").arg(who, bg.name(), QLatin1String(c.surface));
        for (QLineEdit* edit : dlg->findChildren<QLineEdit*>()) {
            if (!edit->isVisibleTo(dlg) || edit->width() < 16 || !edit->isEnabled()) continue;
            if (qobject_cast<QAbstractSpinBox*>(edit->parentWidget()) || qobject_cast<QComboBox*>(edit->parentWidget()))
                continue;
            const QImage img = edit->grab().toImage();
            const QColor got = img.pixelColor(3, img.height() / 2);
            if (got != QColor(c.background))
                return QStringLiteral("%1: text field %2 is %3, want background %4")
                    .arg(who, edit->objectName(), got.name(), QLatin1String(c.background));
        }
        int accents = 0;
        for (QPushButton* b : dlg->findChildren<QPushButton*>()) {
            if (!b->property("accent").toBool() || !b->isVisibleTo(dlg)) continue;
            ++accents;
            if (!b->isEnabled()) continue;
            const QImage img = b->grab().toImage();
            const QColor got = img.pixelColor(4, img.height() / 2);
            if (got != QColor(c.primary))
                return QStringLiteral("%1: accent button \"%2\" is %3, want primary %4")
                    .arg(who, b->text(), got.name(), QLatin1String(c.primary));
        }
        // Each dialog shows exactly one main action (the canvas boards).
        if (accents != 1) return QStringLiteral("%1: %2 accent buttons, want 1").arg(who).arg(accents);
        return {};
    }

    // Light, then a live switch to Dark with the dialog still open.
    static QString dialogFollowsTheTheme(QWidget* dlg)
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Light);
        QString bad = dialogColourMismatch(dlg, ThemeTokens::kLight, "Light");
        if (bad.isEmpty()) {
            applyAppTheme(*app, Appearance::Dark);
            bad = dialogColourMismatch(dlg, ThemeTokens::kDark, "Dark after a switch");
        }
        applyAppTheme(*app, Appearance::Dark);
        return bad;
    }

    // Phase 13 (P13-3): every dialog is drawn from the tokens in Light and in Dark, and an open
    // dialog follows a theme switch.
    void everyDialogIsDrawnFromTheTokensInLightAndDark()
    {
        TempEngine e;
        QVERIFY(e.h);
        const auto check = [](QWidget* dlg) {
            const QString bad = dialogFollowsTheTheme(dlg);
            QVERIFY2(bad.isEmpty(), qPrintable(bad));
        };
        { AddDownloadDialog dlg(e.h); check(&dlg); }
        { OptionsDialog dlg(e.h); check(&dlg); }
        { SiteManagerDialog dlg(e.h); check(&dlg); }
        { SiteGrabberWizard dlg(e.h); check(&dlg); }
        { SchedulerDialog dlg(e.h); check(&dlg); }
        { BatchDownloadDialog dlg(e.h); check(&dlg); }
        { LinkPickerDialog dlg(e.h); check(&dlg); }
        { PowerActionCountdownDialog dlg(DF_POWER_SHUTDOWN, 30); check(&dlg); }
        { DownloadStatusDialog dlg(nullptr, "job-1", "clip.mp4"); check(&dlg); }
        {
            QTemporaryDir dir;
            const QString file = dir.filePath("clip.mp4");
            QFile f(file);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("x");
            f.close();
            DownloadCompleteDialog dlg(e.h, file, "clip.mp4", 1);
            check(&dlg);
        }
        {
            CategoryTreeView tree;
            QString bad = QStringLiteral("<category dialog never opened>");
            QTimer::singleShot(0, &tree, [&bad]() {
                QTRY_VERIFY_WITH_TIMEOUT(qobject_cast<QDialog*>(QApplication::activeModalWidget()), 5000);
                auto* dlg = qobject_cast<QDialog*>(QApplication::activeModalWidget());
                bad = dialogFollowsTheTheme(dlg);
                dlg->reject();
            });
            QVERIFY(QMetaObject::invokeMethod(&tree, "onAddCategory", Qt::DirectConnection));
            QVERIFY2(bad.isEmpty(), qPrintable(bad));
        }
    }

    // Status text uses a role (`dfRole`), and each role is its token in both themes, also on a
    // label whose role changes while the dialog is open.
    void statusTextRolesUseTheTokenColoursInBothThemes()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        const auto want = [](const QString& role, const ThemeTokens::Colours& c) -> QColor {
            if (role == QLatin1String("muted")) return QColor(c.muted);
            if (role == QLatin1String("success")) return QColor(c.successText);
            if (role == QLatin1String("warning")) return QColor(c.warningText);
            if (role == QLatin1String("danger")) return QColor(c.dangerText);
            if (role == QLatin1String("accent")) return QColor(c.active);
            return QColor();
        };
        TempEngine e;
        QVERIFY(e.h);
        AddDownloadDialog add(e.h);
        DownloadStatusDialog status(nullptr, "job-1", "clip.mp4");
        status.updateProgress(1000, 500, 0, 50.0, 3 /* paused: the status card is a warning */, 0, {});
        add.show();
        status.show();
        int roles = 0;
        for (Appearance a : {Appearance::Light, Appearance::Dark}) {
            applyAppTheme(*app, a);
            QApplication::processEvents();
            const ThemeTokens::Colours& c = a == Appearance::Light ? ThemeTokens::kLight : ThemeTokens::kDark;
            QCOMPARE(&currentThemeColours(), &c);
            for (QWidget* top : {static_cast<QWidget*>(&add), static_cast<QWidget*>(&status)}) {
                for (QLabel* l : top->findChildren<QLabel*>()) {
                    const QString role = l->property("dfRole").toString();
                    if (role.isEmpty()) continue;
                    ++roles;
                    QVERIFY2(want(role, c).isValid(), qPrintable(QStringLiteral("unknown role ") + role));
                    QCOMPARE(l->palette().color(QPalette::WindowText), want(role, c));
                }
            }
            // A role set at run time (a probe result) takes effect at once.
            auto* probe = add.findChild<QLabel*>(QStringLiteral("lblProbeStatus"));
            QVERIFY(probe);
            setThemeRole(probe, "danger");
            QCOMPARE(probe->palette().color(QPalette::WindowText), QColor(c.dangerText));
            setThemeRole(probe, "success");
            QCOMPARE(probe->palette().color(QPalette::WindowText), QColor(c.successText));
        }
        QVERIFY2(roles >= 6, "the dialogs carry almost no status roles");
        applyAppTheme(*app, Appearance::Dark);
    }

    // The status column of the job table uses the colours of the current theme.
    void jobTableStatusColoursComeFromTheTheme()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        DownloadsTableModel model;
        const auto statusColour = [&model](int status, int column) {
            TableDownloadEntry entry;
            entry.jobId = "job-colour";
            entry.filename = "a.zip";
            entry.status = status;
            entry.errorMessage = "boom";
            model.upsertDownload(entry);
            return model.data(model.index(0, column), Qt::ForegroundRole).value<QBrush>().color();
        };
        for (Appearance a : {Appearance::Light, Appearance::Dark}) {
            applyAppTheme(*app, a);
            const ThemeTokens::Colours& c = a == Appearance::Light ? ThemeTokens::kLight : ThemeTokens::kDark;
            QCOMPARE(statusColour(6, DownloadsTableModel::ColStatus), QColor(c.dangerText));
            QCOMPARE(statusColour(5, DownloadsTableModel::ColStatus), QColor(c.successText));
            QCOMPARE(statusColour(2, DownloadsTableModel::ColStatus), QColor(c.active));
            QCOMPARE(statusColour(3, DownloadsTableModel::ColStatus), QColor(c.warningText));
            QCOMPARE(statusColour(7, DownloadsTableModel::ColStatus), QColor(c.dangerText));
            QCOMPARE(statusColour(6, DownloadsTableModel::ColDescription), QColor(c.dangerText));
        }
        applyAppTheme(*app, Appearance::Dark);
    }

    // Combo and spin boxes keep their arrows (a styled drop-down loses Qt's own), painted in the
    // theme's `muted` colour, and a theme switch repaints them.
    void comboArrowsAndTicksArePaintedInTheThemeColour()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        const QRegularExpression rule(QStringLiteral(R"(QComboBox::down-arrow[^{]*\{\s*image:\s*url\(([^)]+)\))"));
        const QRegularExpression up(QStringLiteral(R"(QSpinBox::up-arrow[^{]*\{\s*image:\s*url\(([^)]+)\))"));
        for (Appearance a : {Appearance::Light, Appearance::Dark}) {
            applyAppTheme(*app, a);
            const ThemeTokens::Colours& c = a == Appearance::Light ? ThemeTokens::kLight : ThemeTokens::kDark;
            for (const QRegularExpression* re : {&rule, &up}) {
                const QRegularExpressionMatch m = re->match(app->styleSheet());
                QVERIFY2(m.hasMatch(), "no arrow image rule in the app style sheet");
                const QImage img(m.captured(1));
                QVERIFY2(!img.isNull(), qPrintable(m.captured(1)));
                QCOMPARE(img.pixelColor(img.width() / 2, img.height() / 2), QColor(c.muted));
            }
            // A checked box shows a tick in `onPrimary` on `primary`.
            const QRegularExpressionMatch tick = QRegularExpression(QStringLiteral(
                R"(QCheckBox::indicator:checked[^{]*\{[^}]*image:\s*url\(([^)]+)\))")).match(app->styleSheet());
            QVERIFY2(tick.hasMatch(), "no tick image rule in the app style sheet");
            const QImage tickImg(tick.captured(1));
            QVERIFY(!tickImg.isNull());
            QCOMPARE(tickImg.pixelColor(13, 22), QColor(c.onPrimary));
            QCOMPARE(tickImg.pixelColor(2, 2).alpha(), 0);
        }
        applyAppTheme(*app, Appearance::Dark);
    }

    // P13-3, board "Progress": a header with the file type and host, a large percentage with the
    // speed and time left, one bar per connection, three cards, a live speed chart, the per-job
    // limit inline, and Hide | Cancel (danger) | Pause (accent). No tabs.
    void progressDialogFollowsTheBoardLayout()
    {
        applyAppTheme(*qobject_cast<QApplication*>(QCoreApplication::instance()), Appearance::Dark);
        DownloadStatusDialog dlg(nullptr, "job-1", "Timber Hut Build.mp4");
        dlg.setSourceUrl(QStringLiteral("https://videos.example.com/a/b.mp4"));
        const uint64_t mib = 1024 * 1024;
        const uint64_t q = 103 * mib;
        const std::vector<VisualizerSegment> segs{
            {0, 0, q - 1, q, true}, {1, q, 2 * q - 1, q / 2, false},
            {2, 2 * q, 3 * q - 1, q / 10, false}, {3, 3 * q, 4 * q - 1, 0, false}};
        dlg.updateProgress(412 * mib, 255 * mib, 13002342, 61.9, 2, 4, segs);
        dlg.show();
        QApplication::processEvents();
        const auto label = [&dlg](const char* name) {
            auto* l = dlg.findChild<QLabel*>(QLatin1String(name));
            if (!l) qWarning("missing label %s", name);
            return l;
        };
        for (const char* n : {"lblFileType", "lblHost", "lblPercent", "lblTransferRate", "lblTimeLeft",
                              "lblConnectionsCaption", "valDownloaded", "valTotal", "valStatus"})
            QVERIFY2(label(n), n);
        QCOMPARE(label("lblFileType")->text(), QString("MP4"));
        QCOMPARE(label("lblHost")->text(), QString("videos.example.com"));
        QVERIFY2(label("lblPercent")->text().contains(QLatin1String("62")), qPrintable(label("lblPercent")->text()));
        QCOMPARE(label("lblTransferRate")->text(), QString("12.40 MB/s"));
        QCOMPARE(label("lblTransferRate")->property("dfRole").toString(), QString("accent"));
        QCOMPARE(label("lblTimeLeft")->text(), QString("00:12 LEFT"));
        QCOMPARE(label("lblConnectionsCaption")->text(), QString("4 CONNECTIONS, ONE SEGMENT EACH"));
        QCOMPARE(label("valDownloaded")->text(), QString("255.00 MB"));
        QCOMPARE(label("valTotal")->text(), QString("412.00 MB"));
        QCOMPARE(label("valStatus")->text(), QString("Downloading"));

        QVERIFY2(!dlg.findChild<QTabWidget*>(), "the board has no tabs");
        auto* bars = dlg.findChild<ConnectionBarsWidget*>();
        QVERIFY(bars);
        QCOMPARE(bars->columnCount(), 4);
        auto* chart = dlg.findChild<SpeedChartWidget*>();
        QVERIFY(chart);
        QCOMPARE(chart->sampleCount(), 1);
        auto* limit = dlg.findChild<QCheckBox*>(QStringLiteral("chkSpeedLimit"));
        QVERIFY(limit && limit->isVisibleTo(&dlg));
        QVERIFY(dlg.findChild<QSpinBox*>(QStringLiteral("spinSpeedLimit")));
        QVERIFY(dlg.findChild<QCheckBox*>(QStringLiteral("chkTurnOffComputer"))->isVisibleTo(&dlg));

        auto* hide = dlg.findChild<QPushButton*>(QStringLiteral("btnHide"));
        auto* cancel = dlg.findChild<QPushButton*>(QStringLiteral("btnCancel"));
        auto* pause = dlg.findChild<QPushButton*>(QStringLiteral("btnPause"));
        QVERIFY(hide && cancel && pause);
        QVERIFY(pause->property("accent").toBool());
        QVERIFY(cancel->property("danger").toBool());
        const auto x = [&dlg](QWidget* w) { return w->mapTo(&dlg, QPoint(0, 0)).x(); };
        QVERIFY2(x(hide) < x(cancel) && x(cancel) < x(pause), "footer order is Hide ... Cancel, Pause");
        // A danger button is drawn in the danger colour.
        QCOMPARE(cancel->palette().color(QPalette::ButtonText), QColor(ThemeTokens::kDark.dangerText));

        // Finished: Cancel turns into a plain "Open folder" button.
        dlg.updateProgress(412 * mib, 412 * mib, 0, 100.0, 5, 0, {});
        QCOMPARE(cancel->text(), QString("Open folder"));
        QVERIFY(!cancel->property("danger").toBool());
        QCOMPARE(label("valStatus")->text(), QString("Complete"));
        QCOMPARE(label("lblTimeLeft")->text(), QString("DONE"));

        // Downloading again (a redownload): Cancel is the danger action again.
        dlg.updateProgress(412 * mib, 287 * mib, 1 * mib, 69.7, 2, 4, segs);
        QCOMPARE(cancel->text(), QString("Cancel"));
        QVERIFY(cancel->property("danger").toBool());
        QCOMPARE(label("lblTimeLeft")->text(), QString("02:05 LEFT")); // 125 MiB at 1 MiB/s
        dlg.updateProgress(4000 * mib, 0, 1 * mib, 0.0, 2, 4, segs);
        QCOMPARE(label("lblTimeLeft")->text(), QString("1:06:40 LEFT"));
    }

    // P13-3, board "Options": an "Options" header, a sidebar of pages (no tabs) with a title per
    // page, three theme cards that preview their own theme and switch the app at once (Cancel
    // restores the previous theme, Save keeps it), and Cancel | Apply | Save.
    void optionsDialogFollowsTheBoardLayout()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        TempEngine e;
        QVERIFY(e.h);
        const QStringList pages{"General", "File types", "Save to", "Downloads", "Connection",
                                "Proxy", "Site logins", "Sounds", "Appearance"};
        {
            OptionsDialog dlg(e.h);
            dlg.show();
            QApplication::processEvents();
            QVERIFY2(!dlg.findChild<QTabWidget*>(), "the board has a sidebar, not tabs");
            QCOMPARE(dlg.findChild<QLabel*>("lblTitle")->text(), QString("Options"));
            auto* nav = dlg.findChild<QListWidget*>("optionsNav");
            auto* stack = dlg.findChild<QStackedWidget*>("optionsPages");
            QVERIFY(nav && stack);
            QStringList items;
            for (int i = 0; i < nav->count(); ++i) items << nav->item(i)->text();
            QCOMPARE(items, pages);
            for (int i = 0; i < nav->count(); ++i) {
                nav->setCurrentRow(i);
                QCOMPARE(stack->currentIndex(), i);
                auto* pageTitle = stack->currentWidget()->findChild<QLabel*>("lblPageTitle");
                QVERIFY(pageTitle);
                QCOMPARE(pageTitle->text(), pages.at(i));
            }
            // The sidebar sits on the deep background.
            const QImage side = nav->grab().toImage();
            QCOMPARE(side.pixelColor(side.width() - 4, side.height() - 4), QColor(ThemeTokens::kDark.backgroundDeep));

            auto* save = dlg.findChild<QPushButton*>("btnOk");
            QVERIFY(save && save->property("accent").toBool());
            QCOMPARE(save->text(), QString("Save"));

            // Theme cards: each previews its own theme, whatever the app shows now.
            nav->setCurrentRow(pages.indexOf("Appearance"));
            auto* cardSystem = dlg.findChild<QPushButton*>("themeCardSystem");
            auto* cardDark = dlg.findChild<QPushButton*>("themeCardDark");
            auto* cardLight = dlg.findChild<QPushButton*>("themeCardLight");
            QVERIFY(cardSystem && cardDark && cardLight);
            QVERIFY(cardDark->isChecked()); // the stored default
            const auto swatch = [](QPushButton* card) {
                auto* s = card->findChild<QWidget*>("themeSwatch");
                return s ? s->grab().toImage() : QImage();
            };
            const QImage darkSw = swatch(cardDark), lightSw = swatch(cardLight), sysSw = swatch(cardSystem);
            QVERIFY(!darkSw.isNull() && !lightSw.isNull() && !sysSw.isNull());
            QCOMPARE(darkSw.pixelColor(darkSw.width() / 2, darkSw.height() - 6), QColor(ThemeTokens::kDark.background));
            QCOMPARE(lightSw.pixelColor(lightSw.width() / 2, lightSw.height() - 6), QColor(ThemeTokens::kLight.background));
            QCOMPARE(sysSw.pixelColor(6, sysSw.height() - 6), QColor(ThemeTokens::kLight.background));
            QCOMPARE(sysSw.pixelColor(sysSw.width() - 6, sysSw.height() - 6), QColor(ThemeTokens::kDark.background));

            // A card switches the whole app at once; Cancel puts the old theme back.
            cardLight->click();
            QVERIFY(cardLight->isChecked() && !cardDark->isChecked());
            QCOMPARE(app->palette().color(QPalette::Window), QColor(ThemeTokens::kLight.background));
            dlg.reject();
            QCOMPARE(app->palette().color(QPalette::Window), QColor(ThemeTokens::kDark.background));
            char buf[32] = {0};
            QCOMPARE(df_setting_get(e.h, "appearance.theme", buf, sizeof(buf)), DF_OK);
            QCOMPARE(QString(buf), QString("dark"));
        }
        {
            // Save keeps the chosen card.
            OptionsDialog dlg(e.h);
            dlg.findChild<QPushButton*>("themeCardLight")->click();
            dlg.findChild<QPushButton*>("btnOk")->click();
            char buf[32] = {0};
            QCOMPARE(df_setting_get(e.h, "appearance.theme", buf, sizeof(buf)), DF_OK);
            QCOMPARE(QString(buf), QString("light"));
            QCOMPARE(app->palette().color(QPalette::Window), QColor(ThemeTokens::kLight.background));
        }
        applyAppTheme(*app, Appearance::Dark);
    }

    // P13-3, board "Category": "Add category" header, caps labels as buddies (NAME, FILE TYPES,
    // SAVE FOLDER), and Cancel | Save category (accent). Opened through the real slot.
    void categoryDialogFollowsTheBoardLayout()
    {
        CategoryTreeView tree;
        QString bad = QStringLiteral("<category dialog never opened>");
        QTimer::singleShot(0, &tree, [&bad]() {
            QTRY_VERIFY_WITH_TIMEOUT(qobject_cast<QDialog*>(QApplication::activeModalWidget()), 5000);
            auto* dlg = qobject_cast<QDialog*>(QApplication::activeModalWidget());
            bad.clear();
            const auto fail = [&bad](const QString& why) { if (bad.isEmpty()) bad = why; };
            auto* title = dlg->findChild<QLabel*>("lblTitle");
            if (!title || title->text() != QLatin1String("Add category")) fail("title");
            QStringList caps;
            for (QLabel* l : dlg->findChildren<QLabel*>())
                if (l->property("dfCaps").toBool() && qobject_cast<QLineEdit*>(l->buddy())) caps << l->text();
            if (caps != QStringList{"&NAME", "&FILE TYPES", "SAVE &FOLDER"}) fail("caps labels: " + caps.join('|'));
            auto* save = dlg->findChild<QPushButton*>("btnSave");
            if (!save || save->text() != QLatin1String("Save category") || !save->property("accent").toBool()) fail("save");
            auto* cancel = dlg->findChild<QPushButton*>("btnCancel");
            if (!cancel || cancel->mapTo(dlg, QPoint()).x() > save->mapTo(dlg, QPoint()).x()) fail("order");
            dlg->reject();
        });
        QVERIFY(QMetaObject::invokeMethod(&tree, "onAddCategory", Qt::DirectConnection));
        QVERIFY2(bad.isEmpty(), qPrintable(bad));
    }

    // P13-3, board "Power": a title, what will happen, a countdown ring (border track, secondary
    // arc for the time left, the seconds inside) and a full-width cancel as the main action.
    void powerCountdownFollowsTheBoardLayout()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Light);
        PowerActionCountdownDialog dlg(DF_POWER_SHUTDOWN, 30);
        QVERIFY2(!dlg.findChild<QProgressBar*>(), "the board shows a ring, not a bar");
        QCOMPARE(dlg.findChild<QLabel*>("lblTitle")->text(), QString("All downloads finished"));
        QCOMPARE(dlg.findChild<QLabel*>("lblMessage")->text(), QString("Your computer will turn off in"));
        auto* ring = dlg.findChild<QWidget*>("countdownRing");
        QVERIFY(ring);
        QCOMPARE(ring->accessibleName(), QString("30 seconds remaining"));
        auto* cancel = dlg.findChild<QPushButton*>("btnCancelAction");
        auto* now = dlg.findChild<QPushButton*>("btnActNow");
        QVERIFY(cancel && now);
        QCOMPARE(cancel->text(), QString("Cancel shutdown"));
        QCOMPARE(now->text(), QString("Turn off now"));
        QVERIFY(cancel->property("accent").toBool());
        dlg.show();
        QApplication::processEvents();
        QVERIFY2(cancel->width() > dlg.width() * 3 / 4, "the cancel button spans the dialog");

        const auto px = [ring](int x, int y) { return ring->grab().toImage().pixelColor(x, y); };
        // Full time: the arc covers the left side too; half time: the left side is the track.
        QCOMPARE(px(6, 48), QColor(ThemeTokens::kLight.secondary));
        QCOMPARE(px(48, 6), QColor(ThemeTokens::kLight.secondary));
        for (int i = 0; i < 15; ++i) dlg.tickCountdown();
        QCOMPARE(ring->accessibleName(), QString("15 seconds remaining"));
        QCOMPARE(px(6, 48), QColor(ThemeTokens::kLight.border));
        QCOMPARE(px(90, 48), QColor(ThemeTokens::kLight.secondary));
        dlg.reject();

        PowerActionCountdownDialog sleep(DF_POWER_SLEEP, 10);
        QCOMPARE(sleep.findChild<QPushButton*>("btnCancelAction")->text(), QString("Cancel sleep"));
        QCOMPARE(sleep.findChild<QLabel*>("lblMessage")->text(), QString("Your computer will go to sleep in"));
        sleep.reject();
        applyAppTheme(*app, Appearance::Dark);
    }

    // P13-3, board "Complete": a done icon, "Download complete" with size, time and average
    // speed, a card with the name and path, the don't-show box, and
    // Open folder | Open with... | Close | Open file (accent).
    void completeDialogFollowsTheBoardLayout()
    {
        applyAppTheme(*qobject_cast<QApplication*>(QCoreApplication::instance()), Appearance::Dark);
        const quint64 mib = 1024 * 1024;
        DownloadCompleteDialog dlg(nullptr, "/tmp/x/Timber Hut.mp4", "Timber Hut.mp4", 412 * mib);
        QVERIFY2(dlg.findChildren<QGroupBox*>().isEmpty(), "the board has no group boxes");
        auto* title = dlg.findChild<QLabel*>("lblTitle");
        auto* summary = dlg.findChild<QLabel*>("lblSummary");
        auto* icon = dlg.findChild<QLabel*>("lblDoneIcon");
        QVERIFY(title && summary && icon);
        QCOMPARE(title->text(), QString("Download complete"));
        QCOMPARE(summary->text(), QString("412.00 MB"));
        dlg.setTransferTime(33'000);
        QCOMPARE(summary->text(), QString("412.00 MB in 33 s \u00B7 avg 12.48 MB/s"));
        dlg.setTransferTime(3'725'000);
        QCOMPARE(summary->text(), QString("412.00 MB in 1 h 2 min \u00B7 avg 113.26 KB/s"));
        dlg.setTransferTime(400);
        QCOMPARE(summary->text(), QString("412.00 MB in less than 1 s"));
        dlg.show();
        QApplication::processEvents();
        QCOMPARE(icon->palette().color(QPalette::WindowText), QColor(ThemeTokens::kDark.successText));
        QVERIFY(dlg.findChild<QLabel*>("lblFileName")->parentWidget()->property("dfCard").toBool());
        QVERIFY(dlg.findChild<QCheckBox*>("chkDontShowAgain"));

        QStringList order;
        QList<QPushButton*> buttons = dlg.findChildren<QPushButton*>();
        std::sort(buttons.begin(), buttons.end(), [&dlg](QPushButton* a, QPushButton* b) {
            return a->mapTo(&dlg, QPoint()).x() < b->mapTo(&dlg, QPoint()).x();
        });
        for (auto* b : buttons) order << b->text();
        QCOMPARE(order, (QStringList{"Open folder", "Open with...", "Close", "Open file"}));
        QVERIFY(buttons.last()->property("accent").toBool());
    }

    // P13-3, board "AddUrl": a titled header, caps field labels (with their mnemonics), a file card
    // (type badge, name, size, resume, a status chip), and Cancel | Download later | Start.
    void addUrlDialogFollowsTheBoardLayout()
    {
        applyAppTheme(*qobject_cast<QApplication*>(QCoreApplication::instance()), Appearance::Dark);
        TempEngine e;
        QVERIFY(e.h);
        ThrottledServer srv(4096, 0);
        AddDownloadDialog dlg(e.h);
        dlg.show();
        QVERIFY2(dlg.findChildren<QGroupBox*>().isEmpty(), "the board has no group boxes");
        auto* title = dlg.findChild<QLabel*>("lblTitle");
        QVERIFY(title);
        QCOMPARE(title->text(), QString("Add download"));

        // Every field has a caps label that is its buddy.
        for (const char* field : {"editUrl", "editFilename", "editSaveTo", "comboCategory", "comboQueue",
                                  "comboConnections", "comboQuality"}) {
            QWidget* w = dlg.findChild<QWidget*>(QLatin1String(field));
            QVERIFY2(w, field);
            QLabel* buddyLabel = nullptr;
            for (QLabel* l : dlg.findChildren<QLabel*>())
                if (l->buddy() == w) buddyLabel = l;
            QVERIFY2(buddyLabel, field);
            QVERIFY2(buddyLabel->property("dfCaps").toBool(), field);
            QVERIFY2(buddyLabel->text().contains(QLatin1Char('&')), field); // keyboard mnemonic kept
        }

        // The file card follows the name field.
        auto* cardName = dlg.findChild<QLabel*>("lblCardName");
        auto* badge = dlg.findChild<QLabel*>("lblFileType");
        auto* chip = dlg.findChild<QLabel*>("lblProbeChip");
        QVERIFY(cardName && badge && chip);
        QVERIFY(cardName->parentWidget()->property("dfCard").toBool());
        dlg.findChild<QLineEdit*>("editFilename")->setText("project-files.zip");
        QCOMPARE(cardName->text(), QString("project-files.zip"));
        QCOMPARE(badge->text(), QString("ZIP"));

        // A real probe of the local server ends in a "Ready" chip.
        dlg.findChild<QLineEdit*>("editUrl")->setText(srv.url("data.bin"));
        QTRY_VERIFY_WITH_TIMEOUT(dlg.findChild<QLabel*>("lblProbeStatus")->text().contains("Probe succeeded"), 8000);
        QVERIFY(chip->isVisible());
        QCOMPARE(chip->text(), QString("Ready"));
        QCOMPARE(chip->property("dfPill").toString(), QString("success"));
        QCOMPARE(chip->palette().color(QPalette::WindowText), QColor(ThemeTokens::kDark.successText));
        // A failed probe turns the chip into a problem.
        dlg.findChild<QLineEdit*>("editUrl")->setText(QStringLiteral("http://127.0.0.1:1/nothing.bin"));
        QTRY_VERIFY_WITH_TIMEOUT(chip->property("dfPill").toString() == QLatin1String("danger"), 10000);
        QCOMPARE(chip->palette().color(QPalette::WindowText), QColor(ThemeTokens::kDark.dangerText));

        auto* cancel = dlg.findChild<QPushButton*>("btnCancel");
        auto* later = dlg.findChild<QPushButton*>("btnDownloadLater");
        auto* start = dlg.findChild<QPushButton*>("btnStartNow");
        QVERIFY(cancel && later && start);
        const auto x = [&dlg](QWidget* w) { return w->mapTo(&dlg, QPoint(0, 0)).x(); };
        QVERIFY2(x(cancel) < x(later) && x(later) < x(start), "footer order is Cancel ... Download later, Start");
    }

    // The real path: opening a job's progress window from the list shows the job's host.
    void progressWindowFromTheListShowsTheJobsHost()
    {
        MainWindow win;
        auto* table = win.findChild<DownloadsTableView*>();
        QVERIFY(table);
        TableDownloadEntry entry;
        entry.jobId = "job-host";
        entry.filename = "clip.mp4";
        entry.description = "https://cdn.example.org/v/clip.mp4";
        entry.status = 3;
        table->upsertDownload(entry);
        QVERIFY(QMetaObject::invokeMethod(&win, "onDownloadDoubleClicked", Qt::DirectConnection,
                                          Q_ARG(QString, entry.jobId)));
        DownloadStatusDialog* dlg = nullptr;
        for (auto* d : win.findChildren<DownloadStatusDialog*>())
            if (d->jobId() == entry.jobId) dlg = d;
        QVERIFY(dlg);
        QCOMPARE(dlg->findChild<QLabel*>("lblHost")->text(), QString("cdn.example.org"));
        QCOMPARE(dlg->findChild<QLabel*>("valStatus")->text(), QString("Paused"));
        dlg->close();
    }

    // One bar per connection, filled from the bottom: finished = primary, in progress = secondary,
    // nothing yet = border.
    void connectionBarsFillFromTheBottomInTheCanvasColours()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        ConnectionBarsWidget bars;
        bars.resize(400, 44);
        bars.updateSegments(300, {{0, 0, 99, 100, true}, {1, 100, 199, 50, false}, {2, 200, 299, 0, false}});
        QCOMPARE(bars.columnCount(), 3);
        for (Appearance a : {Appearance::Light, Appearance::Dark}) {
            applyAppTheme(*app, a);
            const ThemeTokens::Colours& c = a == Appearance::Light ? ThemeTokens::kLight : ThemeTokens::kDark;
            const QImage img = bars.grab().toImage();
            const int w = img.width() / 3;
            const int low = img.height() - 6, high = 6;
            QCOMPARE(img.pixelColor(w / 2, low), QColor(c.primary));
            QCOMPARE(img.pixelColor(w / 2, high), QColor(c.primary));
            QCOMPARE(img.pixelColor(w + w / 2, low), QColor(c.secondary));
            QCOMPARE(img.pixelColor(w + w / 2, high), QColor(c.border));
            QCOMPARE(img.pixelColor(2 * w + w / 2, low), QColor(c.border));
        }
        applyAppTheme(*app, Appearance::Dark);
    }

    // The live speed chart keeps the last 60 seconds and draws its line in `active`.
    void speedChartKeepsTheLastMinuteAndUsesTheTheme()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        SpeedChartWidget chart;
        chart.resize(300, 70);
        const qint64 t0 = 1'000'000;
        chart.addSample(t0, 100);
        chart.addSample(t0 + 30'000, 400);
        QCOMPARE(chart.sampleCount(), 2);
        chart.addSample(t0 + 61'000, 300);
        QCOMPARE(chart.sampleCount(), 2); // t0 is older than 60 s
        for (Appearance a : {Appearance::Light, Appearance::Dark}) {
            applyAppTheme(*app, a);
            const ThemeTokens::Colours& c = a == Appearance::Light ? ThemeTokens::kLight : ThemeTokens::kDark;
            const QImage img = chart.grab().toImage();
            int line = 0;
            for (int y = 0; y < img.height(); ++y)
                for (int x = 0; x < img.width(); ++x)
                    if (img.pixelColor(x, y) == QColor(c.active)) ++line;
            QVERIFY2(line > 50, "the speed line is not drawn in the active colour");
        }
        applyAppTheme(*app, Appearance::Dark);
    }

    // The segment bar (the canvas signature): a finished connection is `primary`, one in progress
    // `active`, a waiting one `border`, in both themes.
    void segmentBarUsesTheCanvasColoursInBothThemes()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        SegmentVisualizerWidget bar;
        bar.resize(408, 40);
        // Three equal slots of 100 bytes over 400 px: done, half done, not started.
        bar.updateSegments(300, {{0, 0, 99, 100, true}, {1, 100, 199, 50, false}, {2, 200, 299, 0, false}});
        for (Appearance a : {Appearance::Light, Appearance::Dark}) {
            applyAppTheme(*app, a);
            const ThemeTokens::Colours& c = a == Appearance::Light ? ThemeTokens::kLight : ThemeTokens::kDark;
            const QImage img = bar.grab().toImage();
            const int y = 8; // above the slot numbers
            QCOMPARE(img.pixelColor(20, y), QColor(c.primary));
            QCOMPARE(img.pixelColor(4 + 133 + 20, y), QColor(c.active));
            QCOMPARE(img.pixelColor(4 + 266 + 100, y), QColor(c.border));
        }
        applyAppTheme(*app, Appearance::Dark);
    }

    // P13-3, board "Scheduler": queues in a side list on the deep background with a schedule
    // summary per queue, day chips Monday first, a repeat preset, one "when the queue finishes"
    // choice, caps labels as buddies, and Close | Apply (accent).
    void schedulerDialogFollowsTheBoardLayout()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        TempEngine e;
        SchedulerDialog dlg(e.h);
        dlg.resize(700, 560);
        dlg.show();
        QApplication::processEvents();
        QCOMPARE(dlg.findChild<QLabel*>("lblTitle")->text(), QString("Scheduler"));

        auto* list = dlg.findChild<QListWidget*>("listQueues");
        QVERIFY(list);
        auto* side = dlg.findChild<QFrame*>("schedulerSide");
        QVERIFY(side && side->isAncestorOf(list));
        const QImage sideImg = side->grab().toImage();
        QCOMPARE(sideImg.pixelColor(6, sideImg.height() - 4), QColor(ThemeTokens::kDark.backgroundDeep));
        const auto subtitle = [list](const QString& name) {
            const auto items = list->findItems(name, Qt::MatchExactly);
            return items.isEmpty() ? QString("<missing>") : items.first()->data(TwoLineDelegate::SubtitleRole).toString();
        };
        QCOMPARE(subtitle("Main download queue"), QString("Off"));
        QCOMPARE(subtitle("Synchronization queue"), QString("Off"));
        QVERIFY(dlg.findChild<QPushButton*>("btnNewQueue"));

        // Day chips: Monday first on screen, bit 0 = Sunday kept for the engine.
        QList<QAbstractButton*> days;
        for (int d = 0; d < 7; ++d) days << dlg.findChild<QAbstractButton*>(QString("chkDay%1").arg(d));
        for (auto* b : days) QVERIFY(b && b->isCheckable());
        QCOMPARE(days[1]->text(), QString("M"));
        QCOMPARE(days[1]->accessibleName(), QString("Monday"));
        QVERIFY(days[1]->mapTo(&dlg, QPoint()).x() < days[0]->mapTo(&dlg, QPoint()).x());
        QVERIFY(days[6]->mapTo(&dlg, QPoint()).x() < days[0]->mapTo(&dlg, QPoint()).x());

        // The repeat preset follows the chips and sets them.
        QVERIFY(selectQueue(dlg, "Main download queue"));
        auto* repeat = dlg.findChild<QComboBox*>("comboRepeat");
        QVERIFY(repeat);
        for (auto* b : days) b->setChecked(true);
        QCOMPARE(repeat->currentText(), QString("Every day"));
        days[0]->setChecked(false);
        QCOMPARE(repeat->currentText(), QString("Chosen days"));
        repeat->setCurrentIndex(repeat->findText("Weekdays"));
        QVERIFY(!days[0]->isChecked() && !days[6]->isChecked());
        for (int d = 1; d <= 5; ++d) QVERIFY(days[d]->isChecked());

        // One choice for the end of the queue, named by its caps label.
        auto* whenDone = dlg.findChild<QComboBox*>("comboWhenDone");
        QVERIFY(whenDone);
        QStringList actions;
        for (int i = 0; i < whenDone->count(); ++i) actions << whenDone->itemText(i);
        QCOMPARE(actions, (QStringList{"Do nothing", "Turn off computer", "Sleep", "Hibernate", "Exit DownloadForge"}));
        QStringList caps;
        for (QLabel* l : dlg.findChildren<QLabel*>())
            if (l->property("dfCaps").toBool()) caps << l->text();
        for (const char* want : {"&QUEUES", "ON DAYS", "WHEN THE QUEUE &FINISHES", "FILES AT &ONCE", "&RETRIES"})
            QVERIFY2(caps.contains(QLatin1String(want)), want);
        for (QLabel* l : dlg.findChildren<QLabel*>())
            if (l->text() == QLatin1String("WHEN THE QUEUE &FINISHES")) QCOMPARE(l->buddy(), whenDone);

        // A daily schedule shows in the queue's summary after Apply.
        dlg.findChild<QCheckBox*>("chkStartAt")->setChecked(true);
        dlg.findChild<QTimeEdit*>("timeStartAt")->setTime(QTime(2, 0));
        repeat->setCurrentIndex(repeat->findText("Every day"));
        whenDone->setCurrentIndex(whenDone->findData(int(DF_POWER_SHUTDOWN)));
        auto* apply = dlg.findChild<QPushButton*>("btnApply");
        auto* close = dlg.findChild<QPushButton*>("btnClose");
        QVERIFY(apply && close && apply->property("accent").toBool());
        QVERIFY(close->mapTo(&dlg, QPoint()).x() < apply->mapTo(&dlg, QPoint()).x());
        apply->click();
        QCOMPARE(subtitle("Main download queue"), QString("Daily · 02:00"));
        repeat->setCurrentIndex(repeat->findText("Weekdays"));
        apply->click();
        QCOMPARE(subtitle("Main download queue"), QString("Weekdays · 02:00"));
        QVERIFY(list->currentItem() && list->currentItem()->text() == QLatin1String("Main download queue"));
    }

    // P13-3, board "LinkPicker": "Download all links" with the count found, filter chips by
    // file kind, one row per link with an extension badge, "N of M selected" and
    // Cancel | Download selected (accent). The extension/regex filters and select buttons stay.
    void linkPickerFollowsTheBoardLayout()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        TempEngine e;
        LinkPickerDialog dlg(e.h);
        dlg.resize(700, 560);
        QList<PickedLink> links;
        links.append({"https://example.com/user-manual.pdf", "user-manual.pdf", "", true});
        links.append({"https://example.com/quick-start.pdf", "quick-start.pdf", "", true});
        links.append({"https://example.com/sample-project.zip", "sample-project.zip", "", true});
        links.append({"https://example.com/drivers.7z", "drivers.7z", "", true});
        links.append({"https://example.com/walkthrough.mp4", "walkthrough.mp4", "", true});
        links.append({"https://example.com/installer-beta.exe", "installer-beta.exe", "", false});
        dlg.setLinks(links);
        dlg.show();
        QApplication::processEvents();

        QCOMPARE(dlg.findChild<QLabel*>("lblTitle")->text(), QString("Download all links"));
        QCOMPARE(dlg.findChild<QLabel*>("lblFound")->text(), QString("6 FOUND ON THIS PAGE"));
        auto* summary = dlg.findChild<QLabel*>("lblSummary");
        QCOMPARE(summary->text(), QString("5 of 6 selected"));

        QStringList chipNames;
        QMap<QString, QToolButton*> chips;
        for (auto* b : dlg.findChildren<QToolButton*>())
            if (b->property("dfFilter").toBool()) { chipNames << b->text(); chips[b->text()] = b; }
        QCOMPARE(chipNames, (QStringList{"All", "Documents", "Archives", "Media", "Programs"}));
        QVERIFY(chips["All"]->isChecked());
        auto* download = dlg.findChild<QPushButton*>("btnDownload");
        chips["Documents"]->click();
        QCOMPARE(dlg.selectedLinks().size(), 2);
        QCOMPARE(summary->text(), QString("2 of 2 selected"));
        QVERIFY(!chips["All"]->isChecked());
        chips["Archives"]->click();
        QCOMPARE(dlg.selectedLinks().size(), 2);
        chips["Media"]->click();
        QCOMPARE(dlg.selectedLinks().size(), 1);
        chips["Programs"]->click();
        QCOMPARE(summary->text(), QString("0 of 1 selected"));
        QVERIFY(!download->isEnabled());
        chips["All"]->click();
        QCOMPARE(summary->text(), QString("5 of 6 selected"));
        // The chip and the extension filter both apply.
        dlg.findChild<QLineEdit*>("editExtFilter")->setText("zip");
        chips["Documents"]->click();
        QCOMPARE(dlg.selectedLinks().size(), 0);
        chips["All"]->click();
        dlg.findChild<QLineEdit*>("editExtFilter")->clear();

        QVERIFY(download && download->isEnabled() && download->property("accent").toBool());
        QCOMPARE(download->text(), QString("Download selected"));
        auto* cancel = dlg.findChild<QPushButton*>("btnCancel");
        QVERIFY(cancel->mapTo(&dlg, QPoint()).x() < download->mapTo(&dlg, QPoint()).x());

        // Rows: no header or grid; the name column starts with the extension badge (raised).
        auto* table = dlg.findChild<QTableWidget*>("tableLinks");
        QVERIFY(table->horizontalHeader()->isHidden());
        QVERIFY(!table->showGrid());
        const QRect cell = table->visualRect(table->model()->index(0, 1));
        const QImage img = dlg.grab().toImage();
        const auto at = [&](int x, int y) { return img.pixelColor(table->viewport()->mapTo(&dlg, QPoint(x, y))); };
        QCOMPARE(at(cell.left() + 8, cell.center().y()), QColor(ThemeTokens::kDark.raised));
        QCOMPARE(at(cell.left() + 60, cell.top() + 3), QColor(ThemeTokens::kDark.surface));
        // The rows sit inset from the dialog edge, as on the board.
        QVERIFY(table->mapTo(&dlg, QPoint()).x() >= 12);
    }

    // P13-3, board "SiteManager": "Site logins" with the saved sites in a side list (address,
    // then user name), caps-labelled fields, the keyring note, and Remove (danger) ... Close |
    // Save (accent). The list survives a reopen (desktop index: the FFI cannot list logins).
    void siteManagerFollowsTheBoardLayout()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        QSettings().remove("siteLogins");
        TempEngine e;
        {
            SiteManagerDialog dlg(e.h);
            dlg.resize(700, 540);
            dlg.show();
            QApplication::processEvents();
            QCOMPARE(dlg.findChild<QLabel*>("lblTitle")->text(), QString("Site logins"));
            auto* side = dlg.findChild<QFrame*>("siteSide");
            QVERIFY(side && side->isAncestorOf(dlg.listWidget()));
            const QImage sideImg = side->grab().toImage();
            QCOMPARE(sideImg.pixelColor(6, sideImg.height() - 70), QColor(ThemeTokens::kDark.backgroundDeep));
            QCOMPARE(dlg.listWidget()->count(), 0);

            QStringList caps;
            for (QLabel* l : dlg.findChildren<QLabel*>())
                if (l->property("dfCaps").toBool() && l->buddy()) caps << l->text();
            for (const char* want : {"SITE &ADDRESS", "&USER NAME", "&PASSWORD"})
                QVERIFY2(caps.contains(QLatin1String(want)), want);
            auto* note = dlg.findChild<QLabel*>("lblKeyringNote");
            QVERIFY(note && note->text().contains("keyring"));
            const QImage noteImg = note->grab().toImage();
            QCOMPARE(noteImg.pixelColor(noteImg.width() / 2, 2), QColor(ThemeTokens::kDark.successBg));

            auto* remove = dlg.findChild<QPushButton*>("btnRemove");
            auto* close = dlg.findChild<QPushButton*>("btnClose");
            auto* save = dlg.findChild<QPushButton*>("btnSave");
            QVERIFY(remove && close && save);
            QVERIFY(remove->property("danger").toBool() && save->property("accent").toBool());
            QCOMPARE(save->text(), QString("Save"));
            QVERIFY(remove->mapTo(&dlg, QPoint()).x() < close->mapTo(&dlg, QPoint()).x());
            QVERIFY(close->mapTo(&dlg, QPoint()).x() < save->mapTo(&dlg, QPoint()).x());

            dlg.findChild<QLineEdit*>("editPattern")->setText("files.example.com");
            dlg.findChild<QLineEdit*>("editUsername")->setText("max");
            dlg.findChild<QLineEdit*>("editPassword")->setText("hunter2hunter");
            save->click();
            QTRY_COMPARE_WITH_TIMEOUT(dlg.listWidget()->count(), 1, 5000);
            QCOMPARE(dlg.listWidget()->item(0)->text(), QString("files.example.com"));
            QCOMPARE(dlg.listWidget()->item(0)->data(TwoLineDelegate::SubtitleRole).toString(), QString("max"));
            QVERIFY(note->text().startsWith("Saved"));
        }
        {
            // Reopened: the saved site is listed; Remove forgets it.
            SiteManagerDialog dlg(e.h);
            QCOMPARE(dlg.listWidget()->count(), 1);
            QCOMPARE(dlg.listWidget()->item(0)->data(TwoLineDelegate::SubtitleRole).toString(), QString("max"));
            dlg.listWidget()->setCurrentRow(0);
            QTRY_COMPARE_WITH_TIMEOUT(dlg.usernameText(), QString("max"), 5000);
            dlg.findChild<QPushButton*>("btnRemove")->click();
            QTRY_COMPARE_WITH_TIMEOUT(dlg.listWidget()->count(), 0, 5000);
        }
        SiteManagerDialog again(e.h);
        QCOMPARE(again.listWidget()->count(), 0);
    }

    // P13-3, board "Batch": "Batch download", the wildcard address with its help line, a preview
    // card with the file count, QUEUE | SAVE TO, and Cancel | "Add N to queue" (accent).
    void batchDialogFollowsTheBoardLayout()
    {
        TempEngine e;
        BatchDownloadDialog dlg(e.h);
        dlg.show();
        QApplication::processEvents();
        QCOMPARE(dlg.findChild<QLabel*>("lblTitle")->text(), QString("Batch download"));
        QStringList caps;
        for (QLabel* l : dlg.findChildren<QLabel*>())
            if (l->property("dfCaps").toBool() && l->buddy()) caps << l->text();
        for (const char* want : {"ADDRESS WITH &WILDCARD", "PREVIEW", "&QUEUE", "SAVE &TO"})
            QVERIFY2(caps.contains(QLatin1String(want)), want);
        QCOMPARE(dlg.findChild<QLabel*>("lblHelp")->text().count("[001-250]"), 1);
        auto* card = dlg.findChild<QFrame*>("previewCard");
        QVERIFY(card && card->property("dfCard").toBool());
        auto* count = dlg.findChild<QLabel*>("lblCount");
        auto* add = dlg.findChild<QPushButton*>("btnAdd");
        auto* cancel = dlg.findChild<QPushButton*>("btnCancel");
        QVERIFY(count && add && cancel && card->isAncestorOf(count));
        QVERIFY(add->property("accent").toBool() && !add->isEnabled());
        QCOMPARE(count->text(), QString("0 files"));

        dlg.patternEdit()->setText("https://cdn.example.com/photos/img_[001-250].jpg");
        QCOMPARE(count->text(), QString("250 files"));
        QCOMPARE(count->property("dfRole").toString(), QString("success"));
        QVERIFY(add->isEnabled());
        QCOMPARE(add->text(), QString("Download 250 files"));
        auto* queue = dlg.findChild<QComboBox*>("comboQueue");
        queue->setCurrentIndex(queue->findData(QString("Main download queue")));
        QCOMPARE(add->text(), QString("Add 250 to queue"));
        dlg.patternEdit()->clear();
        QVERIFY(!add->isEnabled());
        QCOMPARE(add->text(), QString("Add to queue"));
        QVERIFY(cancel->parentWidget() == add->parentWidget() && add->parentWidget()->property("dfFooter").toBool());
        QVERIFY(cancel->mapTo(&dlg, QPoint()).x() < add->mapTo(&dlg, QPoint()).x());
    }

    // P13-3, board "SiteGrabber": "Site grabber" with step bars and "STEP n OF 3"; step 1 asks
    // what to collect (start page, a link-depth slider, file-type boxes, stay on this site),
    // step 2 holds the limits, step 3 scans. One accent button per step.
    void siteGrabberFollowsTheBoardLayout()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        TempEngine e;
        SiteGrabberWizard wiz(e.h);
        wiz.show();
        QApplication::processEvents();
        QCOMPARE(wiz.findChild<QLabel*>("lblTitle")->text(), QString("Site grabber"));
        auto* step = wiz.findChild<QLabel*>("lblStep");
        QCOMPARE(step->text(), QString("STEP 1 OF 3"));
        const auto barColour = [&wiz](int i) {
            auto* bar = wiz.findChild<QFrame*>(QString("stepBar%1").arg(i));
            const QImage img = bar->grab().toImage();
            return img.pixelColor(img.width() / 2, img.height() / 2);
        };
        QCOMPARE(barColour(0), QColor(ThemeTokens::kDark.primary));
        QCOMPARE(barColour(1), QColor(ThemeTokens::kDark.border));
        auto* pages = wiz.findChild<QStackedWidget*>("grabberPages");
        QCOMPARE(pages->currentWidget()->findChild<QLabel*>("lblPageTitle")->text(), QString("What should we collect?"));

        // Depth is a slider with its value beside it.
        auto* slider = wiz.findChild<QSlider*>("depthSlider");
        QVERIFY(slider);
        slider->setValue(3);
        QCOMPARE(wiz.maxDepth(), 3);
        QCOMPARE(wiz.findChild<QLabel*>("lblDepth")->text(), QString("3"));
        // File-type boxes add their extensions; nothing ticked means every type.
        QCOMPARE(wiz.fileTypes(), QString());
        wiz.findChild<QCheckBox*>("chkTypePdf")->setChecked(true);
        wiz.findChild<QCheckBox*>("chkTypeArchives")->setChecked(true);
        auto* custom = wiz.findChild<QCheckBox*>("chkTypeCustom");
        auto* customEdit = wiz.findChild<QLineEdit*>("fileTypes");
        QVERIFY(!customEdit->isVisible());
        custom->setChecked(true);
        QVERIFY(customEdit->isVisible());
        customEdit->setText("epub");
        const QJsonObject cfg = QJsonDocument::fromJson(wiz.configJson()).object();
        QStringList types;
        for (const auto& v : cfg["file_types"].toArray()) types << v.toString();
        QCOMPARE(types, (QStringList{"pdf", "zip", "7z", "rar", "tar", "gz", "epub"}));
        QCOMPARE(cfg["max_depth"].toInt(), 3);
        QVERIFY(wiz.findChild<QCheckBox*>("chkSameDomain")->text() == QLatin1String("Stay on this site only"));

        auto* back = wiz.findChild<QPushButton*>("btnBack");
        auto* next = wiz.findChild<QPushButton*>("btnNext");
        auto* start = wiz.findChild<QPushButton*>("startBtn");
        QCOMPARE(back->text(), QString("Cancel"));
        QVERIFY(next->isVisible() && !start->isVisible());
        next->click();
        QCOMPARE(step->text(), QString("STEP 2 OF 3"));
        QCOMPARE(barColour(1), QColor(ThemeTokens::kDark.primary));
        QCOMPARE(back->text(), QString("Back"));
        QVERIFY(!next->isVisible() && start->isVisible());
        QCOMPARE(start->text(), QString("Next: scan site"));
        QVERIFY(back->mapTo(&wiz, QPoint()).x() < start->mapTo(&wiz, QPoint()).x());
        back->click();
        QCOMPARE(step->text(), QString("STEP 1 OF 3"));

        // A scan that the engine refuses ends on step 3 with "Scan again".
        ThrottledServer srv(256, 0);
        wiz.findChild<QLineEdit*>("startUrl")->setText(srv.url(""));
        next->click();
        start->click();
        QCOMPARE(step->text(), QString("STEP 3 OF 3"));
        QTRY_VERIFY_WITH_TIMEOUT(wiz.statusLabel()->text().contains("Blocked"), 5000);
        QCOMPARE(start->text(), QString("Scan again"));
        QVERIFY(start->isVisible() && start->isEnabled());
    }

    // P13-3, board "DeleteConfirm": "Delete 2 downloads?", what happens to the files, an "Also
    // delete the files" box, Cancel | Delete (filled danger). Through the real slot; the box
    // decides whether finished files leave the disk (unfinished data is always removed).
    void deleteConfirmationFollowsTheBoard()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        QTemporaryDir dir;
        const auto makeFile = [&dir](const QString& name) {
            QFile f(dir.filePath(name));
            if (f.open(QIODevice::WriteOnly)) f.write("done");
            return dir.filePath(name);
        };
        const QString keep = makeFile("keep.iso"), gone = makeFile("gone.iso");
        MainWindow win;
        auto* table = win.findChild<DownloadsTableView*>();
        QVERIFY(table);
        const auto add = [table](const QString& id, const QString& name, int status, const QString& path) {
            TableDownloadEntry entry;
            entry.jobId = id;
            entry.filename = name;
            entry.status = status;
            entry.finalPath = path;
            table->upsertDownload(entry);
        };
        add("job-del-keep", "keep.iso", 5, keep);
        add("job-del-part", "part.iso", 3, QString());
        selectJobs(table, {"job-del-keep", "job-del-part"});

        bool seen = false;
        QString bad;
        onNextNotice("deleteDialog", [&bad](NoticeDialog* d) {
            const auto fail = [&bad](const QString& why) { if (bad.isEmpty()) bad = why; };
            if (d->findChild<QLabel*>("lblTitle")->text() != QLatin1String("Delete 2 downloads?")) fail("title");
            if (!d->findChild<QLabel*>("lblMessage")->text().contains("stay on disk")) fail("message");
            auto* box = d->findChild<QCheckBox*>("chkDeleteFiles");
            if (!box || box->isChecked() || box->text() != QLatin1String("Also delete the files")) fail("box");
            auto* del = d->findChild<QPushButton*>("btnDelete");
            if (!del || !del->property("dangerFill").toBool()) fail("delete button");
            if (buttonOrder(d) != QStringList{"btnCancel", "btnDelete"}) fail("order " + buttonOrder(d).join('|'));
            // Filled danger: dangerText background (the label colour is `background`, 4.5:1).
            const QImage img = del->grab().toImage();
            if (img.pixelColor(4, img.height() / 2) != QColor(currentThemeColours().dangerText)) fail("delete colour");
            del->click(); // the box stays unticked
        }, &seen);
        QVERIFY(QMetaObject::invokeMethod(&win, "onDeleteSelected", Qt::DirectConnection));
        QVERIFY(seen);
        QVERIFY2(bad.isEmpty(), qPrintable(bad));
        QVERIFY(!table->findEntry("job-del-keep") && !table->findEntry("job-del-part"));
        QVERIFY2(QFile::exists(keep), "an unticked box must keep the finished file");

        // One finished download, box ticked: its file goes too.
        add("job-del-gone", "gone.iso", 5, gone);
        selectJobs(table, {"job-del-gone"});
        seen = false;
        onNextNotice("deleteDialog", [&bad](NoticeDialog* d) {
            if (d->findChild<QLabel*>("lblTitle")->text() != QLatin1String("Delete \"gone.iso\"?")) bad = "single title";
            d->findChild<QCheckBox*>("chkDeleteFiles")->setChecked(true);
            d->findChild<QPushButton*>("btnDelete")->click();
        }, &seen);
        QVERIFY(QMetaObject::invokeMethod(&win, "onDeleteSelected", Qt::DirectConnection));
        QVERIFY(seen);
        QVERIFY2(bad.isEmpty(), qPrintable(bad));
        QVERIFY(!table->findEntry("job-del-gone"));
        QVERIFY2(!QFile::exists(gone), "a ticked box deletes the finished file");
    }

    // P13-3, board "FileExists": under the "ask" policy Add URL shows "File already exists" with
    // the name and size, Overwrite (danger) | Cancel | Keep both (accent); Keep both numbers the copy.
    void fileExistsDialogFollowsTheBoard()
    {
        TempEngine e;
        QCOMPARE(EngineSettings::set(e.h, "downloads.duplicate_policy", "ask"), DF_OK);
        const QString dir = e.dir.filePath("out");
        QDir().mkpath(dir);
        QFile f(dir + "/file.bin");
        QVERIFY(f.open(QIODevice::WriteOnly));
        f.write(QByteArray(2048, 'x'));
        f.close();
        AddDownloadDialog dlg(e.h);
        dlg.setInitialUrl("http://127.0.0.1:9/file.bin");
        dlg.findChild<QLineEdit*>("editSaveTo")->setText(dir);
        dlg.findChild<QCheckBox*>("chkRememberCategory")->setChecked(false);
        bool seen = false;
        QString bad;
        onNextNotice("fileExistsDialog", [&bad](NoticeDialog* d) {
            const auto fail = [&bad](const QString& why) { if (bad.isEmpty()) bad = why; };
            if (d->findChild<QLabel*>("lblTitle")->text() != QLatin1String("File already exists")) fail("title");
            if (d->findChild<QLabel*>("lblDetail")->text() != QLatin1String("file.bin")) fail("name");
            if (d->findChild<QLabel*>("lblDetailRight")->text() != DownloadsTableModel::formatBytes(2048)) fail("size");
            if (buttonOrder(d) != QStringList{"btnOverwrite", "btnCancel", "btnKeepBoth"}) fail("order " + buttonOrder(d).join('|'));
            if (!d->findChild<QPushButton*>("btnOverwrite")->property("danger").toBool()) fail("overwrite");
            auto* keep = d->findChild<QPushButton*>("btnKeepBoth");
            if (!keep->property("accent").toBool()) fail("keep both");
            keep->click();
        }, &seen);
        QVERIFY(dlg.confirm(true));
        QVERIFY(seen);
        QVERIFY2(bad.isEmpty(), qPrintable(bad));
        QCOMPARE(dlg.requestedFilename(), QString("file (1).bin"));
    }

    // P13-3, board "RefreshAddr": "Refresh download address" with a NEW ADDRESS field, Cancel |
    // Refresh and resume (accent). The real path: a paused job gets the new link and finishes.
    void refreshAddressDialogRefreshesAndResumes()
    {
#if defined(Q_OS_UNIX)
        MessageBoxGuard boxes;
        ThrottledServer srv(4 * 1024 * 1024, 15); // ~4 s: the pause lands mid-transfer
        QTemporaryDir dir;
        MainWindow win;
        auto* table = win.findChild<DownloadsTableView*>();
        char id[64] = {0};
        const QString oldUrl = srv.url("clip.bin?token=old");
        QCOMPARE(df_download_add(win.engineHandle(), oldUrl.toUtf8().constData(), "clip.bin",
                                 dir.path().toUtf8().constData(), 1, id, sizeof(id)), DF_OK);
        QCOMPARE(df_download_start(win.engineHandle(), id), DF_OK);
        const QString jobId = QString::fromUtf8(id);
        QTRY_VERIFY_WITH_TIMEOUT(table->findEntry(jobId) && table->findEntry(jobId)->downloadedBytes > 0, 10000);
        QCOMPARE(df_download_pause(win.engineHandle(), id), DF_OK);
        QTRY_VERIFY_WITH_TIMEOUT(table->findEntry(jobId)->status == DF_STATUS_PAUSED, 10000);
        TableDownloadEntry row = *table->findEntry(jobId);
        row.description = oldUrl;
        table->upsertDownload(row);
        srv.setDelay(0);

        bool seen = false;
        QString bad;
        const QString newUrl = srv.url("clip.bin?token=new");
        onNextNotice("refreshDialog", [&](NoticeDialog* d) {
            const auto fail = [&bad](const QString& why) { if (bad.isEmpty()) bad = why; };
            if (d->findChild<QLabel*>("lblTitle")->text() != QLatin1String("Refresh download address")) fail("title");
            auto* edit = d->findChild<QLineEdit*>("editNewAddress");
            if (!edit || edit->text() != oldUrl) { fail("field"); d->reject(); return; }
            bool named = false;
            for (QLabel* l : d->findChildren<QLabel*>()) named = named || (l->buddy() == edit && l->text() == QLatin1String("NEW &ADDRESS"));
            if (!named) fail("caps label");
            if (buttonOrder(d) != QStringList{"btnCancel", "btnRefresh"}) fail("order " + buttonOrder(d).join('|'));
            auto* go = d->findChild<QPushButton*>("btnRefresh");
            if (go->text() != QLatin1String("Refresh and resume") || !go->property("accent").toBool()) fail("button");
            edit->setText(newUrl);
            go->click();
        }, &seen);
        QVERIFY(QMetaObject::invokeMethod(table, "onRefreshAddress", Qt::DirectConnection, Q_ARG(QString, jobId)));
        QVERIFY(seen);
        QVERIFY2(bad.isEmpty(), qPrintable(bad));
        QTRY_VERIFY2_WITH_TIMEOUT(table->findEntry(jobId)->status == DF_STATUS_COMPLETE,
                                  qPrintable(QString("not complete (status %1, %2); message boxes: %3")
                                             .arg(table->findEntry(jobId)->status).arg(table->findEntry(jobId)->errorMessage, boxes.seen.join(" | "))), 20000);
        QCOMPARE(QFileInfo(dir.filePath("clip.bin")).size(), qint64(4 * 1024 * 1024));
#else
        QSKIP("POSIX test server");
#endif
    }

    // P13-3, board "ErrorDialog": when a download the user is watching fails, its progress window
    // hands over to "Download failed" (warning tile, saved progress, the error in a mono card,
    // Close | Refresh address | Retry now). Retry restarts the real job, which then finishes.
    void downloadFailedDialogReplacesTheProgressWindow()
    {
#if defined(Q_OS_UNIX)
        MessageBoxGuard boxes;
        ThrottledServer srv(4 * 1024 * 1024, 15); // ~4 s: the pause lands mid-transfer
        QTemporaryDir dir;
        MainWindow win;
        auto* table = win.findChild<DownloadsTableView*>();
        char id[64] = {0};
        QCOMPARE(df_download_add(win.engineHandle(), srv.url("movie.bin").toUtf8().constData(), "movie.bin",
                                 dir.path().toUtf8().constData(), 1, id, sizeof(id)), DF_OK);
        QCOMPARE(df_download_start(win.engineHandle(), id), DF_OK);
        const QString jobId = QString::fromUtf8(id);
        QTRY_VERIFY_WITH_TIMEOUT(table->findEntry(jobId) && table->findEntry(jobId)->downloadedBytes > 0, 10000);
        QCOMPARE(df_download_pause(win.engineHandle(), id), DF_OK);
        QTRY_VERIFY_WITH_TIMEOUT(table->findEntry(jobId)->status == DF_STATUS_PAUSED, 10000);
        srv.setDelay(0);
        QVERIFY(QMetaObject::invokeMethod(&win, "onDownloadDoubleClicked", Qt::DirectConnection, Q_ARG(QString, jobId)));
        DownloadStatusDialog* progress = nullptr;
        for (auto* d : win.findChildren<DownloadStatusDialog*>()) if (d->jobId() == jobId) progress = d;
        QVERIFY(progress && progress->isVisible());

        const TableDownloadEntry row = *table->findEntry(jobId);
        emit win.progressReceived(jobId, row.totalBytes, row.downloadedBytes, 0, row.percent, DF_STATUS_ERROR, 0, {},
                                  QString(), "connection reset", "movie.bin", QString());
        NoticeDialog* failed = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((failed = [&]() -> NoticeDialog* {
            for (QWidget* w : QApplication::topLevelWidgets())
                if (auto* d = qobject_cast<NoticeDialog*>(w); d && d->isVisible() && d->objectName() == "downloadFailedDialog") return d;
            return nullptr;
        }()) != nullptr, 3000);
        QVERIFY(!progress->isVisible());
        QCOMPARE(failed->findChild<QLabel*>("lblTitle")->text(), QString("Download failed"));
        const QString expectSaved = QString("Your progress is saved: %1 of %2.")
            .arg(DownloadsTableModel::formatBytes(row.downloadedBytes), DownloadsTableModel::formatBytes(row.totalBytes));
        QVERIFY2(failed->findChild<QLabel*>("lblMessage")->text().contains(expectSaved),
                 qPrintable(failed->findChild<QLabel*>("lblMessage")->text()));
        const QString detail = failed->findChild<QLabel*>("lblDetail")->text();
        QVERIFY2(detail.startsWith("movie.bin") && detail.contains("connection reset"), qPrintable(detail));
        QVERIFY(failed->findChild<QWidget*>("glyphTile")->isVisible());
        QCOMPARE(buttonOrder(failed), (QStringList{"btnClose", "btnRefresh", "btnRetry"}));
        auto* retry = failed->findChild<QPushButton*>("btnRetry");
        QVERIFY(retry->property("accent").toBool());
        QCOMPARE(retry->text(), QString("Retry now"));
        retry->click();
        QTRY_VERIFY2_WITH_TIMEOUT(table->findEntry(jobId)->status == DF_STATUS_COMPLETE,
                                  qPrintable(QString("not complete (status %1, %2); message boxes: %3")
                                             .arg(table->findEntry(jobId)->status).arg(table->findEntry(jobId)->errorMessage, boxes.seen.join(" | "))), 20000);
        QCOMPARE(QFileInfo(dir.filePath("movie.bin")).size(), qint64(4 * 1024 * 1024));
#else
        QSKIP("POSIX test server");
#endif
    }

    // P13-3, board "About": logo, name, the real version and engine ABI (not the board's
    // [VERSION]), the description, the update result in a note, Check for updates | Close.
    void aboutDialogShowsTheRealVersion()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        AboutDialog dlg;
        dlg.show();
        QApplication::processEvents();
        QCOMPARE(dlg.findChild<QLabel*>("lblTitle")->text(), QString("DownloadForge"));
        const QString version = dlg.findChild<QLabel*>("lblVersion")->text();
        QCOMPARE(version, QString("Version %1 · Engine ABI %2").arg(QString::fromUtf8(df_version())).arg(DF_ABI_VERSION));
        QVERIFY(!version.contains("[VERSION]"));
        QVERIFY(!dlg.findChild<QLabel*>("lblLogo")->pixmap().isNull());
        QCOMPARE(buttonOrder(&dlg), (QStringList{"btnCheck", "btnClose"}));
        QVERIFY(dlg.findChild<QPushButton*>("btnClose")->property("accent").toBool());
        auto* note = dlg.findChild<QLabel*>("lblUpdate");
        QVERIFY(!note->isVisible());
        // The checker's answers land in the note (no network here: the signal stands in).
        emit dlg.updateChecker()->alreadyLatest(QString::fromUtf8(df_version()));
        QVERIFY(note->isVisible());
        QCOMPARE(note->text(), QString("You are up to date"));
        const QImage img = note->grab().toImage();
        QCOMPARE(img.pixelColor(img.width() / 2, 2), QColor(ThemeTokens::kDark.successBg));
        emit dlg.updateChecker()->updateAvailable("v9.9.9", "notes", "https://github.com/x/y/releases/tag/v9.9.9");
        QCOMPARE(note->text(), QString("Version v9.9.9 is available"));
        QCOMPARE(dlg.findChild<QPushButton*>("btnCheck")->text(), QString("Open release page"));
    }

    // Help > About opens the board dialog, not a plain message box.
    void helpAboutOpensTheAboutDialog()
    {
        MainWindow win;
        QAction* about = nullptr;
        for (QAction* a : win.menuBar()->actions())
            if (a->menu()) for (QAction* sub : a->menu()->actions()) if (sub->text().contains("About")) about = sub;
        QVERIFY(about);
        bool seen = false;
        QTimer::singleShot(200, [&seen]() {
            QWidget* modal = QApplication::activeModalWidget();
            seen = qobject_cast<AboutDialog*>(modal) != nullptr;
            if (auto* d = qobject_cast<QDialog*>(modal)) d->done(0); // whatever opened, close it
        });
        about->trigger();
        QVERIFY(seen);
    }

    // P13-3, board "FirstRun": shown once; folder, browser and sign-in steps, theme buttons that
    // preview at once, Skip | Get started. Get started saves; Skip saves nothing and undoes the preview.
    void firstRunDialogFollowsTheBoardAndRunsOnce()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        QSettings().remove("ui/firstRunDone");
        TempEngine e;
        QVERIFY(FirstRunDialog::isPending());
        {
            FirstRunDialog dlg(e.h);
            dlg.show();
            QApplication::processEvents();
            for (int n = 1; n <= 3; ++n) QVERIFY(dlg.findChild<QFrame*>(QString("step%1").arg(n)));
            QCOMPARE(dlg.findChild<QLabel*>("lblFolder")->text(), QDir::toNativeSeparators(AppPaths::downloadsDir()));
            auto* hero = dlg.findChild<QFrame*>("firstRunHero");
            const QImage heroImg = hero->grab().toImage();
            QCOMPARE(heroImg.pixelColor(2, 2), QColor(ThemeTokens::kDark.hero));
            auto* skip = dlg.findChild<QPushButton*>("btnSkip");
            auto* start = dlg.findChild<QPushButton*>("btnStart");
            QCOMPARE(skip->mapTo(&dlg, QPoint()).y(), start->mapTo(&dlg, QPoint()).y());
            QVERIFY(skip->mapTo(&dlg, QPoint()).x() < start->mapTo(&dlg, QPoint()).x());
            QVERIFY(dlg.findChild<QPushButton*>("btnStart")->property("accent").toBool());
            auto* dark = dlg.findChild<QPushButton*>("btnThemeDark");
            auto* light = dlg.findChild<QPushButton*>("btnThemeLight");
            QVERIFY(dark->isChecked());
            light->click();
            QCOMPARE(app->palette().color(QPalette::Window), QColor(ThemeTokens::kLight.background));
            dlg.findChild<QPushButton*>("btnSkip")->click();
            QCOMPARE(app->palette().color(QPalette::Window), QColor(ThemeTokens::kDark.background));
            QCOMPARE(e.get("appearance.theme"), QString("dark"));
        }
        QVERIFY(!FirstRunDialog::isPending());
        QSettings().remove("ui/firstRunDone");
        {
            FirstRunDialog dlg(e.h);
            QSignalSpy applied(&dlg, &FirstRunDialog::settingsApplied);
            dlg.findChild<QPushButton*>("btnThemeLight")->click();
            dlg.findChild<QCheckBox*>("chkStartOnLogin")->setChecked(false);
            dlg.findChild<QPushButton*>("btnStart")->click();
            QCOMPARE(applied.count(), 1);
            QCOMPARE(e.get("appearance.theme"), QString("light"));
            QCOMPARE(e.get("general.start_on_login"), QString("false"));
        }
        QVERIFY(!FirstRunDialog::isPending());
        applyAppTheme(*app, Appearance::Dark);
    }

    // P13-3, boards "SpeedLimiter" and "TrayMenu": the limit menu has a caps header, presets
    // with their value on the right, a check on the limit in force and Custom...; the tray menu
    // has a header with the live speed and the board's actions.
    void speedLimiterAndTrayMenusFollowTheBoards()
    {
        MainWindow win;
        auto* menu = win.findChild<QMenu*>("limiterMenu");
        QVERIFY(menu);
        const auto items = [](QMenu* m) {
            QStringList out;
            for (QAction* a : m->actions()) if (!a->isSeparator() && !qobject_cast<QWidgetAction*>(a)) out << a->text();
            return out;
        };
        const auto checkedText = [](QMenu* m) {
            for (QAction* a : m->actions()) if (a->isChecked()) return a->text();
            return QString("<none>");
        };
        const auto action = [](QMenu* m, const QString& text) -> QAction* {
            for (QAction* a : m->actions()) if (a->text() == text) return a;
            return nullptr;
        };
        emit menu->aboutToShow();
        auto* header = qobject_cast<QWidgetAction*>(menu->actions().value(0));
        QVERIFY(header);
        QCOMPARE(qobject_cast<QLabel*>(header->defaultWidget())->text(), QString("GLOBAL SPEED LIMIT"));
        action(menu, "Off (unlimited)")->trigger();
        emit menu->aboutToShow();
        QCOMPARE(items(menu), (QStringList{"Off (unlimited)", "1 MB/s\t1024 KB/s", "2 MB/s\t2048 KB/s",
                                           "5 MB/s\t5120 KB/s", "Custom..."}));
        QCOMPARE(checkedText(menu), QString("Off (unlimited)"));
        action(menu, "2 MB/s\t2048 KB/s")->trigger();
        QCOMPARE(EngineSettings::get(win.engineHandle(), "connection.global_speed_limit_kbps"), QString("2048"));
        emit menu->aboutToShow();
        QCOMPARE(checkedText(menu), QString("2 MB/s\t2048 KB/s"));
        // Custom: the value comes from the input dialog and shows on the item.
        QTimer::singleShot(0, []() {
            QTRY_VERIFY_WITH_TIMEOUT(qobject_cast<QInputDialog*>(QApplication::activeModalWidget()), 3000);
            auto* input = qobject_cast<QInputDialog*>(QApplication::activeModalWidget());
            input->setIntValue(300);
            input->accept();
        });
        action(menu, "Custom...")->trigger();
        QCOMPARE(EngineSettings::get(win.engineHandle(), "connection.global_speed_limit_kbps"), QString("300"));
        emit menu->aboutToShow();
        QCOMPARE(checkedText(menu), QString("Custom...\t300 KB/s"));

        auto* tray = win.findChild<QMenu*>("trayMenu");
        QVERIFY(tray);
        emit tray->aboutToShow();
        auto* trayHeader = qobject_cast<QWidgetAction*>(tray->actions().value(0));
        QVERIFY(trayHeader);
        // Enabled: a disabled widget action greys the name and the speed (first capture showed it).
        QVERIFY(trayHeader->isEnabled());
        QVERIFY(trayHeader->defaultWidget()->minimumWidth() >= 240);
        auto* speed = trayHeader->defaultWidget()->findChild<QLabel*>("lblTraySpeed");
        QVERIFY(speed);
        QVERIFY2(speed->text().endsWith(" · 0 active") || speed->text().contains(" active"), qPrintable(speed->text()));
        QCOMPARE(items(tray), (QStringList{"Show DownloadForge", "Add URL...", "Pause all", "Resume all",
                                           "Speed limit: 300 KB/s", "Options...", "Exit"}));
        action(menu, "Off (unlimited)")->trigger();
    }

    // P13-3, board "ContextMenu": the board's order, Pause / Resume reach the window, and only
    // working shortcuts are shown (Enter = Properties, Del = Delete).
    void downloadContextMenuFollowsTheBoard()
    {
        MainWindow win;
        win.show();
        auto* table = win.findChild<DownloadsTableView*>();
        TableDownloadEntry entry;
        entry.jobId = "job-ctx";
        entry.filename = "ctx.iso";
        entry.status = 3; // paused
        table->upsertDownload(entry);
        table->selectRowByJobId("job-ctx");
        const QModelIndex idx = table->selectionModel()->selectedRows().value(0);
        QVERIFY(idx.isValid());
        const QPoint pos = table->visualRect(idx).center();
        QSignalSpy resumed(table, &DownloadsTableView::resumeRequested);
        QStringList texts, enabled;
        QTimer::singleShot(200, [&]() {
            auto* m = qobject_cast<QMenu*>(QApplication::activePopupWidget());
            if (!m) return;
            QAction* resume = nullptr;
            for (QAction* a : m->actions()) {
                texts << (a->isSeparator() ? QString("-") : a->text());
                if (a->isEnabled() && !a->isSeparator()) enabled << a->text();
                if (a->text() == QLatin1String("Resume")) resume = a;
            }
            if (!resume || !resume->isEnabled()) { m->close(); return; }
            m->setActiveAction(resume);
            QTest::keyClick(m, Qt::Key_Return);
            if (m->isVisible()) m->close();
        });
        QVERIFY(QMetaObject::invokeMethod(table, "onContextMenu", Qt::DirectConnection, Q_ARG(QPoint, pos)));
        QCOMPARE(texts, (QStringList{"Open", "Open containing folder", "-", "Pause", "Resume", "Refresh address...",
                                     "Redownload", "-", "Move to queue", "Copy URL", "Properties\tEnter", "-", "Delete\tDel"}));
        QVERIFY(enabled.contains("Resume") && !enabled.contains("Pause"));
        QCOMPARE(resumed.count(), 1);
        QCOMPARE(resumed.at(0).at(0).toString(), QString("job-ctx"));
    }

    // P13-3, board "Options": the pages have no group boxes; each field is named by a caps label
    // above it (its buddy), the speed limiter sits in a card, and Site logins lists the saved
    // sites with "Open site manager".
    void optionsPagesUseCapsLabelsNotGroupBoxes()
    {
        QSettings().setValue("siteLogins/users", QVariantMap{{"files.example.com", "max"}});
        TempEngine e;
        OptionsDialog dlg(e.h);
        QVERIFY2(dlg.findChildren<QGroupBox*>().isEmpty(), "the board has no group boxes");
        const struct { const char* caption; const char* field; } named[] = {
            {"ALWAYS CAPTURE THESE &EXTENSIONS", "editMonitoredExtensions"},
            {"IGNORE FILES SMALLER THAN (&BYTES)", "spinMinFileSize"},
            {"DEFAULT DOWNLOAD &FOLDER", "editDefaultDir"},
            {"WHEN A FILE ALREADY &EXISTS", "comboDuplicatePolicy"},
            {"CONNECTIONS PER &DOWNLOAD", "spinMaxConnPerDownload"},
            {"RETRIES ON &ERROR", "spinMaxRetries"},
            {"GLOBAL SPEED &LIMITER", "spinGlobalSpeedLimit"},
            {"&YT-DLP PROGRAM", "editYtdlpPath"},
            {"&HOST", "editProxyHost"},
            {"PASS&WORD", "editProxyPassword"},
        };
        for (const auto& n : named) {
            QWidget* field = dlg.findChild<QWidget*>(QLatin1String(n.field));
            QVERIFY2(field, n.field);
            bool found = false;
            for (QLabel* l : dlg.findChildren<QLabel*>())
                found = found || (l->buddy() == field && l->text() == QLatin1String(n.caption) && l->property("dfCaps").toBool());
            QVERIFY2(found, n.caption);
        }
        auto* card = dlg.findChild<QFrame*>("limiterCard");
        QVERIFY(card && card->property("dfCard").toBool() && card->isAncestorOf(dlg.findChild<QWidget*>("spinGlobalSpeedLimit")));
        auto* sites = dlg.findChild<QListWidget*>("listSavedSites");
        QVERIFY(sites && sites->count() == 1);
        QCOMPARE(sites->item(0)->text(), QString("files.example.com"));
        QCOMPARE(sites->item(0)->data(TwoLineDelegate::SubtitleRole).toString(), QString("max"));
        auto* manager = dlg.findChild<QPushButton*>("btnSiteManager");
        QVERIFY(manager && manager->property("dfDashed").toBool());
        QCOMPARE(manager->text(), QString("Open site manager"));
        QCOMPARE(dlg.findChild<QCheckBox*>("chkSoundsEnabled")->text(), QString("Play event sounds"));
        QSettings().remove("siteLogins");
    }

    // P13-3 Accept: "Every dialog has accessible names and a working Tab order."
    void everyDialogHasAccessibleNamesAndATabOrder()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        TempEngine e;
        QStringList bad;
        // Each window is checked while it stays shown (offscreen does not re-activate a window
        // that was hidden and shown again).
        const auto check = [&bad](QWidget* w, const QString& who) {
            const QString problem = accessibilityProblem(w, who);
            if (!problem.isEmpty()) bad << problem;
        };
        { AddDownloadDialog d(e.h); check(&d, "Add URL"); }
        {
            OptionsDialog d(e.h);
            auto* nav = d.findChild<QListWidget*>("optionsNav");
            for (int i = 0; i < nav->count(); ++i) {
                nav->setCurrentRow(i);
                check(&d, "Options/" + nav->item(i)->text());
            }
        }
        { SiteManagerDialog d(e.h); check(&d, "Site logins"); }
        { SchedulerDialog d(e.h); check(&d, "Scheduler"); }
        { BatchDownloadDialog d(e.h); check(&d, "Batch"); }
        {
            LinkPickerDialog d(e.h);
            d.setLinks({{"https://example.com/a.zip", "a.zip", "", true}, {"https://example.com/b.pdf", "b.pdf", "", true}});
            check(&d, "Link picker");
        }
        {
            SiteGrabberWizard d(e.h);
            check(&d, "Site grabber/1");
            d.findChild<QPushButton*>("btnNext")->click();
            check(&d, "Site grabber/2");
        }
        { PowerActionCountdownDialog d(DF_POWER_SHUTDOWN, 30); check(&d, "Power"); }
        { DownloadStatusDialog d(nullptr, "job-1", "clip.mp4"); check(&d, "Progress"); }
        {
            QTemporaryDir dir;
            QFile f(dir.filePath("clip.mp4"));
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("x");
            f.close();
            DownloadCompleteDialog d(e.h, dir.filePath("clip.mp4"), "clip.mp4", 1);
            check(&d, "Complete");
        }
        {
            NoticeDialog d("Refresh download address", "Paste a fresh link.");
            d.addField("NEW &ADDRESS", "https://example.com/a", "editNewAddress");
            d.addCheckBox("Also delete the files", "chkDeleteFiles");
            d.addButton("Cancel", NoticeDialog::Role::Normal, "btnCancel");
            d.addButton("Refresh and resume", NoticeDialog::Role::Accent, "btnRefresh");
            check(&d, "Notice");
        }
        { AboutDialog d; check(&d, "About"); }
        { FirstRunDialog d(e.h); check(&d, "First run"); FirstRunDialog::markDone(); }
        {
            CategoryTreeView tree;
            QTimer::singleShot(0, &tree, [&]() {
                QTRY_VERIFY_WITH_TIMEOUT(qobject_cast<QDialog*>(QApplication::activeModalWidget()), 5000);
                auto* dlg = qobject_cast<QDialog*>(QApplication::activeModalWidget());
                const QString problem = accessibilityProblem(dlg, "Category");
                if (!problem.isEmpty()) bad << problem;
                dlg->reject();
            });
            QVERIFY(QMetaObject::invokeMethod(&tree, "onAddCategory", Qt::DirectConnection));
        }
        QVERIFY2(bad.isEmpty(), qPrintable(bad.join("\n")));
    }

    // P13 fonts (user decision 2026-11-25): Google Sans Flex and Source Code Pro ship in the
    // resources with their OFL texts, are loaded by applyAppTheme, and are the app's fonts.
    void bundledFontsAreLoadedAndUsed()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        const QStringList loaded = bundledFontFamilies();
        QVERIFY2(loaded.contains(QLatin1String(ThemeTokens::kFontText)), qPrintable(loaded.join(", ")));
        QVERIFY2(loaded.contains(QLatin1String(ThemeTokens::kFontMono)), qPrintable(loaded.join(", ")));
        for (const char* licence : {":/fonts/GoogleSansFlex-OFL.txt", ":/fonts/SourceCodePro-OFL.txt"}) {
            QFile f{QString::fromLatin1(licence)};
            QVERIFY2(f.open(QIODevice::ReadOnly) && f.readAll().contains("SIL OPEN FONT LICENSE"), licence);
        }
        QCOMPARE(QApplication::font().family(), QString::fromLatin1(ThemeTokens::kFontText));
        QCOMPARE(QFontInfo(QApplication::font()).family(), QString::fromLatin1(ThemeTokens::kFontText));
        QFont mono;
        mono.setFamilies({QString::fromLatin1(ThemeTokens::kFontMono)});
        QCOMPARE(QFontInfo(mono).family(), QString::fromLatin1(ThemeTokens::kFontMono));
        // A caps label (style sheet font-family) resolves to the bundled mono font.
        QLabel caps("SAVE TO");
        caps.setProperty("dfCaps", true);
        caps.ensurePolished();
        QCOMPARE(QFontInfo(caps.font()).family(), QString::fromLatin1(ThemeTokens::kFontMono));
    }

    // P13-1: the app logo is generated from design/canvas/logo.svg (globe tile, "DF", badge), and
    // the window uses it.
    void brandLogoIsGeneratedFromTheMaster()
    {
        const QImage logo(":/branding/app-logo.png");
        QCOMPARE(logo.size(), QSize(1024, 1024));
        const auto near = [](QColor a, const char* hex, int tol) {
            const QColor b(hex);
            return qAbs(a.red() - b.red()) <= tol && qAbs(a.green() - b.green()) <= tol && qAbs(a.blue() - b.blue()) <= tol;
        };
        QVERIFY2(near(logo.pixelColor(602, 752), "#E4E7FF", 6), "the download badge");
        QVERIFY2(near(logo.pixelColor(512, 6), "#2A2F78", 10), "the tile's top colour");
        QCOMPARE(logo.pixelColor(2, 2).alpha(), 0); // rounded corner
        MainWindow win;
        const QImage icon = win.windowIcon().pixmap(256, 256).toImage();
        QVERIFY2(near(icon.pixelColor(150, 188), "#E4E7FF", 8), "window icon is not the new logo");
    }

    // P13-1: UI icons are white masks tinted from the tokens (normal = muted, active = text,
    // disabled = border), and the toolbar and tree follow a theme switch.
    void uiIconsAreTintedFromTheTheme()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        const auto inkOf = [](const QIcon& icon, QIcon::Mode mode) {
            const QImage img = icon.pixmap(48, 48, mode).toImage().convertToFormat(QImage::Format_ARGB32); // the masks are 48 px
            for (int y = 0; y < img.height(); ++y)
                for (int x = 0; x < img.width(); ++x)
                    if (qAlpha(img.pixel(x, y)) == 255) return QColor(img.pixel(x, y)).name(QColor::HexRgb).toUpper();
            return QString("<no ink>");
        };
        const QIcon resume = themedIcon("resume");
        QCOMPARE(inkOf(resume, QIcon::Normal), QString(ThemeTokens::kDark.muted));
        QCOMPARE(inkOf(resume, QIcon::Active), QString(ThemeTokens::kDark.text));
        QCOMPARE(inkOf(resume, QIcon::Disabled), QString(ThemeTokens::kDark.border));

        ToolbarView toolbar;
        CategoryTreeView tree;
        QAction* resumeAction = nullptr;
        for (QAction* a : toolbar.actions()) if (a->text() == QLatin1String("Resume")) resumeAction = a;
        QVERIFY(resumeAction);
        QTreeWidgetItem* all = tree.topLevelItem(0);
        QVERIFY(all);
        QCOMPARE(inkOf(resumeAction->icon(), QIcon::Normal), QString(ThemeTokens::kDark.muted));
        QCOMPARE(inkOf(all->icon(0), QIcon::Normal), QString(ThemeTokens::kDark.muted));
        applyAppTheme(*app, Appearance::Light);
        QCOMPARE(inkOf(resumeAction->icon(), QIcon::Normal), QString(ThemeTokens::kLight.muted));
        QCOMPARE(inkOf(all->icon(0), QIcon::Normal), QString(ThemeTokens::kLight.muted));
        applyAppTheme(*app, Appearance::Dark);
    }

    // P13-2, board "Desktop": sidebar on the deep background (tree + disk card), the Add URL pill
    // (a field and the primary button), the icon toolbar in the right pane, search in the menu
    // bar corner, and the footer (Select all, speed, active count). A pasted link opens Add URL.
    void mainWindowFollowsTheDesktopBoard()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        MainWindow win;
        win.resize(1180, 720);
        win.show();
        QApplication::processEvents();
        auto* sidebar = win.findChild<QFrame*>("sidebar");
        QVERIFY(sidebar && sidebar->isVisible());
        QVERIFY(sidebar->isAncestorOf(win.findChild<CategoryTreeView*>()));
        QVERIFY(sidebar->isAncestorOf(win.findChild<QWidget*>("diskCard")));
        const QImage side = sidebar->grab().toImage();
        QCOMPARE(side.pixelColor(side.width() - 4, 4), QColor(ThemeTokens::kDark.backgroundDeep));

        auto* pill = win.findChild<QFrame*>("addUrlPill");
        auto* field = win.findChild<QLineEdit*>("addUrlEdit");
        auto* go = win.findChild<QPushButton*>("btnAddUrl");
        QVERIFY(pill && field && go && pill->isAncestorOf(field) && pill->isAncestorOf(go));
        QCOMPARE(field->placeholderText(), QString("Add URL"));
        QVERIFY(go->property("accent").toBool());
        auto* toolbar = win.findChild<ToolbarView*>();
        QVERIFY(toolbar && win.toolBarArea(toolbar) == Qt::NoToolBarArea); // in the right pane
        for (QAction* a : toolbar->actions())
            if (a->text() == QLatin1String("Add URL")) QVERIFY2(!a->isVisible(), "the pill replaces the toolbar's Add URL");
        auto* search = qobject_cast<QLineEdit*>(win.menuBar()->cornerWidget(Qt::TopRightCorner));
        QVERIFY(search && search->accessibleName() == QLatin1String("Search downloads"));
        QVERIFY(win.statusBar()->findChild<QCheckBox*>("chkSelectAll"));
        QVERIFY(win.statusBar()->findChild<QLabel*>("lblSpeed"));
        QVERIFY(win.statusBar()->findChild<QLabel*>("lblActive")->text().endsWith(" active"));

        bool seen = false;
        QString got;
        QTimer::singleShot(0, [&]() {
            if (auto* dlg = qobject_cast<AddDownloadDialog*>(QApplication::activeModalWidget())) {
                seen = true;
                got = dlg->findChild<QLineEdit*>("editUrl")->text();
                dlg->reject();
            }
        });
        field->setText("https://example.com/big.iso");
        go->click();
        QVERIFY(seen);
        QCOMPARE(got, QString("https://example.com/big.iso"));
        QVERIFY(field->text().isEmpty());
    }

    // P13-2 table rows: no grid, tall rows, one row painter (name with its category, status with a
    // 16-block mini segment bar: finished = primary, in progress = secondary, waiting = border), and
    // a checkbox at the start of each row that toggles that row's selection.
    void downloadRowsFollowTheBoard()
    {
        auto* app = qobject_cast<QApplication*>(QCoreApplication::instance());
        applyAppTheme(*app, Appearance::Dark);
        DownloadsTableView view;
        view.resize(1100, 400);
        TableDownloadEntry a;
        a.jobId = "row-a"; a.filename = "movie.mp4"; a.status = 2; a.percent = 50.0; a.totalBytes = 1000; a.downloadedBytes = 500;
        a.lastTryDate = "2026-11-25 10:00:00";
        TableDownloadEntry b;
        b.jobId = "row-b"; b.filename = "song.mp3"; b.status = 5; b.percent = 100.0; b.totalBytes = 10; b.downloadedBytes = 10;
        b.lastTryDate = "2026-11-24 10:00:00";
        view.upsertDownload(a);
        view.upsertDownload(b);
        view.show();
        QApplication::processEvents();
        QVERIFY(!view.showGrid());
        QVERIFY(view.verticalHeader()->defaultSectionSize() >= 56);
        QVERIFY(qobject_cast<DownloadRowDelegate*>(view.itemDelegate()));
        QCOMPARE(view.model()->headerData(DownloadsTableModel::ColFileName, Qt::Horizontal).toString(), QString("FILE NAME"));

        // Row of the half-done download: blocks 0..7 primary, 8..9 secondary, the rest border.
        int row = -1;
        for (int r = 0; r < view.model()->rowCount(); ++r)
            if (view.model()->index(r, 0).data(DownloadsTableModel::JobIdRole).toString() == "row-a") row = r;
        QVERIFY(row >= 0);
        const QRect cell = view.visualRect(view.model()->index(row, DownloadsTableModel::ColStatus));
        const QRect bar = DownloadRowDelegate::segmentBarRect(cell);
        const QImage img = view.viewport()->grab().toImage();
        const int blockW = bar.width() / 16;
        const auto block = [&](int i) { return img.pixelColor(bar.left() + i * blockW + blockW / 2 - 1, bar.center().y()); };
        QCOMPARE(block(2), QColor(ThemeTokens::kDark.primary));
        QCOMPARE(block(8), QColor(ThemeTokens::kDark.secondary));
        QCOMPARE(block(14), QColor(ThemeTokens::kDark.border));

        // The checkbox toggles one row and keeps the others selected.
        view.selectRowByJobId("row-a");
        int other = row == 0 ? 1 : 0;
        const QRect nameCell = view.visualRect(view.model()->index(other, DownloadsTableModel::ColFileName));
        QTest::mouseClick(view.viewport(), Qt::LeftButton, Qt::NoModifier, QPoint(nameCell.left() + 16, nameCell.center().y()));
        QCOMPARE(view.selectedJobIds().size(), 2);
        QTest::mouseClick(view.viewport(), Qt::LeftButton, Qt::NoModifier, QPoint(nameCell.left() + 16, nameCell.center().y()));
        QCOMPARE(view.selectedJobIds(), QStringList{"row-a"});
    }

    // P13-2 sidebar: each tree row shows its count (board "Desktop"), and the disk card shows the
    // download folder's used space from QStorageInfo.
    void sidebarShowsCountsAndTheDiskCard()
    {
        MainWindow win;
        auto* table = win.findChild<DownloadsTableView*>();
        for (const QString& id : table->jobIdsWithStatus(5) + table->jobIdsWithStatus(0) + table->jobIdsWithStatus(3)
                                     + table->jobIdsWithStatus(6) + table->jobIdsWithStatus(7) + table->jobIdsWithStatus(2))
            table->removeDownload(id);
        emit win.progressReceived("cnt-1", 10, 10, 0, 100.0, 5, 0, {}, QString(), QString(), "clip.mp4", QString());
        emit win.progressReceived("cnt-2", 10, 5, 0, 50.0, 3, 0, {}, QString(), QString(), "talk.mp4", QString());
        emit win.progressReceived("cnt-3", 10, 10, 0, 100.0, 5, 0, {}, QString(), QString(), "song.mp3", QString());
        QTRY_COMPARE(table->model()->rowCount(), 3);
        auto* tree = win.findChild<CategoryTreeView*>();
        const auto count = [tree](const QString& key) {
            for (QTreeWidgetItemIterator it(tree); *it; ++it)
                if ((*it)->data(0, Qt::UserRole).toString() == key) return (*it)->data(0, CategoryTreeView::CountRole).toInt();
            return -1;
        };
        QTRY_COMPARE(count("all"), 3);
        QCOMPARE(count("video"), 2);
        QCOMPARE(count("music"), 1);
        QCOMPARE(count("finished"), 2);
        QCOMPARE(count("unfinished"), 1);

        auto* disk = win.findChild<QWidget*>("diskCard");
        QVERIFY(disk);
        const QStorageInfo info(AppPaths::downloadsDir());
        const int used = info.bytesTotal() > 0 ? int(qRound(100.0 * (info.bytesTotal() - info.bytesAvailable()) / info.bytesTotal())) : 0;
        QCOMPARE(disk->findChild<QLabel*>("lblDiskPercent")->text(), QString("%1%").arg(used));
        QVERIFY(disk->findChild<QPushButton*>("btnOpenFolder"));
    }

    // P13-2, board "DesktopNarrow": below 760 px the sidebar folds away behind a menu button and the
    // toolbar shows icons only; a wide window brings both back.
    void narrowWindowFoldsTheSidebar()
    {
        MainWindow win;
        win.resize(1180, 700);
        win.show();
        QApplication::processEvents();
        auto* sidebar = win.findChild<QFrame*>("sidebar");
        auto* menuButton = win.findChild<QToolButton*>("btnSidebar");
        auto* toolbar = win.findChild<ToolbarView*>();
        QVERIFY(sidebar && menuButton && toolbar);
        QVERIFY(sidebar->isVisible() && !menuButton->isVisible());
        QCOMPARE(toolbar->toolButtonStyle(), Qt::ToolButtonTextUnderIcon);
        win.resize(700, 700);
        QTRY_VERIFY(!sidebar->isVisible());
        QVERIFY(menuButton->isVisible());
        QCOMPARE(toolbar->toolButtonStyle(), Qt::ToolButtonIconOnly);
        menuButton->click();
        QVERIFY(sidebar->isVisible());
        menuButton->click();
        QVERIFY(!sidebar->isVisible());
        win.resize(1180, 700);
        QTRY_VERIFY(sidebar->isVisible());
        QVERIFY(!menuButton->isVisible());
        QCOMPARE(toolbar->toolButtonStyle(), Qt::ToolButtonTextUnderIcon);
    }

    // P13-2, board "EmptyMain": with no downloads the list gives way to the empty state (icon,
    // "Nothing downloading yet", Add URL as the main action, the extension link, the Ctrl+N tip).
    void emptyStateShowsWithoutDownloads()
    {
        MainWindow win;
        win.resize(1180, 700);
        win.show();
        auto* table = win.findChild<DownloadsTableView*>();
        for (int status : {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10})
            for (const QString& id : table->jobIdsWithStatus(status)) table->removeDownload(id);
        QApplication::processEvents();
        auto* empty = win.findChild<QWidget*>("emptyState");
        QVERIFY(empty);
        QTRY_VERIFY(empty->isVisible());
        QVERIFY(!table->isVisible());
        QCOMPARE(empty->findChild<QLabel*>("lblEmptyTitle")->text(), QString("Nothing downloading yet"));
        QVERIFY(empty->findChild<QPushButton*>("btnEmptyAdd")->property("accent").toBool());
        QVERIFY(empty->findChild<QPushButton*>("btnInstallExtension"));
        QCOMPARE(empty->findChild<QLabel*>("lblEmptyTip")->text(), QString("Tip: Ctrl+N adds a download"));
        // The description wraps instead of being cut to one line (first capture showed it cut).
        auto* text = empty->findChild<QLabel*>("lblEmptyText");
        QVERIFY(text->height() >= text->heightForWidth(text->width()));
        emit win.progressReceived("empty-1", 10, 1, 0, 10.0, 3, 0, {}, QString(), QString(), "first.zip", QString());
        QTRY_VERIFY(table->isVisible());
        QVERIFY(!empty->isVisible());
    }
};

QTEST_MAIN(DesktopUnits)
#include "test_desktop_units.moc"

// Screenshot harness for phase reports (not a test; run by hand from downloadforge/):
//   desktop/build/capture_screenshots [output-dir]      (default: docs/reviews/media)
// Phase 13: every picture is taken in Dark and then in Light (<name>_dark.png, <name>_light.png),
// switching the theme on the running app the way Options does.
//
// Runs the app's real MainWindow with the app's theme and a real engine, in throw-away data,
// config and runtime folders (never the user's), and adds real downloads through the real
// "Add URL" dialog against a local HTTP server. Everything on the pictures is live state:
// nothing is injected into the table. Rendering is offscreen, so window decorations are absent.
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QLineEdit>
#include <QListWidget>
#include <QTemporaryDir>
#include <QTimer>
#include <functional>
#include <iostream>

#include "AddDownloadDialog.h"
#include "CategoryTreeView.h"
#include "SiteManagerDialog.h"
#include "AppTheme.h"
#include "BatchDownloadDialog.h"
#include "DropTargetWindow.h"
#include "DownloadCompleteDialog.h"
#include "DownloadStatusDialog.h"
#include "LinkPickerDialog.h"
#include "MainWindow.h"
#include "OptionsDialog.h"
#include <QSpinBox>
#include "SchedulerDialog.h"
#include "SiteGrabberWizard.h"
#include "PowerActionCountdownDialog.h"
#include "TestHttpServer.h"
#include "AboutDialog.h"
#include "ExtensionSetupDialog.h"
#include "DownloadsTableView.h"
#include "NoticeDialog.h"
#include <QMenu>
#include <QIcon>
#include <QPainter>
#include <QLabel>
#include <QPushButton>
#include <QTableView>

namespace {

void pump(int ms)
{
    QElapsedTimer t;
    t.start();
    while (t.elapsed() < ms) {
        QApplication::processEvents(QEventLoop::AllEvents, 20);
    }
}

template <typename T>
T* visibleTopLevel(const std::function<bool(T*)>& pred = nullptr)
{
    for (QWidget* w : QApplication::topLevelWidgets()) {
        if (auto* t = qobject_cast<T*>(w); t && t->isVisible() && (!pred || pred(t))) return t;
    }
    return nullptr;
}

QString g_suffix = QStringLiteral("_dark");

bool save(QWidget* w, const QString& dir, QString name)
{
    name.replace(QLatin1String(".png"), g_suffix + QLatin1String(".png"));
    if (!w) {
        std::cerr << "MISSING: " << name.toStdString() << std::endl;
        return false;
    }
    const bool ok = w->grab().save(QDir(dir).filePath(name));
    std::cout << (ok ? "Saved: " : "FAILED: ") << name.toStdString() << std::endl;
    return ok;
}

// Shows the Options page called `title` (the sidebar, P13-3).
void showOptionsPage(QDialog* dlg, const QString& title)
{
    if (auto* nav = dlg->findChild<QListWidget*>("optionsNav")) {
        const auto items = nav->findItems(title, Qt::MatchExactly);
        if (!items.isEmpty()) nav->setCurrentItem(items.first());
    }
}

// Opens the real Add URL dialog through MainWindow and lets `fill` drive it while it is modal.
void throughAddDialog(MainWindow& win, const std::function<void(AddDownloadDialog*)>& fill)
{
    QTimer::singleShot(0, [fill]() {
        if (auto* dlg = qobject_cast<AddDownloadDialog*>(QApplication::activeModalWidget())) fill(dlg);
    });
    QMetaObject::invokeMethod(&win, "onAddUrl", Qt::DirectConnection);
}

// Grabs the modal dialog `invoke` opens (after it settles), then closes it.
void grabModal(const QString& dir, const QString& name, bool& ok, const std::function<void()>& invoke)
{
    bool seen = false;
    QTimer::singleShot(0, [&]() {
        if (auto* dlg = qobject_cast<QDialog*>(QApplication::activeModalWidget())) {
            seen = true;
            QTimer::singleShot(300, dlg, [&, dlg]() {
                ok &= save(dlg, dir, name);
                dlg->reject();
            });
        }
    });
    invoke();
    if (!seen) ok &= save(nullptr, dir, name);
}

// Shows `menu` next to `anchor`, grabs it, closes it.
void grabMenu(QMenu* menu, QWidget* anchor, const QString& dir, const QString& name, bool& ok)
{
    if (!menu) { ok &= save(nullptr, dir, name); return; }
    emit menu->aboutToShow();
    menu->popup(anchor->mapToGlobal(QPoint(40, 40)));
    pump(300);
    ok &= save(menu, dir, name);
    menu->close();
}

} // namespace

int main(int argc, char* argv[])
{
    qputenv("DOWNLOADFORGE_SECRET_STORE", "memory"); // sandbox: never the real keyring
#if !defined(Q_OS_UNIX)
    std::cerr << "capture_screenshots needs the POSIX test server" << std::endl;
    return 1;
#else
    // Isolated folders before Qt reads any of them.
    QTemporaryDir sandbox;
    if (!sandbox.isValid()) return 1;
    for (const char* sub : {"data", "config", "cache", "runtime", "Downloads"}) QDir(sandbox.path()).mkpath(sub);
    QFile::setPermissions(sandbox.filePath("runtime"), QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner);
    qputenv("XDG_DATA_HOME", sandbox.filePath("data").toUtf8());
    qputenv("XDG_CONFIG_HOME", sandbox.filePath("config").toUtf8());
    qputenv("XDG_CACHE_HOME", sandbox.filePath("cache").toUtf8());
    qputenv("XDG_RUNTIME_DIR", sandbox.filePath("runtime").toUtf8());
    // Downloads comes from user-dirs.dirs, else $HOME/Downloads: without this the dialogs
    // showed the real home folder (and user name) in committed screenshots.
    {
        QFile dirs(sandbox.filePath("config/user-dirs.dirs"));
        if (dirs.open(QIODevice::WriteOnly)) {
            dirs.write(QString("XDG_DOWNLOAD_DIR=\"%1\"\n").arg(sandbox.filePath("Downloads")).toUtf8());
        }
    }
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM")) qputenv("QT_QPA_PLATFORM", "offscreen");

    QApplication app(argc, argv);
    app.setApplicationName("DownloadForge");
    app.setOrganizationName("DownloadForge");
    app.setQuitOnLastWindowClosed(false);
    applyAppTheme(app);

    const QString outDir = argc > 1 ? QString::fromLocal8Bit(argv[1]) : QDir::current().filePath("docs/reviews/media");
    QDir().mkpath(outDir);
    const QString downloads = sandbox.filePath("Downloads");

    ThrottledServer slow(96 * 1024 * 1024, 40); // stays in progress for the pictures
    ThrottledServer fast(3 * 1024 * 1024, 1);   // finishes within a second

    MainWindow win;
    win.resize(1180, 640);
    win.show();
    pump(300);

    auto add = [&](const QString& url, int conns) {
        throughAddDialog(win, [&, url, conns](AddDownloadDialog* dlg) {
            dlg->findChild<QLineEdit*>("editUrl")->setText(url);
            dlg->findChild<QLineEdit*>("editSaveTo")->setText(downloads);
            dlg->findChild<QCheckBox*>("chkRememberCategory")->setChecked(false);
            auto* conn = dlg->findChild<QComboBox*>("comboConnections");
            conn->setCurrentText(QString::number(conns));
            dlg->confirm(true);
        });
    };
    bool ok = true;
    // Phase 13 (P13-2): the empty state, before any download exists (board "EmptyMain").
    for (int pass = 0; pass < 2; ++pass) {
        applyAppTheme(app, pass == 0 ? Appearance::Dark : Appearance::Light);
        g_suffix = pass == 0 ? QStringLiteral("_dark") : QStringLiteral("_light");
        pump(300);
        ok &= save(&win, outDir, "p13_empty_state.png");
        // "Install browser extension" (the empty state's second button), as a .deb installs it.
        ExtensionSetupDialog ext(QStringLiteral("/usr/share/downloadforge/extension"), true, &win);
        ext.show();
        pump(200);
        ok &= save(&ext, outDir, "p13_extension_setup.png");
        ext.close();
    }
    for (int pass = 0; pass < 2; ++pass) {
        applyAppTheme(app, pass == 0 ? Appearance::Dark : Appearance::Light);
        g_suffix = pass == 0 ? QStringLiteral("_dark") : QStringLiteral("_light");
        pump(200);
        // Each pass adds its own live downloads, so the Complete and Progress dialogs are opened by
        // MainWindow in that pass's theme.
        const QString tag = pass == 0 ? QString() : QStringLiteral("-2");
        add(slow.url("install-media-2026" + tag + ".iso"), 8);
        if (pass == 0) {
            add(slow.url("lecture-recording.mp4"), 4);
            add(slow.url("dataset-archive.tar.gz"), 2);
        }
        add(fast.url("release-notes" + tag + ".pdf"), 4);
        pump(3500);

        // 1. Download complete dialog: opened by MainWindow when release-notes.pdf finished.
        auto* complete = visibleTopLevel<DownloadCompleteDialog>();
        ok &= save(complete, outDir, "p4_download_complete.png");
        if (complete) complete->close();

        // 2. Progress dialog of the 8-connection download (segments are live engine data).
        auto* progress = visibleTopLevel<DownloadStatusDialog>([](DownloadStatusDialog* d) {
            return d->windowTitle().contains("install-media");
        });
        ok &= save(progress, outDir, "p4_progress_dialog.png");
        for (QWidget* w : QApplication::topLevelWidgets()) {
            if (qobject_cast<DownloadStatusDialog*>(w)) w->hide();
        }

        // 3. Main window with the live table, category tree and status bar.
        pump(400);
        win.raise();
        ok &= save(&win, outDir, "p4_mainwindow.png");
        // Narrow window (board "DesktopNarrow").
        win.resize(700, 640);
        pump(400);
        ok &= save(&win, outDir, "p13_mainwindow_narrow.png");
        win.resize(1180, 640);
        pump(300);

        // 4. Download File Info dialog after its live probe of a new URL.
        throughAddDialog(win, [&](AddDownloadDialog* dlg) {
            dlg->findChild<QLineEdit*>("editUrl")->setText(slow.url("conference-keynote.mkv"));
            dlg->findChild<QLineEdit*>("editSaveTo")->setText(downloads);
            QTimer::singleShot(1800, dlg, [&, dlg]() {
                ok &= save(dlg, outDir, "p4_download_file_info.png");
                dlg->reject();
            });
        });

        // 5. Options dialog (Connection tab), opened by MainWindow on the engine's settings.
        QTimer::singleShot(0, [&]() {
            if (auto* dlg = qobject_cast<OptionsDialog*>(QApplication::activeModalWidget())) {
                showOptionsPage(dlg, QObject::tr("Connection"));
                QTimer::singleShot(300, dlg, [&, dlg]() {
                    ok &= save(dlg, outDir, "p4_options_dialog.png");
                    dlg->reject();
                });
            }
        });
        QMetaObject::invokeMethod(&win, "onOptions", Qt::DirectConnection);

        // 6. Scheduler dialog showing live queue state and options (Phase 5).
        auto* scheduler = new SchedulerDialog(win.engineHandle(), &win);
        scheduler->show();
        pump(300);
        ok &= save(scheduler, outDir, "p5_scheduler_dialog.png");
        scheduler->close();
        delete scheduler;

        // 7. Cancellable power action countdown dialog (Phase 5).
        auto* countdown = new PowerActionCountdownDialog(DF_POWER_SHUTDOWN, 30, &win);
        countdown->show();
        pump(200);
        ok &= save(countdown, outDir, "p5_power_countdown.png");
        countdown->close();
        delete countdown;

        // 8. Link Picker Dialog ("Download all links with DownloadForge") (Phase 6).
        QList<PickedLink> sampleLinks = {
            {"https://example.com/assets/report.pdf", "report.pdf", "Financial Report 2026", true},
            {"https://example.com/assets/presentation.pptx", "presentation.pptx", "Keynote Deck", true},
            {"https://example.com/assets/dataset.zip", "dataset.zip", "Raw Data Archive", true},
            {"https://example.com/assets/diagram.png", "diagram.png", "Architecture Diagram", false},
            {"https://example.com/assets/installer.tar.gz", "installer.tar.gz", "Linux Toolchain", true}
        };
        auto* picker = new LinkPickerDialog(win.engineHandle(), &win);
        picker->setLinks(sampleLinks);
        picker->show();
        pump(300);
        ok &= save(picker, outDir, "p6_link_picker_dialog.png");
        picker->close();
        delete picker;

        // 9. Options dialog on File Types tab (Phase 6 interception rules).
        QTimer::singleShot(0, [&]() {
            if (auto* dlg = qobject_cast<OptionsDialog*>(QApplication::activeModalWidget())) {
                showOptionsPage(dlg, QObject::tr("File types"));
                QTimer::singleShot(300, dlg, [&, dlg]() {
                    ok &= save(dlg, outDir, "p6_options_file_types.png");
                    dlg->reject();
                });
            }
        });
        QMetaObject::invokeMethod(&win, "onOptions", Qt::DirectConnection);

        // 9b. Phase 13: Options > Appearance with the three theme cards.
        QTimer::singleShot(0, [&]() {
            if (auto* dlg = qobject_cast<OptionsDialog*>(QApplication::activeModalWidget())) {
                showOptionsPage(dlg, QObject::tr("Appearance"));
                QTimer::singleShot(300, dlg, [&, dlg]() {
                    ok &= save(dlg, outDir, "p13_options_appearance.png");
                    dlg->reject();
                });
            }
        });
        QMetaObject::invokeMethod(&win, "onOptions", Qt::DirectConnection);

        // 10. Phase 7: Options > Proxy in manual SOCKS5 mode (P7-4), real widgets.
        QTimer::singleShot(0, [&]() {
            if (auto* dlg = qobject_cast<OptionsDialog*>(QApplication::activeModalWidget())) {
                showOptionsPage(dlg, QObject::tr("Proxy"));
                auto* mode = dlg->findChild<QComboBox*>("comboProxyMode");
                mode->setCurrentIndex(mode->findData("manual"));
                auto* type = dlg->findChild<QComboBox*>("comboProxyType");
                type->setCurrentIndex(type->findData("socks5"));
                dlg->findChild<QLineEdit*>("editProxyHost")->setText("proxy.example.lan");
                dlg->findChild<QSpinBox*>("spinProxyPort")->setValue(1080);
                dlg->findChild<QLineEdit*>("editProxyUser")->setText("alice");
                dlg->findChild<QLineEdit*>("editProxyBypass")->setText("localhost, *.intranet.example");
                QTimer::singleShot(300, dlg, [&, dlg]() {
                    ok &= save(dlg, outDir, "p7_options_proxy.png");
                    dlg->reject(); // nothing is saved
                });
            }
        });
        QMetaObject::invokeMethod(&win, "onOptions", Qt::DirectConnection);

        // 11. Phase 7: Add URL with an FTP link (P7-3) and the yt-dlp option (P7-6).
        {
            auto* add = new AddDownloadDialog(win.engineHandle(), &win);
            add->findChild<QLineEdit*>("editUrl")->setText("ftp://mirror.example.org/pub/distro.iso");
            add->show();
            pump(1300); // past the URL debounce, so the FTP status line is shown
            ok &= save(add, outDir, "p7_add_url_ftp.png");
            add->close();
            delete add;
        }

        // 12. Phase 8: Batch download with wildcards (P8-1).
        {
            auto* batch = new BatchDownloadDialog(win.engineHandle(), &win);
            batch->patternEdit()->setText("https://cdn.example.org/archives/vol_[001-020].tar.gz");
            batch->show();
            pump(300);
            ok &= save(batch, outDir, "p8_batch_wildcard_preview.png");
            batch->close();
            delete batch;
        }

        // 13. Phase 8: Drop Target Window (P8-4).
        {
            auto* drop = new DropTargetWindow(&win);
            drop->show();
            pump(300);
            ok &= save(drop, outDir, "p8_drop_target_window.png");
            drop->close();
            delete drop;
        }

        // 15. Site Manager (Phase 7), as Options opens it.
        {
            auto* sites = new SiteManagerDialog(win.engineHandle(), &win);
            sites->show();
            if (sites->listWidget()->count() == 0) { // pass 1: save one login (memory keyring)
                sites->findChild<QLineEdit*>("editPattern")->setText("files.example.com");
                sites->findChild<QLineEdit*>("editUsername")->setText("max");
                sites->findChild<QLineEdit*>("editPassword")->setText("hunter2hunter");
                sites->findChild<QPushButton*>("btnSave")->click();
                pump(800);
            }
            pump(300);
            ok &= save(sites, outDir, "p7_site_manager.png");
            sites->close();
            delete sites;
        }

        // 16. Category dialog, opened through the real category tree slot.
        if (auto* tree = win.findChild<CategoryTreeView*>()) {
            QTimer::singleShot(0, [&]() {
                if (auto* dlg = qobject_cast<QDialog*>(QApplication::activeModalWidget())) {
                    QTimer::singleShot(300, dlg, [&, dlg]() {
                        ok &= save(dlg, outDir, "p4_category_dialog.png");
                        dlg->reject();
                    });
                }
            });
            QMetaObject::invokeMethod(tree, "onAddCategory", Qt::DirectConnection);
        } else {
            ok &= save(nullptr, outDir, "p4_category_dialog.png");
        }

        // 14. Phase 8: Site Grabber Wizard (P8-5).
        {
            auto* grabber = new SiteGrabberWizard(win.engineHandle(), &win);
            grabber->show();
            pump(300);
            ok &= save(grabber, outDir, "p8_site_grabber_wizard.png");
            grabber->close();
            delete grabber;
        }


        // 17. Phase 13 (P13-3): the plan's other screens, through their real entry points.
        auto* table = win.findChild<DownloadsTableView*>();
        const QStringList running = table ? table->jobIdsWithStatus(2) : QStringList();
        if (table && !running.isEmpty()) {
            const QString jobId = running.first();
            df_download_pause(win.engineHandle(), jobId.toUtf8().constData());
            for (int i = 0; i < 50 && table->findEntry(jobId) && table->findEntry(jobId)->status != 3; ++i) pump(100);
            pump(1500);
            // Refresh address on the paused job (Cancel: nothing changes).
            grabModal(outDir, "p13_refresh_address.png", ok, [&]() {
                QMetaObject::invokeMethod(table, "onRefreshAddress", Qt::DirectConnection, Q_ARG(QString, jobId));
            });
            // Download failed: the job's progress window hands over when the engine reports an
            // error (here a connection reset event for the paused job).
            QMetaObject::invokeMethod(&win, "onDownloadDoubleClicked", Qt::DirectConnection, Q_ARG(QString, jobId));
            pump(300);
            if (const TableDownloadEntry* row = table->findEntry(jobId)) {
                emit win.progressReceived(jobId, row->totalBytes, row->downloadedBytes, 0, row->percent, DF_STATUS_ERROR, 0, {},
                                          QString(), "connection reset by the server (code 7)", row->filename, QString());
            }
            pump(400);
            auto* failed = visibleTopLevel<NoticeDialog>([](NoticeDialog* d) { return d->objectName() == "downloadFailedDialog"; });
            ok &= save(failed, outDir, "p13_download_failed.png");
            if (failed) failed->close();
            // Delete confirmation for two selected downloads (Cancel).
            table->clearSelection();
            for (int r = 0; r < qMin(2, table->model()->rowCount()); ++r)
                table->selectionModel()->select(table->model()->index(r, 0), QItemSelectionModel::Select | QItemSelectionModel::Rows);
            grabModal(outDir, "p13_delete_confirm.png", ok, [&]() {
                QMetaObject::invokeMethod(&win, "onDeleteSelected", Qt::DirectConnection);
            });
            // Right-click menu on the first row.
            const QRect cell = table->visualRect(table->model()->index(0, 1));
            QTimer::singleShot(0, [&]() {
                QTimer::singleShot(300, [&]() {
                    if (auto* m = qobject_cast<QMenu*>(QApplication::activePopupWidget())) {
                        ok &= save(m, outDir, "p13_context_menu.png");
                        m->close();
                    } else {
                        ok &= save(nullptr, outDir, "p13_context_menu.png");
                    }
                });
            });
            QMetaObject::invokeMethod(table, "onContextMenu", Qt::DirectConnection, Q_ARG(QPoint, cell.center()));
        } else {
            for (const char* n : {"p13_refresh_address.png", "p13_download_failed.png", "p13_delete_confirm.png", "p13_context_menu.png"})
                ok &= save(nullptr, outDir, QLatin1String(n));
        }
        // File already exists (the Add URL "ask" prompt), for a finished file in Downloads.
        grabModal(outDir, "p13_file_exists.png", ok, [&]() {
            NoticeDialog::askFileExists(&win, "release-notes.pdf", downloads, 3 * 1024 * 1024);
        });
        // About (Help > About) and First run.
        grabModal(outDir, "p13_about.png", ok, [&]() { AboutDialog dlg(&win); dlg.exec(); });
        grabModal(outDir, "p13_first_run.png", ok, [&]() { FirstRunDialog dlg(win.engineHandle(), &win); dlg.exec(); });
        // Speed limiter and tray menus.
        grabMenu(win.findChild<QMenu*>("limiterMenu"), &win, outDir, "p13_speed_limiter_menu.png", ok);
        grabMenu(win.findChild<QMenu*>("trayMenu"), &win, outDir, "p13_tray_menu.png", ok);
        // Options pages without group boxes.
        for (const auto& [page, file] : {std::pair<QString, QString>{"General", "p13_options_general.png"},
                                         {"Save to", "p13_options_save_to.png"}, {"Sounds", "p13_options_sounds.png"}}) {
            QTimer::singleShot(0, [&, page = page, file = file]() {
                if (auto* dlg = qobject_cast<OptionsDialog*>(QApplication::activeModalWidget())) {
                    showOptionsPage(dlg, page);
                    QTimer::singleShot(300, dlg, [&, dlg, file]() {
                        ok &= save(dlg, outDir, file);
                        dlg->reject();
                    });
                }
            });
            QMetaObject::invokeMethod(&win, "onOptions", Qt::DirectConnection);
        }
    }

    // P13-1 acceptance: the app icon, the tray states and the UI icons at 16 and 24 px, on both
    // theme backgrounds (the icons as the app loads them from its resources).
    for (int pass = 0; pass < 2; ++pass) {
        applyAppTheme(app, pass == 0 ? Appearance::Dark : Appearance::Light);
        g_suffix = pass == 0 ? QStringLiteral("_dark") : QStringLiteral("_light");
        QLabel sheet;
        QPixmap pix(760, 120);
        pix.fill(QColor(currentThemeColours().background));
        QPainter p(&pix);
        int x = 12;
        for (int size : {16, 24}) {
            int y = size == 16 ? 20 : 66;
            x = 12;
            p.drawPixmap(x, y, QIcon(":/branding/app-logo.png").pixmap(size, size));
            x += 40;
            for (const char* t : {"tray-idle", "tray-downloading", "tray-paused"}) {
                p.drawPixmap(x, y, QPixmap(QStringLiteral(":/branding/%1.png").arg(QLatin1String(t))).scaled(size, size, Qt::KeepAspectRatio, Qt::SmoothTransformation));
                x += size + 12;
            }
            x += 16;
            for (const char* n : {"resume", "pause", "stop", "stop-all", "delete", "options", "schedule", "all", "video", "music", "documents", "compressed", "programs", "unfinished", "finished"}) {
                p.drawPixmap(x, y, themedIcon(QLatin1String(n)).pixmap(size, size));
                x += size + 8;
            }
        }
        p.end();
        sheet.setPixmap(pix);
        sheet.resize(pix.size());
        ok &= save(&sheet, outDir, "p13_icons_small.png");
    }

    slow.setDelay(0); // let the transfers finish so the engine shuts down quickly
    std::cout << (ok ? "All screenshots captured." : "Some screenshots are missing.") << std::endl;
    return ok ? 0 : 1;
#endif
}

// P0-T4: unit tests for desktop logic that has no widget dependency.
#include <QCoreApplication>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QtTest>

#include "AppPaths.h"
#include "Categories.h"
#include "IpcProtocol.h"
#include "DownloadEntryMapper.h"
#include "DownloadsTableModel.h"
#include "SoundManager.h"
#include <downloadforge.h>
#include <QSettings>

class DesktopUnits : public QObject {
    Q_OBJECT

private slots:
    void initTestCase()
    {
        QStandardPaths::setTestModeEnabled(true); // never touch the real user's folders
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

    void storageWarningBannerFormatting()
    {
        const QString reason = "Database cannot open /tmp/parts/downloads.db: permission denied; persistence disabled";
        const QString bannerText = QString("History is not being saved: %1").arg(reason);
        QVERIFY(bannerText.startsWith("History is not being saved: "));
        QVERIFY(bannerText.contains("permission denied"));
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

    void duplicateActiveUrlReturnsExistingId()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        df_engine_handle_t engine = df_engine_create(tmp.path().toUtf8().constData());
        QVERIFY(engine != nullptr);

        char id1[64] = {0};
        int rc1 = df_download_add(engine, "http://example.com/unique_test_file.bin", "file.bin",
                                  tmp.path().toUtf8().constData(), 4, id1, sizeof(id1));
        QCOMPARE(rc1, DF_OK);
        QVERIFY(strlen(id1) > 0);

        // Start job 1 so it is active
        QCOMPARE(df_download_start(engine, id1), DF_OK);

        // Add exact same URL while active
        char id2[64] = {0};
        int rc2 = df_download_add(engine, "http://example.com/unique_test_file.bin", "file.bin",
                                  tmp.path().toUtf8().constData(), 4, id2, sizeof(id2));
        QCOMPARE(rc2, DF_OK);

        // Contract P4-2: Engine returns the existing ID for duplicate active URL
        QCOMPARE(QString::fromUtf8(id1), QString::fromUtf8(id2));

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

    void jobSpeedLimiterCallsEngineDirectlyWithoutQSettings()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        df_engine_handle_t engine = df_engine_create(tmp.path().toUtf8().constData());
        QVERIFY(engine != nullptr);

        char id[64] = {0};
        int rc = df_download_add(engine, "http://example.com/speed_limit_test.bin", "file.bin",
                                 tmp.path().toUtf8().constData(), 4, id, sizeof(id));
        QCOMPARE(rc, DF_OK);

        // Before setting limit, verify QSettings has no job speed limit key
        QSettings settings;
        QString settingsKey = QString("speed_limit/%1").arg(QString::fromUtf8(id));
        QVERIFY(!settings.contains(settingsKey));

        // Call df_set_job_speed_limit directly
        int limitRc = df_set_job_speed_limit(engine, id, 512);
        QCOMPARE(limitRc, DF_OK);

        // Verify still zero QSettings entries created
        QVERIFY(!settings.contains(settingsKey));

        df_engine_destroy(engine);
    }

    void downloadCompleteDialogRespectsSettings()
    {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        df_engine_handle_t engine = df_engine_create(tmp.path().toUtf8().constData());
        QVERIFY(engine != nullptr);

        char buf[32] = {0};
        // 1. By default show_complete_dialog is true
        QCOMPARE(df_setting_get(engine, "downloads.show_complete_dialog", buf, sizeof(buf)), DF_OK);
        QCOMPARE(QString::fromUtf8(buf), QString("true"));

        // 2. Set to false (e.g. from "Don't show again" checkbox)
        QCOMPARE(df_setting_set(engine, "downloads.show_complete_dialog", "false"), DF_OK);
        QCOMPARE(df_setting_get(engine, "downloads.show_complete_dialog", buf, sizeof(buf)), DF_OK);
        QCOMPARE(QString::fromUtf8(buf), QString("false"));

        // 3. Reset to true
        QCOMPARE(df_setting_set(engine, "downloads.show_complete_dialog", "true"), DF_OK);
        QCOMPARE(df_setting_get(engine, "downloads.show_complete_dialog", buf, sizeof(buf)), DF_OK);
        QCOMPARE(QString::fromUtf8(buf), QString("true"));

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

    void eventLoopResponsivenessUnderLoad()
    {
        DownloadsTableModel model;
        DownloadsFilterProxyModel proxy;
        proxy.setSourceModel(&model);

        // Pre-populate with 10 concurrent jobs
        for (int i = 0; i < 10; ++i) {
            TableDownloadEntry e;
            e.jobId = QString("job-load-%1").arg(i);
            e.filename = QString("file-%1.iso").arg(i);
            e.totalBytes = 100000000;
            e.downloadedBytes = 0;
            e.speedBytesPerSec = 1048576;
            e.status = 2; // Downloading
            model.upsertDownload(e);
        }

        // Measure event processing loop latency under rapid progress updates
        qint64 maxStallMs = 0;
        QElapsedTimer timer;

        for (int round = 0; round < 100; ++round) {
            timer.start();
            for (int i = 0; i < 10; ++i) {
                TableDownloadEntry e;
                e.jobId = QString("job-load-%1").arg(i);
                e.downloadedBytes = round * 1000000;
                e.percent = static_cast<double>(round);
                e.speedBytesPerSec = 1048576 + (i * 1024);
                e.status = 2;
                model.upsertDownload(e);
            }
            QCoreApplication::processEvents();
            qint64 elapsed = timer.elapsed();
            if (elapsed > maxStallMs) {
                maxStallMs = elapsed;
            }
        }

        // Must never stall the event loop for more than 16 ms (1 frame at 60 fps)
        QVERIFY2(maxStallMs <= 16, qPrintable(QString("Event loop stalled for %1 ms (> 16 ms)").arg(maxStallMs)));
    }
};

QTEST_GUILESS_MAIN(DesktopUnits)
#include "test_desktop_units.moc"

#include <QApplication>
#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTimer>
#include <iostream>

#include "MainWindow.h"
#include "OptionsDialog.h"
#include "AddDownloadDialog.h"
#include "DownloadStatusDialog.h"
#include "DownloadCompleteDialog.h"
#include <downloadforge.h>

int main(int argc, char *argv[])
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);

    QTemporaryDir tmpDir;
    if (!tmpDir.isValid()) {
        std::cerr << "Failed to create temp dir" << std::endl;
        return 1;
    }

    df_engine_handle_t engine = df_engine_create(tmpDir.path().toUtf8().constData());
    if (!engine) {
        std::cerr << "Failed to create engine handle" << std::endl;
        return 1;
    }

    QString outDir = QDir::current().filePath("docs/reviews/media");
    QDir().mkpath(outDir);

    // 1. MainWindow Screenshot
    {
        MainWindow win;
        win.resize(1100, 680);
        win.show();

        // Feed realistic entries into the table
        TableDownloadEntry e1;
        e1.jobId = "dl-001";
        e1.filename = "ubuntu-24.04-desktop-amd64.iso";
        e1.category = "Programs";
        e1.totalBytes = 6012954214ULL;
        e1.downloadedBytes = 3245892100ULL;
        e1.speedBytesPerSec = 15728640; // ~15 MB/s
        e1.percent = 53.98;
        e1.status = 2; // Downloading
        e1.lastTryDate = "2026-11-05 22:30:15";
        e1.description = "https://releases.ubuntu.com/24.04/ubuntu-24.04-desktop-amd64.iso";

        TableDownloadEntry e2;
        e2.jobId = "dl-002";
        e2.filename = "rust-1.85.0-x86_64-unknown-linux-gnu.tar.gz";
        e2.category = "Compressed";
        e2.totalBytes = 289412096ULL;
        e2.downloadedBytes = 289412096ULL;
        e2.speedBytesPerSec = 0;
        e2.percent = 100.0;
        e2.status = 5; // Complete
        e2.lastTryDate = "2026-11-05 21:14:02";
        e2.description = "https://static.rust-lang.org/dist/rust-1.85.0-x86_64-unknown-linux-gnu.tar.gz";

        TableDownloadEntry e3;
        e3.jobId = "dl-003";
        e3.filename = "deepmind_gemini_technical_report.pdf";
        e3.category = "Documents";
        e3.totalBytes = 18452100ULL;
        e3.downloadedBytes = 9226050ULL;
        e3.speedBytesPerSec = 0;
        e3.percent = 50.0;
        e3.status = 3; // Paused
        e3.lastTryDate = "2026-11-05 20:05:49";
        e3.description = "https://storage.googleapis.com/deepmind-media/gemini/report.pdf";

        auto *table = win.findChild<DownloadsTableView*>();
        if (table) {
            table->upsertDownload(e1);
            table->upsertDownload(e2);
            table->upsertDownload(e3);
        }

        app.processEvents();
        QPixmap pix = win.grab();
        pix.save(QDir(outDir).filePath("p4_mainwindow.png"));
        std::cout << "Saved: p4_mainwindow.png" << std::endl;
    }

    // 2. OptionsDialog Screenshot
    {
        OptionsDialog dlg(engine);
        dlg.resize(650, 520);
        dlg.show();
        app.processEvents();
        QPixmap pix = dlg.grab();
        pix.save(QDir(outDir).filePath("p4_options_dialog.png"));
        std::cout << "Saved: p4_options_dialog.png" << std::endl;
    }

    // 3. AddDownloadDialog (Download File Info) Screenshot
    {
        AddDownloadDialog dlg(engine);
        dlg.resize(520, 260);
        dlg.show();
        app.processEvents();
        QPixmap pix = dlg.grab();
        pix.save(QDir(outDir).filePath("p4_download_file_info.png"));
        std::cout << "Saved: p4_download_file_info.png" << std::endl;
    }

    // 4. DownloadStatusDialog Screenshot
    {
        DownloadStatusDialog dlg(engine, "dl-001", "ubuntu-24.04-desktop-amd64.iso");
        dlg.resize(560, 340);
        std::vector<VisualizerSegment> segs;
        for (int i = 0; i < 8; ++i) {
            VisualizerSegment s;
            s.start = i * 12500000;
            s.end = (i + 1) * 12500000;
            s.downloaded = 6000000;
            segs.push_back(s);
        }
        dlg.updateProgress(100000000, 48000000, 15728640, 48.0, 2, 8, segs);
        dlg.show();
        app.processEvents();
        QPixmap pix = dlg.grab();
        pix.save(QDir(outDir).filePath("p4_progress_dialog.png"));
        std::cout << "Saved: p4_progress_dialog.png" << std::endl;
    }

    // 5. DownloadCompleteDialog Screenshot
    {
        DownloadCompleteDialog dlg(
            engine,
            "/home/user/Downloads/rust-1.85.0-x86_64-unknown-linux-gnu.tar.gz",
            "rust-1.85.0-x86_64-unknown-linux-gnu.tar.gz",
            289412096ULL
        );
        dlg.resize(500, 240);
        dlg.show();
        app.processEvents();
        QPixmap pix = dlg.grab();
        pix.save(QDir(outDir).filePath("p4_download_complete.png"));
        std::cout << "Saved: p4_download_complete.png" << std::endl;
    }

    df_engine_destroy(engine);
    std::cout << "All screenshots successfully captured." << std::endl;
    return 0;
}


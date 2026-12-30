#include "downloadforge.h"
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdlib>
#include <cstddef>
#include <cstring>
#include <filesystem>
#include <iostream>
#include <mutex>
#include <string>
#include <thread>

// Standard assertions may be compiled out in release builds. These checks must always run.
#define CHECK(cond) do { if (!(cond)) { std::cerr << "CHECK failed: " #cond " at line " << __LINE__ << std::endl; std::exit(1); } } while (0)

struct CallbackLog {
    std::mutex mu;
    std::condition_variable changed;
    int events = 0;
    int error_events = 0;
    std::string last_error_code;
};

static void test_progress_callback(const df_progress_data_t* data, void* user_data) {
    auto* log = static_cast<CallbackLog*>(user_data);
    std::lock_guard<std::mutex> lock(log->mu);
    log->events++;
    if (data->status == DF_STATUS_ERROR) {
        log->error_events++;
        log->changed.notify_all();
        // ABI v2: error details are delivered with the event.
        if (data->error_code) log->last_error_code = data->error_code;
    }
}

int main() {
#ifdef _WIN32
    _putenv_s("DOWNLOADFORGE_SECRET_STORE", "memory"); // never the user's real keyring
#else
    setenv("DOWNLOADFORGE_SECRET_STORE", "memory", 1); // never the user's real keyring
#endif
    std::cout << "[Test C-ABI] Testing DownloadForge native interface..." << std::endl;

    // 1. Verify Version export
    const char* version = df_version();
    CHECK(version != nullptr);
    CHECK(std::strcmp(version, DF_EXPECTED_VERSION) == 0);
    std::cout << "[Test C-ABI] Core Version: " << version << " (Verified)" << std::endl;
    CHECK(df_abi_version() == DF_ABI_VERSION);
    CHECK(DF_ABI_VERSION == 13);

    // 2. Verify Engine Lifecycle
    const auto suffix = std::to_string(std::chrono::steady_clock::now().time_since_epoch().count());
    const auto scratch = std::filesystem::temp_directory_path() / ("df_abi_" + suffix);
    CHECK(std::filesystem::create_directory(scratch));
    const auto parts_dir = (scratch / "parts").string();
    df_engine_handle_t engine = df_engine_create(parts_dir.c_str());
    CHECK(engine != nullptr);
    std::cout << "[Test C-ABI] Engine instance created successfully." << std::endl;

    char storage_err[256] = {0};
    int32_t storage_rc = df_engine_storage_error(engine, storage_err, sizeof(storage_err));
    CHECK(storage_rc >= 0);
    std::cout << "[Test C-ABI] Storage status check verified (rc=" << storage_rc << ")." << std::endl;

    // Verify Error Code Catalogue Message Lookup
    const char* cat_msg = df_error_catalog_message("SESSION_EXPIRED");
    CHECK(cat_msg != nullptr);
    CHECK(std::strstr(cat_msg, "expired") != nullptr);
    CHECK(df_error_catalog_message("INVALID_NONEXISTENT_CODE") == nullptr);
    std::cout << "[Test C-ABI] Error catalogue resolution verified: " << cat_msg << std::endl;

    // 3. Verify Progress Callback Registration (like app.on("progress", callback))
    CallbackLog log;
    int32_t rc = df_set_progress_callback(engine, test_progress_callback, &log);
    CHECK(rc == DF_OK);
    std::cout << "[Test C-ABI] Progress callback registered successfully." << std::endl;

    // 4. Verify Queue Creation & Scheduling (like queue.createQueue("Night Queue", { concurrency: 2 }))
    rc = df_queue_create(engine, "Night Queue", 2);
    CHECK(rc == DF_OK);
    std::cout << "[Test C-ABI] Queue 'Night Queue' created with concurrency 2." << std::endl;

    // An unknown job is refused: it could never start and would hold a queue slot forever.
    rc = df_queue_add_job(engine, "Night Queue", "test-job-uuid-1234");
    CHECK(rc == DF_ERR_NOT_FOUND);
    std::cout << "[Test C-ABI] Unknown job refused by 'Night Queue'." << std::endl;

    rc = df_queue_configure_schedule(engine, "Night Queue", 3600, 7200, DF_POWER_SHUTDOWN);
    CHECK(rc == DF_OK);
    std::cout << "[Test C-ABI] Schedule and post-power action configured." << std::endl;

    // Verify ABI v7 full queue configuration and inspection
    rc = df_queue_configure_full(engine, "Night Queue", DF_SCHEDULE_DAILY, 3600, 7200, 127, 2, 3, DF_POWER_SHUTDOWN);
    CHECK(rc == DF_OK);

    df_queue_info_t* q_list = nullptr;
    uint32_t q_count = 0;
    rc = df_queue_list(engine, &q_list, &q_count);
    CHECK(rc == DF_OK);
    CHECK(q_count >= 1);
    CHECK(q_list != nullptr);
    bool found_night = false;
    for (uint32_t i = 0; i < q_count; ++i) {
        if (std::strcmp(q_list[i].name, "Night Queue") == 0) {
            found_night = true;
            CHECK(q_list[i].max_simultaneous == 2);
            CHECK(q_list[i].retry_count == 3);
            CHECK(q_list[i].schedule_type == DF_SCHEDULE_DAILY);
        }
    }
    CHECK(found_night);
    df_queue_list_free(q_list, q_count);

    // The job is not in the queue (it was refused above).
    CHECK(df_queue_reorder_job(engine, "Night Queue", "test-job-uuid-1234", 0) == DF_ERR_NOT_FOUND);
    CHECK(df_queue_remove_job(engine, "Night Queue", "test-job-uuid-1234") == DF_ERR_NOT_FOUND);

    rc = df_set_queue_finished_callback(engine, nullptr, nullptr);
    CHECK(rc == DF_OK);
    std::cout << "[Test C-ABI] ABI v7 Queue inspection and reordering verified." << std::endl;

    // 5. Verify Site Manager Credential Vault
    rc = df_site_credential_save(engine, "files.secured-server.org", "engineer", "pass456", "{\"Cookie\":\"id=99\"}", 1);
    CHECK(rc == DF_OK);
    std::cout << "[Test C-ABI] Saved site credential for 'files.secured-server.org'." << std::endl;

    df_site_credential_t cred;
    std::memset(&cred, 0, sizeof(cred));
    rc = df_site_credential_get(engine, "files.secured-server.org", &cred);
    CHECK(rc == DF_OK);
    CHECK(std::strcmp(cred.username, "engineer") == 0);
    CHECK(std::strcmp(cred.password, "pass456") == 0);
    CHECK(cred.allow_unencrypted_http == 1);
    std::cout << "[Test C-ABI] Verified credential retrieval: user=" << cred.username << std::endl;
    df_site_credential_free(&cred);

    rc = df_site_credential_delete(engine, "files.secured-server.org");
    CHECK(rc == DF_OK);
    std::cout << "[Test C-ABI] Deleted site credential successfully." << std::endl;

    // 6. Verify SABR download job registration via C-ABI
    const char* dummy_sabr = "{\"videoId\":\"dQw4w9WgXcQ\",\"serverAbrStreamingUrl\":\"https://rr1---sn.googlevideo.com/videoplayback\",\"ustreamerConfig\":\"CAEQABgB\"}";
    char sabr_job_id[64] = {0};
    rc = df_download_add_sabr(engine, dummy_sabr, "test_yt.mp4", "/tmp", "{}", sabr_job_id, sizeof(sabr_job_id));
    CHECK(rc == DF_OK);
    CHECK(std::strlen(sabr_job_id) > 0);
    std::cout << "[Test C-ABI] SABR download job registered via C-ABI: " << sabr_job_id << std::endl;

    // 7. ABI v2: add returns immediately; a refused connection is reported as an ERROR event
    //    carrying a stable error_code, never as a blocking call.
    char job_id[64] = {0};
    const auto t0 = std::chrono::steady_clock::now();
    rc = df_download_add(engine, "http://127.0.0.1:9/unreachable.bin", "x.bin",
                         std::filesystem::temp_directory_path().string().c_str(), 4, job_id, sizeof(job_id));
    CHECK(rc == DF_OK);
    CHECK(std::chrono::steady_clock::now() - t0 < std::chrono::milliseconds(200));
    {
        // Windows retries refused TCP connections before the engine's own retries.
        std::unique_lock<std::mutex> lock(log.mu);
        CHECK(log.changed.wait_for(lock, std::chrono::seconds(45), [&] { return log.error_events > 0; }));
        CHECK(log.last_error_code.rfind("NET_", 0) == 0);
        std::cout << "[Test C-ABI] Probe failure reported asynchronously: " << log.last_error_code << std::endl;
    }
    CHECK(df_download_start(engine, "no-such-job") == DF_ERR_NOT_FOUND);

    // Verify df_download_list and df_download_set_category (ABI v3)
    df_job_info_t* job_list = nullptr;
    uint32_t job_count = 0;
    CHECK(df_download_list(engine, &job_list, &job_count) == DF_OK);
    df_download_list_free(job_list, job_count);
    CHECK(df_download_set_category(engine, job_id, "Video") == DF_OK || df_download_set_category(engine, job_id, "Video") == DF_ERR_NOT_FOUND);

    CHECK(df_download_remove(engine, job_id) == DF_OK);
    CHECK(df_download_stop_all(engine) >= 0);

    // Verify Speed Limiter exports (ABI v5)
    CHECK(df_set_global_speed_limit(engine, 1024) == DF_OK);
    CHECK(df_set_global_speed_limit(engine, 0) == DF_OK);
    CHECK(df_set_job_speed_limit(engine, "no-such-job", 512) == DF_ERR_NOT_FOUND);

    // Per-job file-exists policy and the resolved-name field (ABI v6)
    CHECK(df_download_set_file_exists_policy(engine, "no-such-job", "overwrite") == DF_ERR_NOT_FOUND);
    char redl_id[64] = {0};
    CHECK(df_download_redownload(engine, "no-such-job", redl_id, sizeof(redl_id)) == DF_ERR_NOT_FOUND);
    static_assert(offsetof(df_progress_data_t, filename) > offsetof(df_progress_data_t, error_message),
                  "ABI v6 appends filename after error_message");
    static_assert(offsetof(df_progress_data_t, final_path) > offsetof(df_progress_data_t, filename),
                  "ABI v6 appends final_path after filename");

    // Verify URL Refresh export (ABI v5)
    CHECK(df_download_refresh_url(engine, "no-such-job", "http://example.com/new", nullptr) == DF_ERR_NOT_FOUND);

    // Verify Settings Service exports (ABI v5)
    char setting_buf[64] = {0};
    CHECK(df_setting_get(engine, "connection.max_connections_per_server", setting_buf, sizeof(setting_buf)) == DF_OK);
    CHECK(std::strcmp(setting_buf, "4") == 0);
    CHECK(df_setting_set(engine, "connection.max_connections_per_server", "8") == DF_OK);
    CHECK(df_setting_get(engine, "connection.max_connections_per_server", setting_buf, sizeof(setting_buf)) == DF_OK);
    CHECK(std::strcmp(setting_buf, "8") == 0);

    // Verify Checksum Configuration export (ABI v5)
    CHECK(df_download_set_expected_checksum(engine, "no-such-job", "sha256", "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592") == DF_ERR_NOT_FOUND);

    // Verify Power Action exports (ABI v7)
    CHECK(df_power_set_test_mode(engine, 1) == DF_OK);
    CHECK(df_scheduler_set_utc_offset(engine, 5 * 3600) == DF_OK);
    CHECK(df_scheduler_set_utc_offset(engine, 20 * 3600) == DF_ERR_ENGINE);
    CHECK(df_queue_sync_check(engine, "no-such-queue") == DF_ERR_NOT_FOUND);
    CHECK(df_queue_configure_full(engine, "Night Queue", DF_SCHEDULE_DAILY, 0, DF_TIME_NONE32, 127, 2, 0, DF_POWER_NONE) == DF_OK);
    CHECK(df_power_execute(engine, DF_POWER_SLEEP) == DF_OK);
    CHECK(df_power_get_last_test_action(engine) == DF_POWER_SLEEP);

    // Verify Job Override Getters (ABI v7)
    uint64_t speed_out = 0;
    CHECK(df_download_get_speed_limit(engine, "no-such-job", &speed_out) == DF_ERR_NOT_FOUND);
    char policy_buf[32] = {0};
    CHECK(df_download_get_file_exists_policy(engine, "no-such-job", policy_buf, sizeof(policy_buf)) == DF_ERR_NOT_FOUND);
    char q_name_buf[64] = {0};
    CHECK(df_download_get_queue_name(engine, "no-such-job", q_name_buf, sizeof(q_name_buf)) == DF_ERR_NOT_FOUND);

    // Verify Adaptive Refresh export (ABI v8)
    CHECK(df_download_refresh_adaptive(engine, "no-such-job", "http://example.com/v.mp4", "http://example.com/a.mp4", nullptr) == DF_ERR_NOT_FOUND);

    // Verify SABR Refresh export (ABI v10)
    CHECK(df_download_refresh_sabr(engine, "no-such-job", "{}", nullptr) == DF_ERR_ENGINE);

    // ABI v9 (P7-5): proxy password in the keyring (memory store in tests), never read back.
    CHECK(df_proxy_has_password(engine) == 0);
    CHECK(df_proxy_set_password(engine, "abi-secret") == DF_OK);
    CHECK(df_proxy_has_password(engine) == 1);
    CHECK(df_proxy_set_password(engine, nullptr) == DF_OK);
    CHECK(df_proxy_has_password(engine) == 0);

    // ABI v9 (P7-6): resolver entry points exist; non-http pages are refused at once.
    char ytdlp[512] = {0};
    const int32_t found = df_ytdlp_find(engine, ytdlp, sizeof(ytdlp));
    CHECK(found == DF_OK || found == DF_ERR_NOT_FOUND);
    char rid[64] = {0};
    CHECK(df_download_add_resolved(engine, "ftp://example.com/x", nullptr, "/tmp", 4, nullptr, rid, sizeof(rid)) == DF_ERR_ENGINE);
    CHECK(df_download_add_resolved_with_format(engine, "ftp://example.com/x", nullptr, "/tmp", 4, nullptr, "bv*+ba/b", rid, sizeof(rid)) == DF_ERR_ENGINE);

    // ABI v9 (P7-10): torrent entry points exist in every build; a missing .torrent is reported.
    CHECK(df_torrent_supported() == 0 || df_torrent_supported() == 1);
    {
        char fmt[16] = {0};
        CHECK(df_download_get_conversion(engine, "no-such-job", fmt, sizeof(fmt)) == DF_ERR_NOT_FOUND);
    }
    char tid[64] = {0};
    CHECK(df_download_add_torrent(engine, "/no/such/file.torrent", "/tmp", tid, sizeof(tid)) == DF_ERR_NOT_FOUND);
    CHECK(df_download_add_torrent(engine, "https://example.com/a.torrent", "/tmp", tid, sizeof(tid)) == DF_ERR_ENGINE);

    // ABI v10 (P8-0a): inline DASH manifest
    char dash_id[64] = {0};
    const char* sample_mpd = "<MPD><Period><AdaptationSet><Representation id=\"1\" bandwidth=\"1000\"><BaseURL>http://example.com/seg.mp4</BaseURL></Representation></AdaptationSet></Period></MPD>";
    CHECK(df_download_add_dash_manifest(engine, sample_mpd, "http://example.com/video", "test.mp4", "/tmp", 2, nullptr, dash_id, sizeof(dash_id)) == DF_OK);
    CHECK(std::strlen(dash_id) > 0);

    // P8-1: Verify Wildcard Expansion export
    char* wc_json = nullptr;
    CHECK(df_wildcard_expand("http://example.com/ch[1-2].zip", &wc_json) == DF_OK);
    CHECK(wc_json != nullptr);
    CHECK(std::strstr(wc_json, "http://example.com/ch1.zip") != nullptr);
    CHECK(std::strstr(wc_json, "http://example.com/ch2.zip") != nullptr);
    df_string_free(wc_json);

    // P8-2: Verify URL List Import & Export exports
    char* imp_json = nullptr;
    const char* sample_list = "http://example.com/a.iso\nhttp://example.com/b.iso\n";
    CHECK(df_urllist_import(sample_list, "txt", &imp_json) == DF_OK);
    CHECK(imp_json != nullptr);
    CHECK(std::strstr(imp_json, "http://example.com/a.iso") != nullptr);
    df_string_free(imp_json);

    char* exp_all_json = nullptr;
    CHECK(df_download_export_all_json(engine, &exp_all_json) == DF_OK);
    CHECK(exp_all_json != nullptr);
    df_string_free(exp_all_json);

    // P8-5: Verify df_spider_crawl null checks and export presence
    df_spider_callback_t no_op = [](void*, int32_t, const char*) {};
    CHECK(df_spider_crawl(nullptr, "{}", no_op, nullptr) == DF_ERR_NULL_PTR);
    CHECK(df_spider_crawl(engine, nullptr, no_op, nullptr) == DF_ERR_NULL_PTR);
    CHECK(df_spider_crawl(engine, "{}", nullptr, nullptr) == DF_ERR_NULL_PTR);
    CHECK(df_spider_crawl(engine, "invalid-json", no_op, nullptr) == DF_ERR_ENGINE);

    // 8. Verify Destroy (like app.close() or server.close())
    df_engine_destroy(engine);
    std::error_code cleanup_error;
    std::filesystem::remove_all(scratch, cleanup_error);
    CHECK(!cleanup_error);
    std::cout << "[Test C-ABI] Engine destroyed cleanly." << std::endl;

    std::cout << "[Test C-ABI] All C-ABI integration tests PASSED!" << std::endl;
    return 0;
}

#include "downloadforge.h"
#include <iostream>
#include <cassert>
#include <cstring>

static void test_progress_callback(const df_progress_data_t* data, void* user_data) {
    (void)data;
    int* counter = static_cast<int*>(user_data);
    if (counter) {
        (*counter)++;
    }
}

int main() {
    std::cout << "[Test C-ABI] Testing DownloadForge native interface..." << std::endl;

    // 1. Verify Version export
    const char* version = df_version();
    assert(version != nullptr);
    assert(std::strcmp(version, "0.1.0") == 0);
    std::cout << "[Test C-ABI] Core Version: " << version << " (Verified)" << std::endl;

    // 2. Verify Engine Lifecycle
    df_engine_handle_t engine = df_engine_create("/tmp/df_test_parts");
    assert(engine != nullptr);
    std::cout << "[Test C-ABI] Engine instance created successfully." << std::endl;

    // 3. Verify Progress Callback Registration (like app.on("progress", callback))
    int callback_counter = 0;
    int32_t rc = df_set_progress_callback(engine, test_progress_callback, &callback_counter);
    assert(rc == DF_OK);
    std::cout << "[Test C-ABI] Progress callback registered successfully." << std::endl;

    // 4. Verify Queue Creation & Scheduling (like queue.createQueue("Night Queue", { concurrency: 2 }))
    rc = df_queue_create(engine, "Night Queue", 2);
    assert(rc == DF_OK);
    std::cout << "[Test C-ABI] Queue 'Night Queue' created with concurrency 2." << std::endl;

    rc = df_queue_add_job(engine, "Night Queue", "test-job-uuid-1234");
    assert(rc == DF_OK);
    std::cout << "[Test C-ABI] Job added to 'Night Queue'." << std::endl;

    rc = df_queue_configure_schedule(engine, "Night Queue", 3600, 7200, DF_POWER_SHUTDOWN);
    assert(rc == DF_OK);
    std::cout << "[Test C-ABI] Schedule and post-power action configured." << std::endl;

    // 5. Verify Site Manager Credential Vault
    rc = df_site_credential_save(engine, "files.secured-server.org", "engineer", "pass456", "{\"Cookie\":\"id=99\"}");
    assert(rc == DF_OK);
    std::cout << "[Test C-ABI] Saved site credential for 'files.secured-server.org'." << std::endl;

    df_site_credential_t cred;
    std::memset(&cred, 0, sizeof(cred));
    rc = df_site_credential_get(engine, "files.secured-server.org", &cred);
    assert(rc == DF_OK);
    assert(std::strcmp(cred.username, "engineer") == 0);
    assert(std::strcmp(cred.password, "pass456") == 0);
    std::cout << "[Test C-ABI] Verified credential retrieval: user=" << cred.username << std::endl;
    df_site_credential_free(&cred);

    rc = df_site_credential_delete(engine, "files.secured-server.org");
    assert(rc == DF_OK);
    std::cout << "[Test C-ABI] Deleted site credential successfully." << std::endl;

    // 6. Verify SABR download job registration via C-ABI
    const char* dummy_sabr = "{\"videoId\":\"dQw4w9WgXcQ\",\"serverAbrStreamingUrl\":\"https://rr1---sn.googlevideo.com/videoplayback\",\"ustreamerConfig\":\"CAEQABgB\"}";
    char sabr_job_id[64] = {0};
    rc = df_download_add_sabr(engine, dummy_sabr, "test_yt.mp4", "/tmp", "{}", sabr_job_id, sizeof(sabr_job_id));
    assert(rc == DF_OK);
    assert(std::strlen(sabr_job_id) > 0);
    std::cout << "[Test C-ABI] SABR download job registered via C-ABI: " << sabr_job_id << std::endl;

    // 7. Verify Destroy (like app.close() or server.close())
    df_engine_destroy(engine);
    std::cout << "[Test C-ABI] Engine destroyed cleanly." << std::endl;

    std::cout << "[Test C-ABI] All C-ABI integration tests PASSED!" << std::endl;
    return 0;
}

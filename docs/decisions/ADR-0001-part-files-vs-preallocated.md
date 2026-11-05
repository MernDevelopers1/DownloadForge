# ADR 0001: Part Files vs Preallocated Sparse File

## Status
Accepted (Recorded from Phase 1 Task P1-4)

## Context
In early downloader architectures, multi-connection segment downloads created separate partial files on disk for each worker (e.g. `file.ext.part0`, `file.ext.part1`). When all segments finished, the downloader executed a stitching phase, reading every part file sequentially and appending it into the final destination file. For multi-gigabyte files (e.g., ISOs, 4K videos, game archives), this stitching step caused severe disk I/O bottlenecks, doubled disk space requirements during assembly, and caused noticeable UI delays at 99%.

## Decision
1. For downloads with a known `Content-Length`, DownloadForge allocates a single sparse file (`<job_id>.dfpart`) and utilizes positional writes (`pwrite` / `FileExt::write_all_at`) concurrently from all worker threads.
2. Separate part files are used exclusively as a fallback when the server does not report total file size or when range requests are unsupported.
3. On completion, the preallocated sparse file is finalized via an atomic filesystem `rename()` to the target destination path (or staged copy with `sync_all()` on cross-device filesystems).

## Consequences
- **Zero Assembly Latency**: Finalization is instantaneous ($O(1)$) on the same filesystem.
- **Disk Efficiency**: Eliminates peak double-disk space usage during file assembly.
- **Data Safety**: Verified byte offsets eliminate the possibility of segment overlap or gap corruption.

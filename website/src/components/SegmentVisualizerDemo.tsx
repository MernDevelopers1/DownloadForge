"use client";

import { useEffect, useState } from "react";
import { Pause, Play, RotateCcw, Zap } from "lucide-react";

interface Segment {
  id: number;
  start: number;
  end: number;
  progress: number;
  speed: number;
}

const INITIAL_SEGMENTS: Segment[] = Array.from({ length: 8 }, (_, idx) => ({
  id: idx + 1,
  start: idx * 12.5,
  end: (idx + 1) * 12.5,
  progress: 0,
  speed: 0.7 + ((idx * 37) % 10) * 0.12,
}));

export function SegmentVisualizerDemo() {
  const [segments, setSegments] = useState<Segment[]>(INITIAL_SEGMENTS);
  const [singleProgress, setSingleProgress] = useState(0);
  const [running, setRunning] = useState(true);
  const [resplitCount, setResplitCount] = useState(0);

  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => {
      setSegments((prev) => {
        const allDone = prev.every((s) => s.progress >= 100);
        if (allDone) {
          return prev;
        }
        const next = prev.map((seg) => {
          if (seg.progress >= 100) return seg;
          const step = seg.speed * 2.4;
          return { ...seg, progress: Math.min(100, seg.progress + step) };
        });

        // Simulate IDM-style dynamic work-stealing: finished workers boost the slowest active segment
        const finishedCount = next.filter((s) => s.progress >= 100).length;
        if (finishedCount > 0 && finishedCount < next.length) {
          let slowestIdx = -1;
          let minProg = 100;
          next.forEach((s, i) => {
            if (s.progress < minProg) {
              minProg = s.progress;
              slowestIdx = i;
            }
          });
          if (slowestIdx >= 0 && next[slowestIdx].progress < 96) {
            next[slowestIdx] = {
              ...next[slowestIdx],
              progress: Math.min(100, next[slowestIdx].progress + finishedCount * 0.9),
            };
            setResplitCount((c) => Math.min(12, c + (finishedCount >= 2 ? 1 : 0)));
          }
        }
        return next;
      });

      setSingleProgress((p) => (p >= 100 ? 100 : Math.min(100, p + 0.65)));
    }, 120);

    return () => window.clearInterval(timer);
  }, [running]);

  const totalMulti =
    segments.reduce((acc, s) => acc + s.progress, 0) / segments.length;
  const activeWorkers = segments.filter((s) => s.progress < 100).length;
  const completed = totalMulti >= 99.9;

  function reset() {
    setSegments(INITIAL_SEGMENTS);
    setSingleProgress(0);
    setResplitCount(0);
    setRunning(true);
  }

  return (
    <div className="df-card p-5 sm:p-6">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border pb-4">
        <div>
          <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-active">
            <Zap className="h-3.5 w-3.5" />
            <span>Dynamic Chunk Segmentation</span>
          </div>
          <h3 className="mt-1 text-lg font-semibold text-fg">
            Live Multi-Connection Work Stealing
          </h3>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setRunning((r) => !r)}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-border bg-raised px-3 text-xs font-medium text-fg transition-colors hover:border-active/60"
          >
            {running ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
            <span>{running ? "Pause" : "Resume"}</span>
          </button>
          <button
            type="button"
            onClick={reset}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-border bg-canvas-deep px-3 text-xs font-medium text-muted transition-colors hover:text-fg"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            <span>Replay</span>
          </button>
        </div>
      </div>

      {/* DownloadForge 8-segment dynamic bar */}
      <div className="mt-5 space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
          <span className="font-medium text-fg">
            DownloadForge (Dynamic Range Re-Splitting — up to 32 connections)
          </span>
          <span className="font-mono text-active">
            {completed
              ? "Complete • SHA-256 verified"
              : `${totalMulti.toFixed(0)}% • ${activeWorkers} active • ${resplitCount} re-splits`}
          </span>
        </div>

        <div className="grid grid-cols-8 gap-1 rounded-[var(--df-radius-control)] border border-border bg-canvas-deep p-1.5">
          {segments.map((seg) => {
            const done = seg.progress >= 100;
            return (
              <div
                key={seg.id}
                className="relative h-7 overflow-hidden rounded-md bg-surface"
                title={`Segment #${seg.id}: ${seg.progress.toFixed(0)}%`}
              >
                <div
                  className="h-full transition-[width] duration-150"
                  style={{
                    width: `${seg.progress}%`,
                    background: done
                      ? "var(--segment-fill-done)"
                      : "linear-gradient(90deg, var(--segment-fill-a), var(--segment-fill-b))",
                  }}
                />
                <span className="pointer-events-none absolute inset-0 flex items-center justify-center font-mono text-[10px] font-semibold text-fg/90 mix-blend-normal">
                  #{seg.id}
                </span>
              </div>
            );
          })}
        </div>
      </div>

      {/* Standard browser single-connection comparison */}
      <div className="mt-5 space-y-2">
        <div className="flex items-center justify-between text-xs text-muted">
          <span>Standard Browser (1 connection)</span>
          <span className="font-mono">{singleProgress.toFixed(0)}%</span>
        </div>
        <div className="h-3 w-full overflow-hidden rounded-full border border-border bg-canvas-deep">
          <div
            className="h-full rounded-full bg-muted/60 transition-[width] duration-150"
            style={{ width: `${singleProgress}%` }}
          />
        </div>
      </div>
    </div>
  );
}

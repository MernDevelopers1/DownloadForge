"use client";

import { Monitor, Moon, Sun } from "lucide-react";
import { useEffect, useState } from "react";

type ThemeMode = "system" | "dark" | "light";

const STORAGE_KEY = "df-website-theme";

function applyTheme(mode: ThemeMode) {
  const root = document.documentElement;
  if (mode === "system") {
    root.removeAttribute("data-theme");
  } else {
    root.setAttribute("data-theme", mode);
  }
}

export function ThemeToggle() {
  const [mode, setMode] = useState<ThemeMode>("system");

  useEffect(() => {
    const saved = window.localStorage.getItem(STORAGE_KEY) as ThemeMode | null;
    if (saved === "dark" || saved === "light" || saved === "system") {
      setMode(saved);
      applyTheme(saved);
    }
  }, []);

  function cycleTheme() {
    const order: ThemeMode[] = ["system", "dark", "light"];
    const next = order[(order.indexOf(mode) + 1) % order.length];
    setMode(next);
    window.localStorage.setItem(STORAGE_KEY, next);
    applyTheme(next);
  }

  const label =
    mode === "dark" ? "Theme: Dark" : mode === "light" ? "Theme: Light" : "Theme: System";

  return (
    <button
      type="button"
      onClick={cycleTheme}
      title={label}
      aria-label={label}
      className="inline-flex h-9 items-center gap-1.5 rounded-[var(--df-radius-control)] border border-border bg-surface px-2.5 text-xs font-medium text-muted transition-colors hover:bg-raised hover:text-fg"
    >
      {mode === "dark" && <Moon className="h-3.5 w-3.5 text-active" />}
      {mode === "light" && <Sun className="h-3.5 w-3.5 text-warning" />}
      {mode === "system" && <Monitor className="h-3.5 w-3.5 text-active" />}
      <span className="hidden sm:inline capitalize">{mode}</span>
    </button>
  );
}

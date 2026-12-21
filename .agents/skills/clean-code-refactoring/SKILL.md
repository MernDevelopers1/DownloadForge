---
name: clean-code-refactoring
description: >-
  Senior Developer Clean Code and Refactoring skill. Apply on all code implementations to ensure idiomatic Rust (2021 edition) and modern C++20 conventions, eliminating code duplication, and maintaining clean architectural aesthetics.
---

# Clean Code & Refactoring Excellence Skill

## Idiomatic Standards for DownloadForge

### Rust (2021 Edition)
- Use standard `Result<T, E>` and `Option<T>` combinators (`and_then`, `map`, `ok_or_else`) rather than nested pattern matching ladders.
- Structure domain errors using `thiserror` for library crates and contextual messages.
- Ensure all public functions and structs have clear docstrings (`///`) explaining intent and invariants.
- Adhere strictly to `clippy` and `rustfmt` formatting.

### C++20 / Qt6 Desktop Application
- Modern RAII: Use smart pointers (`std::unique_ptr`, `std::shared_ptr`) or Qt parent-child ownership (`QObject::parent`).
- Signal & Slot Syntax: Always use pointer-to-member signal/slot syntax (`connect(sender, &Sender::signal, receiver, &Receiver::slot)`); avoid legacy string-based macros (`SIGNAL()` / `SLOT()`).
- Strong Typing: Avoid magic numbers; declare typed enums (`enum class DownloadState`).
- UI/Logic Separation: Keep widget presentation logic strictly in `.cpp` view files, delegating engine interactions to `df_engine_*` FFI calls.

### Refactoring Rules
- Boy Scout Rule: Leave code cleaner than you found it, but avoid unrelated cosmetic churn.
- Single Responsibility Principle: Every module and function should have one well-defined reason to change.
- Never duplicate business logic across bridge and engine; extract shared logic into `download-files` or `download-core`.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-D7, all**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)

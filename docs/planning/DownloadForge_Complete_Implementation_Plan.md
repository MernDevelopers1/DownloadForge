# DownloadForge — Complete Project Implementation Plan

> Historical snapshot. Paths beginning with `downloadforge/` refer to this repository. Check [current instructions](../../AGENTS.md) and [phase reports](../reviews/) before acting on earlier findings.

**Document status:** Planning baseline
**Project:** DownloadForge
**Primary behavioral reference:** Internet Download Manager (IDM)
**Platforms:** Windows, Linux, Android, with browser integration
**Implementation approach:** Evidence-driven reverse engineering of observable behavior, followed by an original clean-room implementation

---

## 1. Project Vision and Boundaries

DownloadForge aims to provide an IDM-style download-management experience across Windows, Linux, and Android. IDM is the primary reference for studying user-visible features and observable behavior.

The workflow is:

1. Observe a reference application's behavior in lawful, controlled conditions.
2. Record evidence, experiments, uncertainties, and results.
3. Convert findings into platform-neutral behavioral specifications.
4. Design DownloadForge's own architecture and implementation.
5. Implement and test the feature independently.
6. Compare DownloadForge's observable behavior with the approved specification and reference observations.
7. Record gaps and iterate.

### 1.1 Reverse-engineering boundary

The project studies **observable behavior**, including user-visible workflows and authorized, observable network behavior. It does not copy proprietary source code, assets, branding, or implementation details; bypass DRM or access controls; or circumvent authentication, paywalls, or website restrictions. Any reverse-engineering activity must comply with applicable law, software terms, and the permissions available for the test environment.

Prefer controlled test servers and files for protocol experiments. Separate directly observed facts from hypotheses and assumptions. Never report an unobserved IDM behavior as fact.

### 1.2 Product principles

- Original implementation and original DownloadForge branding/assets.
- One shared Rust download engine for reusable download behavior.
- Thin platform-specific application layers.
- Explicit, reviewable interfaces between components.
- Security and correctness before feature breadth.
- Evidence-backed requirements and reproducible tests.
- AI agents operate under reviewed project rules and bounded tasks.
- No production implementation begins until Phase 1 is reviewed and approved.

---

## 2. Technology Baseline

| Area | Selected technology | Responsibility |
|---|---|---|
| Shared download engine | Rust | HTTP download behavior, scheduling primitives, segmentation, retries, recovery |
| Async runtime | Tokio, subject to validation | Async tasks, cancellation, synchronization, bounded concurrency |
| HTTP client | Reqwest or another approved Rust HTTP client | HTTP/HTTPS transport and response handling |
| Windows desktop | C++ and Qt | Shared desktop UI and desktop application orchestration |
| Linux desktop | C++ and Qt | Shared desktop UI with Linux-specific integration |
| Windows integration | Win32 APIs where needed | Windows-specific notifications, startup and system integration |
| Linux integration | Linux/XDG APIs where needed | Notifications, desktop entries, file associations and packaging |
| Android | Kotlin and Jetpack Compose | Native UI, lifecycle, services, notifications and Android integration |
| Browser extension | TypeScript/JavaScript WebExtensions | Eligible download detection and user-authorized handoff |
| Desktop engine interface | Small C-compatible ABI, subject to proof of concept | Stable boundary between C++ and Rust |
| Android engine interface | JNI-compatible Rust bridge; binding choice after proof of concept | Kotlin/Rust calls and event delivery |
| Persistent metadata | SQLite | Download jobs, segments, recovery metadata and settings |
| Desktop build | Cargo + CMake + Qt tooling | Rust and C++ builds |
| Android build | Cargo cross-compilation + Android NDK/Gradle | Rust native libraries and Android application |
| CI | GitHub Actions or another approved CI system | Builds, tests, audits and release artifacts |

### 2.1 Architectural caveat

The stack is the approved planning baseline, but the Rust/C++ and Rust/Kotlin bridges must pass a minimal proof of concept before the project relies on them. The precise binding library, Qt UI approach, supported Android API range, Linux packaging targets, and CI matrix remain explicit decisions to validate.

### 2.2 Core architecture rule

**Rust owns reusable download behavior. Platform applications own user interfaces and operating-system lifecycle/integration.**

Do not create separate, divergent download engines for Windows, Linux, and Android.

---

## 3. Component Boundaries

### 3.1 Rust crates

Proposed initial workspace:

```text
rust/
├── Cargo.toml
└── crates/
    ├── download-core/
    ├── download-http/
    ├── download-storage/
    ├── download-files/
    ├── download-api/
    └── download-ffi/
```

Responsibilities:

- `download-core`: job lifecycle, orchestration, state transitions, cancellation and scheduling interfaces.
- `download-http`: requests, redirects, range validation, response metadata and transport errors.
- `download-storage`: SQLite access, transactions, migrations and recovery records.
- `download-files`: partial files, safe writes, destination validation, finalization and integrity checks.
- `download-api`: stable commands, events, result types and error codes.
- `download-ffi`: small platform-neutral foreign-function interface. Keep it isolated from core business logic.

Crate boundaries may change through reviewed architecture decisions if the initial proof of concept or implementation demonstrates a concrete need.

### 3.2 Platform applications

**Desktop C++/Qt**
- UI, download list, dialogs, settings, accessibility, localization, tray and desktop interactions.
- Convert UI actions into engine commands.
- Consume engine events without blocking the UI thread.
- Use platform adapters for OS-specific features.
- Never implement an alternative HTTP/segmentation engine in C++.

**Android Kotlin**
- Compose UI, ViewModels, permissions, lifecycle, foreground-service policy, notifications, storage integration and Android scheduling.
- Call the Rust engine through a tested bridge.
- Reconcile persisted Android service state with engine state after process death or restart.

**Browser extensions**
- Detect supported, eligible download actions.
- Ask for user consent where appropriate.
- Send validated messages to the installed desktop application through native messaging.
- Do not run arbitrary shell commands or gain unrestricted filesystem access.
- Do not attempt to defeat DRM, access controls, or website restrictions.

### 3.3 Interface rules

- Use explicit, versioned command and event contracts.
- Return stable error codes and structured details.
- Do not expose Rust-specific types directly to C++ or Kotlin.
- Keep ownership and memory-lifetime rules explicit across FFI.
- Serialize only necessary data; validate all messages from the browser and platform layers.
- Define threading, cancellation, shutdown, and event-delivery behavior before implementation.
- Treat SQLite as the authoritative source for persisted download metadata; downloaded bytes remain ordinary files.

---

## 4. Project Repository Layout

This is a target layout, not a requirement to create every file immediately.

```text
downloadforge/
├── README.md
├── AGENTS.md
├── CLAUDE.md
├── GEMINI.md
├── docs/
│   ├── requirements/
│   ├── architecture/
│   ├── decisions/
│   ├── reverse-engineering/
│   │   ├── inventory/
│   │   ├── observations/
│   │   ├── experiments/
│   │   ├── protocols/
│   │   ├── state-machines/
│   │   ├── behavioral-specs/
│   │   └── comparison-tests/
│   ├── security/
│   ├── testing/
│   ├── release/
│   └── agent-workflows/
├── .agents/
│   └── skills/
├── rust/
│   ├── Cargo.toml
│   └── crates/
├── desktop/
│   ├── CMakeLists.txt
│   ├── shared/
│   ├── windows/
│   └── linux/
├── android/
├── browser/
│   ├── shared/
│   ├── chromium/
│   └── firefox/
├── tests/
├── scripts/
│   └── validate-agent-setup/
└── .github/
    └── workflows/
```

Tool-specific skill directories and instruction formats must be verified against the installed versions of Codex, Claude Code, Gemini CLI, and Antigravity before being finalized.

---

## 5. Phase 1 — Agent Governance and Skill Foundation

**Goal:** Build and validate the project’s AI-assisted development system before implementing DownloadForge.

### 5.1 Governance documents

Create and review:

- `AGENTS.md`: canonical project rules for coding agents that support it.
- `CLAUDE.md`: Claude Code-specific entry point and any necessary adaptations.
- `GEMINI.md`: Gemini CLI-specific entry point and any necessary adaptations.
- `docs/architecture/system-architecture.md`
- `docs/architecture/component-boundaries.md`
- `docs/architecture/ffi-boundaries.md`
- `docs/decisions/`: architecture decision records.
- `docs/agent-workflows/`: task, review and handoff processes.
- `docs/security/`: security principles and threat-model baseline.

Avoid maintaining conflicting copies of the same rules. Keep one canonical source and use short, tool-specific entry points where supported.

### 5.2 Core skills to prepare first

1. `downloadforge-project-planning`
   - Break requirements into bounded tasks.
   - Define acceptance criteria, dependencies, risks and milestones.
   - Track deferred decisions and prevent scope creep.

2. `downloadforge-architecture`
   - Enforce component ownership and dependency direction.
   - Require an architecture decision record for meaningful design changes.
   - Prevent duplicate download engines and platform types leaking into Rust core.

3. `downloadforge-agent-workflow`
   - Inspect → plan → request approval when required → implement → test → review → document → report.
   - Define agent handoffs and file ownership.
   - Require approval for destructive operations and material scope changes.

4. `downloadforge-reverse-engineering-methodology`
   - Design controlled experiments.
   - Record observations, conditions, evidence and confidence.
   - Distinguish facts, inferences and unknowns.
   - Respect legal, licensing, access-control and privacy boundaries.

5. `downloadforge-behavioral-specification`
   - Convert observations into testable requirements.
   - Capture preconditions, inputs, state, observable outputs, timing, errors and recovery behavior.
   - Link requirements to evidence and tests.

6. `downloadforge-testing`
   - Define unit, integration, regression, failure-injection, cross-platform, security and performance tests.
   - Require actual test execution before reporting a pass.
   - Record environment limitations and skipped tests.

7. `downloadforge-security`
   - Cover untrusted URLs, redirects, safe file paths, TLS, SSRF risks, resource limits, browser messaging, secrets and dependency risks.
   - Require review of security-sensitive changes.

8. `downloadforge-debugging`
   - Reproduce, collect evidence, isolate the cause, test a hypothesis, fix the root cause and add regression coverage.

9. `downloadforge-code-review`
   - Review scope, correctness, architecture, security, tests, performance and maintainability.
   - Separate verified findings from speculation.

10. `downloadforge-documentation`
    - Keep specifications, decisions, interface contracts, setup instructions and release documentation consistent with code.

### 5.3 Skill-library installation strategy

Use the upstream `sickn33/antigravity-awesome-skills` collection as a source to inspect and select relevant skills, not as an automatically trusted bundle.

The user's original command was:

```bash
npx skills add sickn33/antigravity-awesome-skills
```

Before running an installer, verify the repository's current official README and package instructions. Do not assume the generic `skills` CLI and the repository-specific installer use identical syntax. Check available flags, destination behavior, tool targets and whether installation overwrites existing files.

Recommended workflow:

1. Inspect the upstream repository and exact installation instructions.
2. Review the source and scripts of candidate skills.
3. Install to an isolated library or staging directory where supported.
4. Select, adapt and review skills for DownloadForge.
5. Put approved project-specific skills under `.agents/skills/`.
6. Configure agent-specific discovery paths only after verifying current documentation.
7. Record upstream source, revision/version, modifications and any executable behavior.
8. Test discovery and use in each selected agent.

Never blindly execute downloaded scripts, grant unnecessary permissions, overwrite existing configuration, or install every available skill into active context.

### 5.4 Validate Phase 1

Use a harmless test task to verify that each selected agent:

- reads project instructions;
- discovers the expected skills;
- follows the plan-before-implementation workflow;
- distinguishes evidence from assumptions;
- does not modify architecture without approval;
- runs and reports only verifiable checks;
- respects filesystem and command permissions;
- reports changed files and remaining uncertainty.

**Exit criteria:** Governance documents are reviewed, core skills are discoverable and tested, and agent behavior meets the project rules. No production downloader code has been written.

---

## 6. Phase 2 — IDM Reverse-Engineering Laboratory

**Goal:** Create a disciplined, evidence-backed method for understanding IDM's observable features.

### 6.1 Reverse-engineering inventory

Create a feature inventory covering, where applicable:

- download creation and URL handling;
- HTTP and HTTPS behavior;
- single-stream and segmented downloads;
- pause, resume, retry and cancellation;
- queue and scheduling;
- priorities and connection limits;
- filename and destination selection;
- overwrite and collision handling;
- categories and download history;
- network interruption and application restart;
- browser integration and user confirmation;
- authentication and cookies in authorized scenarios;
- progress reporting and error presentation;
- preferences and application settings;
- platform-specific behavior.

The inventory is a research checklist, not a claim that every feature is supported identically by every IDM version or platform.

### 6.2 Experiment template

Every experiment must record:

- experiment ID and feature;
- IDM version and operating environment, when relevant;
- test server, test file and controlled conditions;
- preconditions and steps;
- input actions;
- observations and evidence references;
- repeated-run results;
- hypotheses and confidence;
- unresolved questions;
- safety/legal scope;
- resulting requirement candidates.

### 6.3 Evidence rules

Classify each statement as:

- **Observed:** directly witnessed or captured.
- **Inferred:** best explanation of one or more observations.
- **Assumed:** provisional and not yet validated.
- **Unknown:** insufficient evidence.

Preserve raw evidence where lawful and safe. Redact credentials, session cookies, personal information and secret URL parameters before committing documentation. Do not place live tokens or private download URLs in source control.

### 6.4 Reverse-engineering skill set

Prepare and use these skills:

- `downloadforge-black-box-analysis`
- `downloadforge-experiment-design`
- `downloadforge-protocol-analysis`
- `downloadforge-state-machine-analysis`
- `downloadforge-ui-behavior-analysis`
- `downloadforge-evidence-management`
- `downloadforge-feature-inventory`
- `downloadforge-behavioral-specification`
- `downloadforge-comparative-testing`

### 6.5 Phase 2 deliverables

- `docs/reverse-engineering/inventory/feature-matrix.md`
- experiment and observation templates;
- controlled test-server plan;
- evidence-handling rules;
- prioritized list of features to investigate;
- initial list of unknowns and risks.

**Exit criteria:** The laboratory workflow is repeatable and reviewed. A feature is not considered specified merely because an agent has guessed how it works.

---

## 7. Phase 3 — IDM Behavioral Analysis

**Goal:** Investigate the most important reference behaviors and convert findings into implementable specifications.

### 7.1 Priority order

1. Basic download creation and completion.
2. HTTP response handling and redirects.
3. Progress measurement.
4. Pause, cancellation and resume.
5. Retry behavior.
6. Range support and segmentation.
7. Recovery after application restart.
8. Destination and filename behavior.
9. Queue and scheduling behavior.
10. Browser integration.
11. UI workflows and settings.
12. Additional features prioritized by evidence and product goals.

The sequence may be adjusted based on observations and technical dependencies.

### 7.2 HTTP/protocol investigation

Use controlled servers and authorized test traffic to examine relevant behavior involving:

- GET and, where appropriate, HEAD;
- HTTP status codes;
- redirects;
- `Content-Length`;
- `Content-Range`;
- `Accept-Ranges`;
- `Range`;
- `ETag` and `Last-Modified`;
- connection termination and timeouts;
- missing or misleading metadata;
- expiring test URLs;
- authentication/cookies in authorized test cases;
- retryable versus non-retryable errors.

Do not assume that an observed request pattern is an internal design requirement. Document the behavior and independently choose a robust implementation.

### 7.3 Segmentation investigation

Test cases may include:

- server supports byte ranges;
- server ignores range requests;
- server returns malformed or inconsistent range metadata;
- file size is unknown;
- server changes the representation during download;
- one segment fails while others continue;
- connection limits change;
- pause or cancellation occurs mid-segment.

Record actual observations before setting DownloadForge's segment-sizing or connection-count policies.

### 7.4 State-machine investigation

Create transition tables for observed states such as:

- created;
- queued;
- starting;
- connecting;
- downloading;
- paused;
- retry-wait;
- failed;
- completed;
- cancelled.

These are candidate labels. Final state names and transitions must follow the approved DownloadForge design. Define what happens when the process closes, the network disappears, the destination becomes unavailable or the remote file changes.

### 7.5 UI/UX investigation

Document workflows and interaction requirements without copying proprietary branding or assets. Study navigation, lists, menus, settings, keyboard behavior, progress information, notifications, and error recovery. Create original DownloadForge visual design and assets.

### 7.6 Phase 3 deliverables

- evidence-linked behavioral specifications;
- state-transition diagrams and tables;
- HTTP and segmentation test scenarios;
- UX workflow requirements;
- priority and confidence ratings;
- unresolved questions register.

**Exit criteria:** The initial engine scope has enough verified requirements to design and test a minimal downloader without inventing essential reference behavior.

---

## 8. Phase 4 — DownloadForge Architecture Validation

**Goal:** Turn the selected stack into implementable contracts.

### Deliverables

- approved system architecture;
- component responsibility matrix;
- dependency direction rules;
- Rust crate boundaries;
- command/event/error contract;
- persistence ownership;
- security threat model;
- logging and telemetry policy;
- cancellation and shutdown policy;
- architecture decision records for open choices.

### Architecture rules

- Platform code calls the engine through a documented interface.
- The engine does not depend on Qt, Compose, or browser-extension code.
- UI updates are event-driven and never block on network work.
- One authoritative job state owner prevents conflicting updates.
- Browser messages are untrusted input.
- Downloaded data is written safely to controlled destinations.
- A crash must not silently mark incomplete data as complete.

**Exit criteria:** Component contracts and open decisions are reviewed before substantial implementation.

---

## 9. Phase 5 — Rust/C++/Kotlin Interoperability Proof of Concept

**Goal:** Resolve the biggest cross-language risk before implementing the full engine.

### Tests

1. Build a small Rust library.
2. Call a simple function from a C++/Qt test app.
3. Call a Rust function from a minimal Kotlin Android app.
4. Pass a command and return a structured result.
5. Deliver a progress/event callback safely.
6. Propagate a structured error.
7. Verify cancellation, thread behavior and application shutdown.
8. Verify the Rust library can be built for target platforms.
9. Document memory ownership and resource lifetime.
10. Ensure the UI remains responsive.

Possible test functions: `version`, `ping`, `test_command`, `test_event`, and `test_error`.

Do not add download functionality to this proof of concept.

**Exit criteria:** Both integration paths build and pass documented tests, with bridge technology and packaging choices recorded.

---

## 10. Phase 6 — Rust Single-Stream Downloader

**Goal:** Build the smallest reliable download engine.

### Capabilities

- HTTP/HTTPS request;
- safe streaming to a temporary file;
- progress events;
- cancellation;
- basic pause behavior, if supported by the chosen stream lifecycle;
- structured errors;
- response and destination validation;
- safe finalization;
- tests against controlled servers.

### Technical skill set

- `downloadforge-rust`
- `downloadforge-async-concurrency`
- `downloadforge-http`
- `downloadforge-filesystem`
- `downloadforge-testing`
- `downloadforge-security`

### Acceptance tests

- valid small file downloads correctly;
- large file streams without buffering the entire file in memory;
- output bytes match the fixture;
- cancellation is handled predictably;
- malformed responses fail safely;
- invalid destinations do not corrupt unrelated files;
- UI-facing calls do not block the UI thread.

---

## 11. Phase 7 — Persistence and Crash Recovery

**Goal:** Preserve download state safely across process restarts.

### Work

- introduce SQLite schema and migration mechanism;
- store download jobs and relevant response metadata;
- record partial-file and recovery information;
- use transactions for state updates;
- recover interrupted jobs after restart;
- validate partial data before resuming;
- handle stale or missing files;
- test crashes at important write/finalization boundaries.

Potential data concepts include downloads, segments, attempts, events, queues and settings. Final tables and schema should be designed from requirements rather than assumed prematurely.

### Acceptance tests

- app restart discovers unfinished jobs;
- missing or corrupt metadata is handled safely;
- incomplete files are never reported as completed;
- stale remote validators trigger a safe restart or explicit failure policy;
- migrations preserve supported data;
- disk-full and database errors are surfaced accurately.

---

## 12. Phase 8 — Segmentation and Advanced HTTP

**Goal:** Implement reliable segmented downloads only when server behavior allows it.

### Work

- detect and validate range support;
- allocate non-overlapping byte ranges;
- bound active segments and concurrent downloads;
- write segments safely;
- retry failed ranges;
- persist segment progress;
- validate final size and available integrity metadata;
- handle server range inconsistencies;
- fall back to single-stream mode when segmentation is unsupported or unsafe;
- detect resource changes between requests.

### Acceptance tests

- no byte ranges overlap or leave unintended gaps;
- malformed `Content-Range` responses are rejected;
- a failed segment can be retried;
- unsupported range behavior falls back safely;
- pause/restart reconstructs remaining work;
- output matches the original test file byte-for-byte;
- memory, file handles and connection counts remain bounded.

---

## 13. Phase 9 — Queue, Scheduler and Advanced Job Management

### Work

- queue creation and ordering;
- priorities;
- maximum concurrent jobs;
- retry policies and backoff;
- pause/resume/cancel state transitions;
- scheduled starts and stops;
- duplicate-job handling;
- user-visible error details;
- graceful shutdown.

Keep time and scheduling logic testable with an injectable clock. Avoid relying on sleep-based tests where deterministic tests are possible.

**Exit criteria:** Queue and scheduler behavior is specified, persisted where required, and covered by deterministic tests.

---

## 14. Phase 10 — Windows Desktop

**Stack:** C++ + Qt, with Win32 adapters where necessary.

### Work

- application shell and navigation;
- download list and progress;
- add-download dialog;
- pause/resume/cancel controls;
- settings;
- queue UI;
- notifications and tray;
- file associations and startup integration where approved;
- error display and accessibility;
- packaging and installer prototype.

### Skills

- `downloadforge-cpp`
- `downloadforge-qt`
- `downloadforge-rust-cpp-ffi`
- `downloadforge-windows-native`
- `downloadforge-testing`
- `downloadforge-accessibility`

**Exit criteria:** A user can manage real downloads through the UI, and the UI remains responsive while the engine works.

---

## 15. Phase 11 — Linux Desktop

**Stack:** Shared C++/Qt UI with Linux-specific integration.

### Work

- reuse desktop components;
- validate paths and permissions;
- notifications;
- XDG desktop entry and file associations where applicable;
- startup integration where approved;
- packaging for selected target distributions;
- clean-environment installation and upgrade tests.

**Exit criteria:** Supported Linux target(s) build, install, launch, download, upgrade and uninstall according to the release checklist.

---

## 16. Phase 12 — Android Bridge and Application

**Stack:** Kotlin + Jetpack Compose + Rust native library.

### First: Android bridge validation

Verify native library packaging, Kotlin/Rust calls, events, errors, cancellation, thread behavior and application shutdown.

### Then: application

- Compose screens and navigation;
- download list and progress;
- ViewModels and repository/service boundary;
- Android lifecycle handling;
- foreground service and notifications where required;
- storage integration;
- network interruption behavior;
- recovery after process death or reboot where Android permits it;
- battery and background-execution restrictions;
- accessibility and responsive layouts.

Kotlin owns Android lifecycle and service policy; Rust owns reusable download logic.

**Exit criteria:** The Android app handles long-running work within platform rules, presents accurate status, and recovers safely from interruption.

---

## 17. Phase 13 — Browser Integration

**Stack:** TypeScript/JavaScript WebExtensions with native messaging.

Implement only after the desktop download path is stable.

### Work

- extension UI and permissions;
- eligible download detection;
- user confirmation and handoff;
- URL, filename and context validation;
- desktop native-messaging host;
- installation and removal flows;
- Chromium and Firefox differences;
- integration tests.

### Security requirements

- validate sender identity and message schema;
- use least-privilege extension permissions;
- do not accept arbitrary shell commands;
- do not expose unrestricted filesystem operations;
- validate URLs and redirects in the engine, not only in the extension;
- handle missing desktop app and stale extension state;
- do not bypass DRM or website access restrictions.

**Exit criteria:** The extension forwards supported, authorized download requests to the desktop app through a restricted protocol.

---

## 18. Phase 14 — Behavioral Comparison and Feature Parity

Create a scenario matrix linking reference observations, requirements, tests and implementation.

Example:

| Scenario | Evidence/specification | DownloadForge test |
|---|---|---|
| Basic download | Observed reference behavior | Controlled HTTP fixture |
| Range supported | Recorded protocol observation | Range-capable test server |
| Range unsupported | Recorded protocol observation | Server ignores ranges |
| Network loss | Recorded transition behavior | Connection interruption |
| Pause/resume | Approved behavioral specification | State and byte-integrity test |
| Application restart | Approved recovery specification | Process restart test |
| Filename collision | Recorded UX requirement | Existing destination fixture |
| Queue/scheduler | Approved workflow | Deterministic scheduling tests |
| Browser handoff | Approved workflow | Native-messaging integration test |

Compare only behavior that has been documented and is appropriate to reproduce. Record intentional differences. Do not assume every IDM implementation detail or platform feature must be identical.

---

## 19. Phase 15 — Security, Reliability and Performance Hardening

### Security

- TLS verification remains enabled;
- redirect and URL validation;
- SSRF/private-network safeguards appropriate to the product's threat model;
- path traversal and malicious filename defenses;
- safe overwrite/collision behavior;
- bounded memory, disk, connection and retry usage;
- browser IPC/native-messaging validation;
- secret-safe logs;
- dependency and license review;
- minimized unsafe Rust and reviewed FFI boundaries.

### Reliability

- failure injection;
- disk-full tests;
- malformed response tests;
- cancellation race tests;
- crash/restart tests;
- database migration tests;
- partial-file recovery tests;
- repeated-run stability tests.

### Performance

Measure instead of guessing:

- throughput;
- CPU usage;
- memory;
- disk I/O;
- active connections;
- startup time;
- database latency;
- UI responsiveness;
- Android battery impact.

Use reproducible test servers and fixtures. Treat comparison results as environment-dependent measurements, not universal performance claims.

---

## 20. Phase 16 — CI, Packaging and Release

### CI checks

- Rust formatting, linting and tests;
- C++ formatting, static analysis and tests;
- Qt builds;
- Android Gradle builds and tests;
- integration tests;
- dependency/security checks;
- license checks;
- reproducible build inputs where feasible;
- packaging smoke tests.

### Release deliverables

**Windows:** installer, signing plan, upgrade/uninstall verification, checksums.

**Linux:** packages for explicitly supported targets, desktop integration, upgrade/uninstall verification.

**Android:** APK for testing and AAB if distributing through Google Play, with signing and release configuration.

All release artifacts need version numbers, release notes, checksums, and documented build provenance. Signing keys and secrets must never be committed to the repository.

---

## 21. Full Skill Taxonomy

### Governance and methodology
- `downloadforge-project-planning`
- `downloadforge-architecture`
- `downloadforge-agent-workflow`
- `downloadforge-documentation`
- `downloadforge-debugging`
- `downloadforge-testing`
- `downloadforge-security`
- `downloadforge-code-review`

### Reverse engineering
- `downloadforge-reverse-engineering-methodology`
- `downloadforge-black-box-analysis`
- `downloadforge-experiment-design`
- `downloadforge-evidence-management`
- `downloadforge-feature-inventory`
- `downloadforge-protocol-analysis`
- `downloadforge-state-machine-analysis`
- `downloadforge-ui-behavior-analysis`
- `downloadforge-behavioral-specification`
- `downloadforge-comparative-testing`

### Engine
- `downloadforge-rust`
- `downloadforge-async-concurrency`
- `downloadforge-http`
- `downloadforge-segmentation`
- `downloadforge-resume-recovery`
- `downloadforge-sqlite`
- `downloadforge-filesystem`
- `downloadforge-performance`

### Interoperability
- `downloadforge-rust-cpp-ffi`
- `downloadforge-rust-kotlin`

### Desktop
- `downloadforge-cpp`
- `downloadforge-qt`
- `downloadforge-windows-native`
- `downloadforge-linux-native`
- `downloadforge-cmake`

### Android
- `downloadforge-kotlin`
- `downloadforge-jetpack-compose`
- `downloadforge-android-background-downloads`
- `downloadforge-android-build`

### Browser
- `downloadforge-webextensions`
- `downloadforge-native-messaging`

### Quality and release
- `downloadforge-ci`
- `downloadforge-release-engineering`
- `downloadforge-dependency-audit`
- `downloadforge-license-review`
- `downloadforge-accessibility`

Skills should be loaded selectively for each task. Foundation skills apply throughout the project; specialized skills are added when the corresponding component is being researched or built.

---

## 22. Agent Workflow for Every Task

1. Read canonical project instructions.
2. Read relevant behavioral specifications and evidence.
3. Load only the skills relevant to the task.
4. Inspect the current code and tests before editing.
5. State assumptions, plan, files likely to change and risks.
6. Request approval for architectural, destructive or out-of-scope changes.
7. Implement the smallest coherent change.
8. Run relevant tests and report exact results.
9. Ask for independent review when risk or scope warrants it.
10. Update documentation, specifications and decision records.
11. Report files changed, tests run, limitations and unresolved questions.

Agents must not invent reverse-engineering evidence, silently change architecture, blindly install third-party skills, claim unrun tests passed, disable security checks to make a test pass, or modify unrelated files without justification.

---

## 23. Project Milestones and Exit Criteria

| Milestone | Main result | Exit criterion |
|---|---|---|
| M0 — Governance | Project rules and approval workflow | Rules reviewed |
| M1 — Skills | Curated and validated skills | Selected agents discover and follow skills |
| M2 — Reverse-engineering lab | Inventory, templates and evidence process | Repeatable experiments can be documented |
| M3 — Behavioral specifications | Prioritized, evidence-linked requirements | Initial engine requirements are testable |
| M4 — Architecture | Approved contracts and boundaries | Open decisions recorded |
| M5 — Interop POC | Rust/C++ and Rust/Kotlin calls work | Builds, calls, events and errors verified |
| M6 — Basic engine | Single-stream downloader | Controlled fixtures pass |
| M7 — Persistence | SQLite and recovery | Restart and failure tests pass |
| M8 — Advanced engine | Segmentation, retries and scheduling | Range and recovery tests pass |
| M9 — Windows | Usable Qt desktop | End-to-end desktop tests pass |
| M10 — Linux | Supported Linux build | Install/use/upgrade smoke tests pass |
| M11 — Android | Native Android app | Lifecycle and interruption tests pass |
| M12 — Browser | Secure handoff | Extension-to-desktop tests pass |
| M13 — Hardening | Security and performance validation | Release blockers resolved or documented |
| M14 — Release | Packaged builds | Release checklist approved |

Do not assign fixed completion dates until feature scope, research results, available development time and toolchain feasibility have been assessed.

---

## 24. Immediate Next Actions

The first work should be setup, not downloader implementation.

1. Confirm the local project directory and inspect any existing files before creating or overwriting configuration.
2. Verify the current official installation instructions for `sickn33/antigravity-awesome-skills`.
3. Install or stage candidate upstream skills in an isolated location.
4. Review and select relevant skills; create the ten foundation skills.
5. Create the canonical project rules and agent-specific entry points.
6. Validate skill discovery and approval behavior for each chosen agent.
7. Create the IDM reverse-engineering laboratory templates and initial feature inventory.
8. Begin controlled research feature by feature.
9. Convert observations into approved behavioral specifications.
10. Finalize architecture contracts and then run the Rust/C++/Kotlin proof of concept.

**Do not begin full downloader implementation until the agent foundation is validated and the first behavioral specifications and architecture contracts are approved.**

---

## 25. Definition of Done for the Planning Stage

The planning stage is complete when:

- the technology baseline and its validation gates are documented;
- component boundaries and interface risks are understood;
- agent instructions are consistent and reviewed;
- the curated skill set is installed or staged safely and discovered by intended agents;
- reverse-engineering evidence templates and legal/safety boundaries are in place;
- initial IDM feature priorities are documented without invented observations;
- acceptance criteria exist for the interop proof of concept and first downloader milestone;
- the user approves moving into implementation.

**Guiding principle:** IDM is the behavioral reference, documented evidence is the basis for requirements, DownloadForge's architecture is independently designed, and DownloadForge's implementation is original.

---

## Related documents
- [Documentation Index](INDEX.md): the map of every project document
- [Master Implementation Plan](DownloadForge_Master_Implementation_Plan.md): the active phase-by-phase plan
- [Gap Analysis Report](DownloadForge_Gap_Analysis_Report.md): verified status and known bugs
- [AGENTS.md](../../AGENTS.md)

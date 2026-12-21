# DownloadForge on a new machine

## Open the project

Extract the complete source ZIP or open a checkout containing this change. Keep
hidden folders, especially `.agents/`, `.github/` and `.cursor/`. Use the directory
containing `Cargo.toml` and [AGENTS.md](../AGENTS.md) as the working directory.
A ZIP contains the sources for that revision and omits Git history and hooks.

The 33 [project skills](../.agents/skills/) are ordinary files. No global agent
installation, symlinks or parent workspace are needed to read them. For an agent
that needs an explicit starting prompt, use this instruction.

> Read AGENTS.md at the repository root, follow its skill links for my task,
> and check the relevant phase reports before changing code.

[Claude](../CLAUDE.md), [Gemini](../GEMINI.md), [Copilot](../.github/copilot-instructions.md)
and [Cursor](../.cursor/rules/downloadforge.mdc) have short entry files. Keep shared
rules in AGENTS.md and edit skills under `.agents/skills/` in this repository.

## Verify the files offline

Use Python 3.10 or newer. The default check needs only the standard library,
writes no configuration and makes no network calls. It exits with a nonzero
status if required files or skill metadata are missing.

| Shell | Command |
| --- | --- |
| Linux or macOS | `python3 scripts/setup-project-skills.py` |
| Bash shortcut | `bash scripts/setup-project-skills.sh` |
| Windows PowerShell | `py -3 scripts/setup-project-skills.py` |

## Enable local code navigation

The Graphify instructions are bundled. Install the matching CLI once on the
new machine with `uv tool install graphifyy==0.9.101` or
`pipx install graphifyy==0.9.101`. Ensure `graphify` is on PATH and
run the following commands from the project root. Use `py -3` in place of
`python3` on Windows.

```sh
python3 scripts/setup-project-skills.py --graph
graphify query "Where does a download start?"
```

For Git checkouts, inspect existing hooks before opting in to Graphify's
checkout, merge, commit and rewrite hooks and local merge driver.
Use `python3 scripts/setup-project-skills.py --hooks` and verify with
`graphify hook status`. Run `graphify update .` to refresh manually.
Leave `graphify-out/` on the local machine.

## Build and test the parts you need

The offline check above does not install compilers, Python tools or SDKs.
The first build needs network access to download dependencies. Use stable
Rust with Cargo, Node.js 22 and FFmpeg with ffprobe on PATH. Allow loopback
connections for test servers.

**Ubuntu desktop and core** need a C++ toolchain, SQLite and Qt 6.

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config cmake ninja-build libsqlite3-dev qt6-base-dev qt6-multimedia-dev libqt6svg6 ffmpeg
cargo test --workspace --locked
(cd extension && node --test)
cmake -S desktop -B desktop/build -G Ninja
cmake --build desktop/build
ctest --test-dir desktop/build --output-on-failure
```

**Windows desktop** uses Visual Studio 2022 with Desktop development with C++,
CMake, the x64 MSVC Rust toolchain and Qt 6 for MSVC including Multimedia.
In Developer PowerShell, set `CMAKE_PREFIX_PATH` to the Qt kit directory
containing `bin` and `lib` if CMake cannot locate Qt.

```powershell
cmake -S desktop -B desktop/build -G "Visual Studio 17 2022" -A x64 -DDF_RUST_PROFILE=release -DDF_BUILD_TESTS=OFF
cmake --build desktop/build --config Release
Push-Location extension
node --test
Pop-Location
```

**Android** uses JDK 17, Android SDK 34 and NDK 26.1.10909125. Set
`JAVA_HOME`, `ANDROID_HOME` and `ANDROID_NDK_HOME` to the installed directories.
On Linux, run the build script first to generate the Rust libraries and
UniFFI bindings before running Gradle tests.

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo install --locked cargo-ndk
bash packaging/android/build-apk.sh
(cd android && ./gradlew --no-watch-fs testDebugUnitTest)
```

**Browser extension** builds locally with `node extension/build.mjs --no-zip`.
The [packaging guide](../extension/PACKAGING.md) explains the targets in
`extension/dist/`. For the **website**, run `npm ci` inside `website/`, then
`npm test`, `npm run typecheck` and `npm run dev` as needed.

See the [CI checks](../.github/workflows/ci.yml), [packaging workflow](../.github/workflows/packages.yml)
and [documentation index](planning/INDEX.md) for other targets and phase history.

## Private integrations and skill sources

BugLens is a separate tool for authorized tracker updates. Set it up outside the
repository with the target sheet and credentials provided by its owner.
Read the live headers, validation lists and existing issues before writing.
The tracker uses custom columns. Keep credentials, tokens and private reports
out of this repository and transfer archives.

The [Graphify](https://github.com/Graphify-Labs/graphify) agent guide and
references came from graphifyy 0.9.101. The [notice](../.agents/skills/graphify/NOTICE)
and both licenses accompany the files. The project copy of
[reverse-engineer](../.agents/skills/reverse-engineer/SKILL.md) is adapted from
[Antigravity Awesome Skills](https://github.com/sickn33/antigravity-awesome-skills)
under its [MIT license](../.agents/skills/reverse-engineer/LICENSE).

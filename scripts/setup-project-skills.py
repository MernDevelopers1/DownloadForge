"""Check the project agent files offline and optionally initialize Graphify."""
import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SKILLS = ROOT / ".agents" / "skills"


def verify():
    errors = []

    def read(path):
        if not path.is_file() or path.is_symlink():
            errors.append(f"Missing or linked file: {path.relative_to(ROOT)}")
            return ""
        return path.read_text(encoding="utf-8")

    rules = read(ROOT / "AGENTS.md")
    names = re.findall(r"\[([a-z0-9-]+)\]\(\.agents/skills/\1/SKILL\.md\)", rules)
    if len(names) != 33 or len(set(names)) != 33:
        errors.append("AGENTS.md must link to all 33 distinct project skills.")
    if SKILLS.parent.is_symlink() or SKILLS.is_symlink():
        return ["The project skills must be stored inside the repository."]
    for folder in SKILLS.glob("*"):
        if folder.is_symlink() or (folder.is_dir() and folder.name not in names):
            errors.append(f"Linked or unlisted skill: {folder.name}")
    for name in names:
        folder = SKILLS / name
        if folder.is_symlink():
            continue
        content = read(folder / "SKILL.md")
        header = re.match(r"^---\n(.*?)\n---\n", content, re.S)
        if not header or f"name: {name}" not in header[1].splitlines() or not re.search(
            r"^description:[ \t]+(?:[>|]-?\n[ \t]+\S|[^\s>|])", header[1], re.M
        ):
            errors.append(f"Check name and description in {name}/SKILL.md")
        if name == "graphify":
            for ref in set(re.findall(r"references/[a-z-]+\.md", content)):
                read(folder / ref)
    for filename in (
        "CLAUDE.md", "GEMINI.md", ".github/copilot-instructions.md",
        ".cursor/rules/downloadforge.mdc", "docs/agent-setup.md",
        "docs/planning/INDEX.md", "docs/planning/DownloadForge_Agent_Execution_Prompt.md",
        "docs/planning/DownloadForge_Master_Implementation_Plan.md",
        "docs/planning/DownloadForge_Gap_Analysis_Report.md",
        "docs/planning/DownloadForge_Complete_Implementation_Plan.md",
        ".agents/skills/graphify/LICENSE", ".agents/skills/graphify/LICENSE-MIT",
        ".agents/skills/graphify/NOTICE", ".agents/skills/reverse-engineer/LICENSE",
    ):
        read(ROOT / filename)
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--graph", action="store_true", help="build or refresh the local graph")
    parser.add_argument("--hooks", action="store_true", help="install Graphify hooks in this clone")
    args = parser.parse_args()
    errors = verify()
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print("Verified all 33 DownloadForge skills, agent instructions and planning files.", flush=True)
    if not (args.graph or args.hooks):
        return 0
    if args.hooks and not (ROOT / ".git").exists():
        parser.error("--hooks requires a Git checkout. For a ZIP use --graph alone.")
    graphify = shutil.which("graphify")
    if not graphify:
        parser.error("Graphify is missing from PATH. See docs/agent-setup.md.")
    for enabled, command in ((args.graph, ["update", "."]), (args.hooks, ["hook", "install"])):
        if enabled:
            result = subprocess.run([graphify, *command], cwd=ROOT)
            if result.returncode:
                return result.returncode
    return 0


if __name__ == "__main__":
    sys.exit(main())

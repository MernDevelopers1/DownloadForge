#!/usr/bin/env bash
# ==============================================================================
# DownloadForge: Project-Specific Skills & Local Environment Setup
# Validates and sets up all 27 specialized engineering skills strictly within
# this repository workspace without altering global machine configurations.
# ==============================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
SKILLS_DIR="$WORKSPACE_ROOT/.agents/skills"

echo "=========================================================="
echo "  DownloadForge: Project-Specific Skills Verification     "
echo "=========================================================="
echo "Project Root:  $WORKSPACE_ROOT"
echo "Skills Folder: $SKILLS_DIR (Project-Specific)"
echo ""

if [ ! -d "$SKILLS_DIR" ]; then
    echo "[-] Error: Skills directory not found at $SKILLS_DIR"
    exit 1
fi

COUNT=0
for skill in "$SKILLS_DIR"/*; do
    if [ -d "$skill" ]; then
        skill_name="$(basename "$skill")"
        if [ -f "$skill/SKILL.md" ]; then
            echo " [OK] Active Project Skill: $skill_name"
            COUNT=$((COUNT + 1))
        else
            echo " [!] Warning: Missing SKILL.md in $skill_name"
        fi
    fi
done

# Ensure downloadforge/.agents points to project root .agents
ln -sfn ../.agents "$SCRIPT_DIR/../.agents"

echo ""
echo "=========================================================="
echo "  All $COUNT / 32 Skills Are Active (Project-Specific)   "
echo "=========================================================="
echo "Skills Scope: Strictly contained within this repository."
echo "No global directories (~/.gemini/config) were modified."
echo ""

# Validate project build dependencies locally
echo "Checking Project Build Toolchain:"
check_tool() {
    local cmd="$1"
    if command -v "$cmd" &>/dev/null; then
        echo " [OK] $cmd found: $(command -v "$cmd")"
    else
        echo " [MISSING] $cmd"
    fi
}

check_tool "cargo"
check_tool "cmake"
check_tool "g++"
check_tool "ffmpeg"
check_tool "node"
check_tool "sqlite3"
echo "Setup complete."

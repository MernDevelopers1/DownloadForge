"""Group commit subjects since the last stable release."""
import re
import subprocess
from collections import defaultdict


def category(subject):
    scope = subject.lower().split(":", 1)[0]
    for label, matches in [
        ("Android", ("android", "jni")),
        ("Desktop and browser extensions", ("desktop", "bridge", "extension")),
        ("Download engine", ("core", "engine", "storage", "http", "dash", "ffi")),
        ("Website and releases", ("website", "release", "ci", "packaging")),
        ("Tests and documentation", ("docs", "test", "qa")),
    ]:
        if any(word in scope for word in matches):
            return label
    return "Other changes"


def git(*args):
    return subprocess.check_output(["git", *args], text=True, encoding="utf8").splitlines()


def main():
    previous = next((tag for tag in git("tag", "--merged", "HEAD^", "--sort=-version:refname")
                     if re.fullmatch(r"v\d+\.\d+\.\d+", tag)), None)
    groups = defaultdict(list)
    for line in git("log", "--no-merges", "--format=%h %s", previous + "..HEAD" if previous else "HEAD"):
        sha, _, subject = line.partition(" ")
        title = subject.replace(chr(96), "'")
        groups[category(subject)].append(f"- {chr(96)}{title}{chr(96)} ({sha})")
    for label, items in groups.items():
        print("##", label, "\n")
        print(*items, sep="\n", end="\n\n")


if __name__ == "__main__":
    main()

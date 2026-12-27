#!/usr/bin/env python3
"""Takes the fixes merged upstream since the last time, one merge at a time, onto the current branch.

    take_upstream.py [--upstream REF] [--report FILE] [--no-check] [--hours N]

Each upstream merge becomes one commit here, with the product's name changed to ours. One that touches code we changed
too is left out whole and listed in the report, for a person to settle. So is one after which the workspace no longer
compiles. The commit taken last is in THIRD_PARTY_NOTICES.md. Nothing is pushed.

Upstream text (commit subjects, file names) is only ever data: it is passed as arguments, never through a shell.
"""

import argparse
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

NOTICES = Path("THIRD_PARTY_NOTICES.md")
LEFT = Path("docs/upstream-left.md")
TAKEN = re.compile(r"(?<=\| Upstream \| )(.*?commit `)([0-9a-f]{40})(` \()(\d{4}-\d\d-\d\d)(\))")
# Ours, or removed here on purpose.
OURS = (
    ".github/", "docs/brand/", "docs/images/", "docs/research/", "docs/releasing.md", "contributors/", "plan/",
    "AGENTS.md", "CLAUDE.md", "CHANGELOG.md", "Cargo.lock", "NOTICE", "README.md", "ROADMAP.md",
)  # fmt: skip
OUR_ID = "io.github.whatsthatbrother.BrotherPdfly"
MAX_DROPS = 8


def git(*args, data=None, ok=(0,)):
    done = subprocess.run(["git", *args], input=data, capture_output=True)
    if ok is not None and done.returncode not in ok:
        raise RuntimeError(f"git {args[0]}: {done.stderr.decode(errors='replace')}")
    return done


def text(*args):
    return git(*args).stdout.decode(errors="replace").strip()


def ours_named(content):
    """`content` with the product's name and ID changed to ours. Marks written into PDF files (`/PdfCraft…`) stay."""
    content = re.sub(rb"(?<![/\w])PdfCraft(?!\w)", b"Brother Pdfly", content)
    return re.sub(rb"ai\.storyteller\.pdfcraft(?!\.nightly)", OUR_ID.encode(), content)


def our_path(path):
    return ours_named(path.encode()).decode()


def blob(commit, path):
    return git("cat-file", "blob", f"{commit}:{path}").stdout


def plain(subject):
    """A subject that neither links to another repository's reports nor mentions anybody."""
    subject = re.sub(r"\s*\(?#\d+\)?", "", subject)
    subject = re.sub(r"[`<>\[\]@|*]", "", ours_named(subject.encode()).decode())
    return " ".join(subject.split())[:120] or "no title"


# A branch taking in the main line, not the other way round.
BACK = re.compile(r"^Merge (?!#|pull request).*\bmain\b(?!.* into '?main'?$)", re.I)


def merges_since(since, last):
    """The changes merged between two commits, oldest first.

    Following first parents alone goes astray where main was moved onto a branch that had merged main into itself:
    what follows is that branch's own history, and its merges bring all of main again. There the branch counts as one
    change against the main it had merged last, and the search goes on from that main."""
    parents, subjects = {}, {}
    for line in text("log", "--format=%H%x00%P%x00%s", f"{since}..{last}").splitlines():
        commit, above, subject = line.split("\0", 2)
        parents[commit], subjects[commit] = above.split(), subject
    out, run, at = [], [], last
    while at in parents:
        above = parents[at]
        if len(above) > 1 and BACK.match(subjects[at]):
            out.append(Merge(above[1], run[0] if run else at))
            run, at = [], above[1]
            continue
        if len(above) > 1:
            out += [Merge(f"{c}^1", c) for c in run]
            run = []
            out.append(Merge(above[0], at))
        else:
            run.append(at)
        at = above[0] if above else ""
    out += [Merge(f"{c}^1", c) for c in run]
    return out[::-1]


class Merge:
    def __init__(self, before, commit):
        self.before, self.commit = before, commit
        subject = text("log", "-1", "--format=%s", commit)
        own = text("log", "--reverse", "--no-merges", "--format=%s", f"{before}..{commit}").splitlines()
        # The first commit of a pull request says what it is about; "Merge … into main" doesn't.
        title = own[0] if own and subject.lower().startswith("merge") else subject
        numbers = re.findall(r"#(\d+)", subject)
        self.name = plain(title) + (f" (upstream {', '.join(numbers)})" if numbers else "")
        self.why = ""

    def changes(self):
        """What it changes here: our path → the new content (None: removed). Sets `why` when it can't be taken."""
        listed = git("diff-tree", "-r", "-z", "--no-renames", "--name-status", self.before, self.commit).stdout
        parts = listed.decode(errors="surrogateescape").split("\0")[:-1]
        out = {}
        clash = []
        for status, path in zip(parts[::2], parts[1::2]):
            if path.startswith(OURS):
                continue
            here = Path(our_path(path))
            if here.is_symlink() or ".." in here.parts:
                clash.append(path)
                continue
            now = here.read_bytes() if here.is_file() else None
            old = None if status == "A" else blob(self.before, path)
            new = None if status == "D" else blob(self.commit, path)
            if old and new and self.moves_libraries(old, new):
                self.why = "moves the shared libraries, whose copies in `vendor/` have to follow"
                return {}
            binary = b"\0" in (old or b"") + (new or b"")
            if not binary:
                old, new = (c if c is None else ours_named(c) for c in (old, new))
            if now == new or (status == "M" and now is None):
                continue  # Taken already, or a file that we removed.
            if now == old:
                out[here] = new
            elif status == "M" and not binary:
                merged = self.merged(now, old, new, "test" in path)
                if merged is None:
                    clash.append(path)
                else:
                    out[here] = merged
            else:
                clash.append(path)
        if clash:
            more = f" and {len(clash) - 3} more" if len(clash) > 3 else ""
            self.why = "changes the same code as we did in " + ", ".join(f"`{plain(p)}`" for p in clash[:3]) + more
            return {}
        return out

    @staticmethod
    def moves_libraries(old, new):
        revs = [set(re.findall(rb'craft-libs"[^\n]*rev = "([0-9a-f]+)"', c)) for c in (old, new)]
        return bool(revs[0]) and revs[0] != revs[1]

    @staticmethod
    def merged(now, old, new, tests):
        """The three-way merge, or None on a clash. In a file of tests, tests that both sides add in one place are
        no clash: both stay."""
        with tempfile.TemporaryDirectory() as folder:
            files = [Path(folder, n) for n in ("now", "old", "new")]
            for file, content in zip(files, (now, old, new)):
                file.write_bytes(content)
            done = git("merge-file", "-p", "--diff3", *map(str, files), ok=None)
        if done.returncode == 0:
            return done.stdout
        if not tests:
            return None
        clash = rb"^<{7} [^\n]*\n(.*?)^\|{7} [^\n]*\n(.*?)^={7}\n(.*?)^>{7} [^\n]*\n"
        both = True

        def join(m):
            nonlocal both
            both &= not m[2].strip()
            # The brace that closes the last test of either side comes after the clash.
            open_end = done.stdout[m.end() : m.end() + 2] == b"}\n" and not m[1].endswith(b"\n}\n")
            return m[1] + (b"}\n\n" if open_end else b"") + m[3]

        out = re.sub(clash, join, done.stdout, flags=re.M | re.S)
        return out if both else None


def apply(base, merges):
    """The merges as commits on `base`; returns those taken. The others say why not."""
    git("reset", "-q", "--hard", base)
    taken = []
    for merge in merges:
        if merge.why.startswith("does not compile"):
            continue
        merge.why = ""
        changes = merge.changes()
        if merge.why:
            continue
        for path, content in changes.items():
            if content is None:
                path.unlink()
            else:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content)
        git("add", "-A")
        if git("diff", "--cached", "--quiet", ok=(0, 1)).returncode:
            git("commit", "-q", "-m", merge.name)
            merge.here = text("rev-parse", "HEAD")
            taken.append(merge)
        else:
            merge.why = "nothing"
    return taken


def compiles(commit):
    git("checkout", "-q", "--detach", commit)
    done = subprocess.run(["cargo", "check", "--quiet", "--workspace", "--all-targets"])
    git("checkout", "-q", "--", "Cargo.lock")
    return done.returncode == 0


def settle(base, merges, branch, until):
    """Leaves out, one by one, the merges that break the build."""
    for _ in range(MAX_DROPS):
        taken = apply(base, merges)
        if not taken or compiles(taken[-1].here):
            git("checkout", "-q", branch)
            return taken
        if not compiles(base):
            sys.exit("The branch does not compile before anything is taken.")
        good, bad = -1, len(taken) - 1
        while bad - good > 1:
            if time.time() > until:
                sys.exit("Out of time looking for the merge that breaks the build.")
            middle = (good + bad) // 2
            if compiles(taken[middle].here):
                good = middle
            else:
                bad = middle
        taken[bad].why = "does not compile with our code"
        git("checkout", "-q", branch)
    sys.exit(f"More than {MAX_DROPS} merges break the build.")


def record(last, day, left):
    """Writes down the commit taken last and what was left out."""
    notices = NOTICES.read_text()
    NOTICES.write_text(TAKEN.sub(lambda m: m[1] + last + m[3] + day + m[5], notices))
    if left:
        known = LEFT.read_text() if LEFT.exists() else (
            "# Upstream changes left out\n\n"
            "`.github/workflows/weekly-fixes.yml` adds to this list. Take a line out once its change is in, or isn't wanted.\n"
        )
        lines = "".join(f"- {m.name}, `{m.commit[:12]}`: {m.why}.\n" for m in left)
        LEFT.write_text(f"{known.rstrip()}\n\n## {day}\n\n{lines}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--upstream", default="upstream/main")
    parser.add_argument("--report", default="upstream-report.md")
    parser.add_argument("--no-check", action="store_true", help="don't compile")
    parser.add_argument("--hours", type=float, default=4.0)
    args = parser.parse_args()

    if text("status", "--porcelain", "--untracked-files=no"):
        sys.exit("There are changes that aren't committed.")
    found = TAKEN.search(NOTICES.read_text())
    if not found:
        sys.exit(f"{NOTICES} does not say which commit was taken last.")
    since, last = found[2], text("rev-parse", f"{args.upstream}^{{commit}}")
    git("merge-base", "--is-ancestor", since, last)
    merges = merges_since(since, last)
    base, branch = text("rev-parse", "HEAD"), text("rev-parse", "--abbrev-ref", "HEAD")
    if args.no_check:
        taken = apply(base, merges)
    else:
        taken = settle(base, merges, branch, time.time() + args.hours * 3600)
    left = [m for m in merges if m.why and m.why != "nothing"]
    if merges:
        if taken and not args.no_check:
            subprocess.run(["cargo", "fmt", "--all"], check=True)
            subprocess.run(["cargo", "metadata", "--format-version", "1"], check=True, stdout=subprocess.DEVNULL)
        record(last, text("log", "-1", "--format=%cs", last), left)
        git("add", "-A")
        git("commit", "-q", "-m", f"Upstream taken up to {last[:12]}")
    lines = [f"New upstream since last time: {len(merges)}. Taken: {len(taken)}. Left for a person: {len(left)}.", ""]
    for title, listed in (("Taken", taken), ("Left out", left)):
        if listed:
            lines += [f"### {title}", ""] + [f"- {m.name}" + (f": {m.why}" if m in left else "") for m in listed] + [""]
    Path(args.report).write_text("\n".join(lines))
    print(lines[0])


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Merges a state of the original into the branch that is checked out: `merge.py <commit> <name>`.

Where both changed the same lines, two things are tried before anybody has to look at it:

- Some fixes here were offered to the original and are not in it yet. Each is one commit with the line
  `Upstream-PR: <number>`, and is only borrowed. It goes when the original names that number itself, because then it has
  the fix or something better, and when it is in the way of the merge.
- What the fork adds to the files of the original is mostly one line each, next to lines the original may change. Merged
  word by word instead of line by line, both fit.

After that every line of the fork has to be in the function it was in before. It says in French what it did. If something
is left to do by hand it says what, changes nothing and ends with 3.
"""
import collections
import difflib
import os
import re
import subprocess
import sys
import tempfile

# Made by cargo, so it is made again and not merged.
LOCK = "Cargo.lock"
MARK = 24


class Failed(Exception):
    pass


def git(*args, text="", ok=(0,), env=None):
    """The output of git, and how it ended. Bytes that are no text survive."""
    env = {**os.environ, **env} if env else None
    r = subprocess.run(["git", *args], input=text.encode("utf-8", "surrogateescape"), capture_output=True, env=env)
    if r.returncode not in ok:
        raise Failed(f"git {args[0]}: {r.stderr.decode('utf-8', 'replace').strip()}")
    return r.stdout.decode("utf-8", "surrogateescape"), r.returncode


def out(*args, **more):
    return git(*args, **more)[0].strip()


def lines(text):
    return re.findall(r"[^\n]*\n|[^\n]+$", text)


def subject(commit):
    return out("log", "-1", "--format=%s", commit)


def content(tree, path):
    return git("show", f"{tree}:{path}")[0]


# Borrowed fixes


def borrowed(head, new):
    """Those that are still here, the newest first: commit and number."""
    back = set(re.findall(r"^This reverts commit ([0-9a-f]{40})", git("log", "--format=%B", f"{new}..{head}")[0], re.M))
    form = "--format=%H %(trailers:key=Upstream-PR,valueonly,separator=%x20)"
    found = (l.split() for l in out("log", "--topo-order", "--no-merges", form, f"{new}..{head}").splitlines())
    return [(l[0], l[1]) for l in found if len(l) > 1 and l[0] not in back]


def without(head, fix, why):
    """A commit that is `head` without this fix. `None` if something else was built on it."""
    tree, code = git("merge-tree", "--write-tree", "--no-messages", f"--merge-base={fix}", head, f"{fix}^", ok=(0, 1))
    if code:
        return None
    return out("commit-tree", tree.strip(), "-p", head, "-m", f"Give back: {subject(fix)}", "-m", why, "-m", f"This reverts commit {fix}.")


def merged(head, new):
    """The files of the merge as git makes it, and the names of those in which something clashes."""
    tree, *files = git("merge-tree", "--write-tree", "--name-only", "--no-messages", "-z", head, new, ok=(0, 1))[0].split("\0")
    return tree.strip(), sorted({f for f in files if f})


def clashes(head, new):
    """In how many places something clashes."""
    tree, files = merged(head, new)
    n = 0
    for f in files:
        if f != LOCK:
            there = git("cat-file", "-e", f"{tree}:{f}", ok=(0, 1, 128))[1] == 0
            n += max(1, len(re.findall(r"^<{7} ", content(tree, f), re.M)) if there else 1)
    return n


def give_back(head, new, said):
    def gone(fix, number, why):
        said.append(f"- {subject(fix)} (PR {number}) : {why}")

    for fix, number in borrowed(head, new):
        if out("log", "-1", "--format=%h", "-E", "--grep", f"#{number}([^0-9]|$)", f"{head}..{new}"):
            next = without(head, fix, "The original has it now, or something instead of it.")
            if next:
                head = next
                gone(fix, number, "l'original l'a repris")

    why = "It was in the way of a newer state of the original."
    n = clashes(head, new)
    while n:
        found = None
        # One of them alone.
        for fix, number in borrowed(head, new):
            next = without(head, fix, why)
            if next and clashes(next, new) < n:
                found, names = next, [(fix, number)]
                break
        # Several in the same place: the newest that touch a file that clashes, until there are fewer clashes.
        if not found:
            files, fewer, names = set(merged(head, new)[1]), head, []
            for fix, number in borrowed(head, new):
                touches = out("diff-tree", "--no-commit-id", "--name-only", "-r", fix).splitlines()
                next = files.intersection(touches) and without(fewer, fix, why)
                if next:
                    fewer = next
                    names.append((fix, number))
                    if clashes(fewer, new) < n:
                        found = fewer
                        break
        if not found:
            return head
        head, n = found, clashes(found, new)
        for fix, number in names:
            gone(fix, number, "gênait la fusion")
    return head


# Word by word


def three(ours, base, theirs):
    """Merges lists of lines. A place that clashes is a tuple of the three."""
    with tempfile.TemporaryDirectory() as d:
        names = [os.path.join(d, n) for n in ("ours", "base", "theirs")]
        for n, side in zip(names, (ours, base, theirs)):
            with open(n, "wb") as f:
                f.write("".join(side).encode("utf-8", "surrogateescape"))
        text = git("merge-file", "-p", "--diff3", f"--marker-size={MARK}", *names, ok=range(128))[0]
    result, sides = [], None
    for l in lines(text):
        if l.startswith("<" * MARK):
            sides = [[], [], []]
            at = 0
        elif sides and l.startswith("|" * MARK):
            at = 1
        elif sides and l.startswith("=" * MARK):
            at = 2
        elif sides and l.startswith(">" * MARK):
            result.append(tuple(sides))
            sides = None
        else:
            (sides[at] if sides else result).append(l)
    return result


def words(base, side, new):
    """Each word, space and sign of `side` as a line of its own. But what is new in it as whole lines is one, with its number in
    `new`, so that no part of it can be taken for something that was there before."""
    result = []
    for kind, _, _, a, b in difflib.SequenceMatcher(None, base, side, False).get_opcodes():
        text = "".join(side[a:b])
        if kind == "insert":
            result.append(f"\1{new.setdefault(text, len(new))}\n")
        else:
            result += [w.replace("\\", "\\\\").replace("\n", "\\n") + "\n" for w in re.findall(r"\w+|[^\S\n]+|\n|[^\w\s]", text)]
    return result


def unwords(lines, new):
    old = {f"\1{n}\n": text for text, n in new.items()}
    return "".join(old[l] if l in old else re.sub(r"\\(.)", lambda m: "\n" if m[1] == "n" else m[1], l[:-1]) for l in lines)


def fit_words(ours, base, theirs):
    """What both sides make of these lines, or `None`."""
    result, new = "", {}
    for part in three(*(words(base, side, new) for side in (ours, base, theirs))):
        if isinstance(part, str):
            result += unwords([part], new)
            continue
        a, b, c = part
        if not b and all(l.startswith("\1") for l in a + c):
            # Both add lines here. Ours go first, so that no `_ =>` can come before them.
            result += unwords(a + c, new)
        elif a[0:1] and a[0].startswith("\1") and a[1:] == b:
            # Ours are new, and what comes after them was changed or taken away.
            result += unwords(a[:1] + c, new)
        elif a[0:1] and a[-1].startswith("\1") and a[:-1] == b and (not c or c[-1] == "\\n\n"):
            # The same with what comes before them.
            result += unwords(c + a[-1:], new)
        else:
            return None
    return result


def fit(ours, base, theirs):
    """The same for a whole file."""
    result = []
    for part in three(ours, base, theirs):
        result.append(part if isinstance(part, str) else fit_words(*part))
    return None if None in result else "".join(result)


def fit_all(head, new, said):
    """The files of the merge, and those that are left to somebody."""
    tree, files = merged(head, new)
    base = out("merge-base", head, new)
    left, done = [], {}
    for f in files:
        if f == LOCK:
            done[f] = content(new, f)
            continue
        try:
            text = fit(*(lines(content(t, f)) for t in (head, base, new)))
        except Failed:
            # One of the three does not have it.
            text = None
        if text is None:
            left.append(f)
        else:
            done[f] = text
            said.append(f"- {f} : fusionné mot à mot")
    if left or not done:
        return tree, left
    with tempfile.TemporaryDirectory() as d:
        env = {"GIT_INDEX_FILE": os.path.join(d, "index")}
        git("read-tree", tree, env=env)
        for f, text in done.items():
            blob = out("hash-object", "-w", "--stdin", text=text)
            mode = out("ls-tree", new, "--", f).split()[0]
            git("update-index", "--cacheinfo", f"{mode},{blob},{f}", env=env)
        return out("write-tree", env=env), []


# Whether everything is where it was

NAMED = re.compile(r'(?:pub(?:\([^)]*\))? +)?(?:(?:const|async|unsafe|extern(?: +"[^"]*")?) +)*((?:fn|enum|struct|trait|union|mod|macro_rules!) +\w+|impl\b[^{]*)')


def places(path, text):
    """For each line the names of what it is in: `impl App`, `fn draw`."""
    stack, all = [], []
    for l in text.split("\n"):
        s = l.strip()
        depth = len(l) - len(l.lstrip())
        if path.endswith(".toml"):
            if s.startswith("["):
                stack = [(0, s)]
        elif s:
            # `) -> bool {` still belongs to what began above.
            closes = s[0] in ")]}"
            while stack and (stack[-1][0] > depth or stack[-1][0] == depth and not closes):
                stack.pop()
        all.append(tuple(n for d, n in stack if n and (d < depth or path.endswith(".toml"))))
        if s and not path.endswith(".toml") and s[0] not in ")]}":
            m = NAMED.match(s)
            stack.append((depth, m and m[1].strip()))
    return all


def added(old, new):
    """The lines that `new` has and `old` has not: by file and text, where they are. Only of files that both have."""
    found = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
    path = where = None
    for l in git("diff", "-U0", "--no-renames", "--no-ext-diff", "--no-color", "--diff-filter=M", old, new, "--", "*.rs", "*.toml")[0].split("\n"):
        if l.startswith("+++ b/"):
            path, where = l[6:].rstrip("\t"), None
        elif l.startswith("@@ "):
            at = int(re.match(r"@@ -\S+ \+(\d+)", l)[1]) - 1
        elif l.startswith("+") and not l.startswith("+++"):
            where = where or places(path, content(new, path))
            if re.search(r"\w", l):
                found[path][l[1:].strip()][where[at]] += 1
            at += 1
    return found


def moved(head, new, tree):
    """Lines of the fork that ended up somewhere else."""
    was, now = added(out("merge-base", head, new), head), added(new, tree)
    return [f"{f} : `{text}`" for f, all in now.items() for text, at in all.items() if text in was[f] and at - was[f][text]]


def main(new, name):
    if out("status", "--porcelain", "--untracked-files=no"):
        raise Failed("there are changes that are not committed")
    new, head = out("rev-parse", "--verify", new + "^{commit}"), out("rev-parse", "HEAD")
    if git("merge-base", "--is-ancestor", new, head, ok=(0, 1))[1] == 0:
        return 0
    said = []
    head = give_back(head, new, said)
    tree, left = fit_all(head, new, said)
    if left:
        print("Fichiers en conflit :\n", *(f"- {f}" for f in left), sep="\n")
        return 3
    left = moved(head, new, tree)
    if left:
        print("Lignes du fork qui ne sont plus à leur place :\n", *(f"- {l}" for l in left), sep="\n")
        return 3
    git("reset", "-q", "--hard", out("commit-tree", tree, "-p", head, "-p", new, "-m", f"Merge {name}"))

    # The list of exact versions is the one of the original. Cargo adds the crate that only the fork has.
    cargo = ["cargo", "metadata", "--format-version", "1"]
    if subprocess.run([*cargo, "--locked"], capture_output=True).returncode:
        subprocess.run(cargo, stdout=subprocess.DEVNULL, check=True)
    if git("diff", "--quiet", "HEAD", "--", LOCK, ok=(0, 1))[1]:
        git("commit", "-q", "--amend", "--no-edit", "--", LOCK)
    if said:
        print(*said, sep="\n")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(*sys.argv[1:]))
    except Failed as e:
        print(e, file=sys.stderr)
        sys.exit(2)

"""Makes signs.txt and names/*.txt anew, for a newer version of Unicode.

    python make.py FOLDER

FOLDER holds what Unicode publishes, under the names used here:
    emoji-test.txt   https://unicode.org/Public/emoji/16.0/emoji-test.txt
    ann/<lang>.json  https://github.com/unicode-org/cldr-json, cldr-annotations-full/annotations/<lang>/annotations.json
    der/<lang>.json  the same, cldr-annotations-derived-full/annotationsDerived/<lang>/annotations.json

The data is under the Unicode License v3, see LICENSE-UNICODE.
"""
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).parent
FROM = Path(sys.argv[1])
# The languages of Smooth, and what Unicode calls them.
OTHER = {"nb": "no", "zh-cn": "zh", "zh-tw": "zh-Hant"}
LANGS = sorted(p.stem for p in (HERE / "../../core/src/lang").glob("*.txt"))
# In these one can look for more than the name. All of them together would be a quarter of the whole program.
FULL = {"en", "fr", "de", "es", "it", "pt", "nl", "pl", "ru", "uk", "tr", "ja", "ko", "zh-cn"}
WORDS = 6
TONES = [chr(c) for c in range(0x1F3FB, 0x1F400)]
MEDIUM = TONES[2]
GROUPS = {
    "Smileys & Emotion": "smileys",
    "People & Body": "people",
    "Animals & Nature": "nature",
    "Food & Drink": "food",
    "Travel & Places": "travel",
    "Activities": "activities",
    "Objects": "objects",
    "Symbols": "symbols",
    "Flags": "flags",
}
# Signs that are on few keyboards. Letters come last.
SIGNS = """
« » “ ” ‘ ’ „ … – — · • ◦ ¿ ¡ ‽ § ¶ † ‡ ※ ′ ″ ° ‰ © ® ™ № ª º
€ $ £ ¥ ¢ ₹ ₽ ₩ ₿ ₺ ₴ ₪ ₫ ₦ ₱
± × ÷ − ≠ ≈ ≤ ≥ ∞ √ ∑ ∏ ∫ ∂ ∆ ∇ ∈ ∉ ⊂ ⊆ ∪ ∩ ∅ ∀ ∃ ¬ ∧ ∨ ∴ ∵ ∝ ∠ ⊥ ∥ ≡ ≅ ¹ ² ³ ½ ¼ ¾ ⅓ ⅔ µ π Ω α β γ δ λ θ φ σ
← → ↑ ↓ ↔ ↕ ⇐ ⇒ ⇑ ⇓ ⇔ ↩ ↪ ↵ ↳ ↺ ↻ ⇄ ⇅ ⇥ ⇧ ⌘ ⌥ ⌃ ⎋ ⌫ ⏎
■ □ ▪ ▫ ▲ △ ▼ ▽ ► ▶ ◀ ◄ ◆ ◇ ● ○ ◉ ◎ ★ ☆ ✓ ✔ ✗ ✘ ♥ ♡ ♦ ♣ ♠ ♪ ♫ ♯ ♭
À Â Ä Ç É È Ê Ë Î Ï Ô Ö Ù Û Ü Ÿ Œ œ Æ æ ß Ñ ñ Ø ø Å å Ã ã Õ õ Ł ł
""".split()


def read(folder, lang, key):
    return json.loads((FROM / folder / f"{OTHER.get(lang, lang)}.json").read_text(encoding="utf-8"))[key]["annotations"]


def plain(s):
    return s.replace("\ufe0f", "")


groups, toned, at = {}, {}, None
for line in (FROM / "emoji-test.txt").read_text(encoding="utf-8").splitlines():
    if line.startswith("# group:"):
        at = GROUPS.get(line.split(":", 1)[1].strip())
        continue
    if at is None or not line or line.startswith("#"):
        continue
    left, right = line.split("#", 1)
    code, status = (x.strip() for x in left.split(";"))
    if status != "fully-qualified":
        continue
    s = "".join(chr(int(c, 16)) for c in code.split())
    if any(t in s for t in TONES):
        # Two people get the same colour.
        if not any(t in s for t in TONES if t != MEDIUM):
            toned[plain(s.replace(MEDIUM, ""))] = s.replace(MEDIUM, "*")
        continue
    # Windows has no flags of countries and regions.
    if any(0x1F1E6 <= ord(c) <= 0x1F1FF or 0xE0020 <= ord(c) <= 0xE007F for c in s):
        continue
    groups.setdefault(at, []).append((s, int(re.search(r"E(\d+)\.", right).group(1))))

out = ["# Made by make.py. A sign, the version of Unicode it came with, and how it is written with a colour of skin in the place of *."]
order = []
for name, all_ in groups.items():
    out.append(f"@{name}")
    for s, version in all_:
        out.append("\t".join([s, str(version)] + ([toned[plain(s)]] if plain(s) in toned else [])))
        order.append(s)
out.append("@signs")
for s in SIGNS:
    out.append(f"{s}\t0")
    order.append(s)
(HERE / "signs.txt").write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")

for lang in LANGS:
    a, d = read("ann", lang, "annotations"), read("der", lang, "annotationsDerived")
    lines = []
    for s in order:
        k = plain(s)
        e = a.get(s) or a.get(k) or d.get(s) or d.get(k) or {}
        name = (e.get("tts") or [""])[0].replace("|", " ").strip()
        words = []
        for w in e.get("default", []) if lang in FULL else []:
            w = w.replace("|", " ").strip()
            low = w.lower()
            # What the name says, or a longer word, need not be said again.
            if low in name.lower() or any(x.lower().startswith(low) for x in words):
                continue
            words.append(w)
        lines.append("|".join([name] + words[:WORDS]))
    (HERE / "names" / f"{lang}.txt").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
print(len(order), "signs,", len(toned), "with colours of skin,", len(LANGS), "languages")

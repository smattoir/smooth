"""Import the portable part of Prisme's online catalogue. No profile or credentials."""
import json
import sys
from pathlib import Path

catalog = json.loads(Path(sys.argv[1]).read_text(encoding="utf8"))
assert catalog["format"] == 1
sources = {x["id"]: {k: x[k] for k in ("key", "hosts", "search", "answer", "page")}
           for x in catalog["libraries"] if x["id"] in ("coverr", "steam-atelier") and x["start"] != "off"}
assert len(sources) == 2
Path(__file__).with_name("sources.json").write_text(json.dumps(
    dict(sources, never=catalog["never"]), indent=2, ensure_ascii=False) + "\n", encoding="utf8")

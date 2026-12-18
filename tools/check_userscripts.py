#!/usr/bin/env python3
"""Offline compatibility checks. No supplied userscript text executes."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples/extensions"
IANA = "https://www.iana.org"
MDN = "https://developer.mozilla.org"
EXAMPLE = "https://example.org"


def main():
    directory = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    with tempfile.TemporaryDirectory(prefix="enzim-script-review-") as temp:
        tmp = Path(temp)
        env = os.environ.copy()
        for key in ["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME"]:
            env[key] = str(tmp / key)
        tests = []

        def check(name, path, site=IANA, valid=False):
            result = subprocess.run(
                [str(ROOT / "tools/browser"), "--check-userscript", str(path), site],
                cwd=ROOT, env=env, capture_output=True, timeout=30, text=True,
            )
            if result.returncode != (0 if valid else 2) or (not valid and result.stdout):
                raise ValueError(f"{name}: {result.returncode} {result.stderr[:180]}")
            tests.append(name)
            print("Accepted" if valid else "Refused", name)
            if valid:
                recipe = json.loads(result.stdout)
                if set(recipe) - {"name", "match", "include", "exclude", "steps", "early", "idle"}:
                    raise ValueError("unexpected review data")
                return recipe

        for tag, site, steps, phase in [
            ("iana-reading", IANA, 5, "early"),
            ("iana-type", IANA, 3, "end"),
            ("mdn-headings", MDN, 4, "idle"),
            ("focus", EXAMPLE, 2, "end"),
            ("reading", EXAMPLE, 3, "idle"),
        ]:
            path = EXAMPLES / f"{tag}.user.js"
            review = check(tag, path, site, True)
            assert len(review["steps"]) == steps
            assert bool(review.get("early")) == (phase == "early")
            assert bool(review.get("idle")) == (phase == "idle")
            dest = tmp / f"{tag}.json"
            dest.write_text(json.dumps(review))
            assert review == check(tag + " normalized JSON", dest, site, True)
            if directory:
                directory.mkdir(exist_ok=True)
                (directory / dest.name).write_text(json.dumps(review, indent=2) + "\n")
        original = EXAMPLES / "iana-reading.user.js"
        template = original.read_text()
        for site in [MDN, IANA + "/", IANA + "/help", "http://www.iana.org", "https://localhost"]:
            check("invalid review origin " + site, original, site)
        scratch = tmp / "invalid.user.js"
        for name, old, new in [
            ("remote code", "@noframes", "@require https://example.org/extra.js"),
            ("unsupported grants", "GM_addStyle", "GM_xmlhttpRequest"),
            ("storage", "@noframes", "@grant GM_getValue"),
            ("unreviewed include", "https://www.iana.org/domains/*", "https://example.org/*"),
            ("wildcard host", "www.iana.org/help/", "*.iana.org/help/"),
            ("wildcard scheme", "https://www.iana.org/help", "*://www.iana.org/help"),
            ("dotted path", "/help/*", "/help/../*"),
            ("query", "/help/*", "/help/?id=x"),
            ("malformed metadata", "@noframes", "@noframes yes"),
            ("timing override", "@noframes", "@run-at document-idle"),
            ("unexpected header", "@noframes", "@something"),
            ("script tail", "})();", "})();\nlog('tail');"),
            ("button rule", "h1 {", "button {"),
            ("interpolation", "center", "$" + "{name}"),
            ("resource URL", "text-align: center", "background: url(https://example.org/a)"),
            ("over budget", "h1 {", "h1,h2,h3,p,aside,nav,footer {"),
        ]:
            value = template.replace(old, new)
            assert value != template
            scratch.write_text(value)
            check(name, scratch)
        scratch.write_bytes(b"\xff")
        check("non UTF-8", scratch)
        scratch.write_bytes(b" " * (16 * 1024 + 1))
        check("oversize", scratch)
        link = tmp / "link.user.js"
        link.symlink_to(original)
        check("symlink", link)
        check("directory", temp)
        print(f"{len(tests)} CLI checks passed (10 accepted, {len(tests)-10} refused)")


if __name__ == "__main__":
    main()

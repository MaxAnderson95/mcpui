"""Collect redistribution notices from the sources selected by Cargo.lock."""

import json
import subprocess
from pathlib import Path


def notices(packages):
    rune = next(p for p in packages if p["name"] == "rune")
    root = Path(rune["manifest_path"]).parents[2]
    yield "Rune and Anomaly Rune UI (MIT)", root / "LICENSE"
    for name in (
        "THIRD_PARTY_NOTICES.md",
        "crates/rune-a11y/THIRD_PARTY_NOTICES.md",
        "crates/rune-brotli/LICENSE-BSD-3-CLAUSE",
        "crates/rune-brotli/LICENSE-MIT",
        "crates/rune-highlights/vendor/LICENSE.md",
        "crates/rune-kit-core/assets/math/FONT_NOTICE.txt",
        "crates/rune-kit-core/assets/math/OFL.txt",
        "crates/rune-svg/LICENSE-BSD-3-CLAUSE",
        "crates/rune-text-fonts/assets/IBMPlexMono-LICENSE.txt",
        "crates/rune-text-fonts/assets/Inter-LICENSE.txt",
        "crates/rune-win32/LICENSE-MIT",
        "themes/opencode/assets/fonts/IBMPlexMono-LICENSE.txt",
        "themes/opencode/assets/fonts/Inter-LICENSE.txt",
    ):
        yield f"Rune: {name}", root / name

    for package in packages:
        if not (package["source"] or "").startswith("registry+"):
            continue
        label = f'{package["name"]} {package["version"]}'
        directory = Path(package["manifest_path"]).parent
        files = sorted(directory.glob("LICENSE*"))
        if not files and package["name"].startswith("objc2"):
            # The objc2 crates are MIT licensed but do not package the license text.
            files = [Path(__file__).parents[1] / "assets/licenses/objc2-LICENSE-MIT.txt"]
        if not files:
            raise SystemExit(f"Missing license for {label}")
        for file in files:
            yield f"{label}: {file.name}", file


metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version=1"]
))
target = Path(metadata["target_directory"]) / "THIRD-PARTY-NOTICES.txt"
target.parent.mkdir(parents=True, exist_ok=True)
with target.open("w", encoding="utf-8", newline="\n") as out:
    for label, file in notices(metadata["packages"]):
        out.write(f"## {label}\n\n{file.read_text(encoding='utf-8')}\n\n")

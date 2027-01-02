"""Run the optional egui navigation check on an isolated copy without user projects."""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile


def check_navigation():
    root = Path(__file__).resolve().parents[1]
    target = root / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="navigation-") as temp:
        stage = Path(temp)
        for name in ("Cargo.toml", "Cargo.lock"):
            shutil.copyfile(root / name, stage / name)
        for name in ("assets", "src"):
            shutil.copytree(root / name, stage / name)
        for name in ("docs/功能清單.md", "docs/ui-next/groups.json"):
            (stage / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(root / name, stage / name)
        for name in ("navigation.rs", "functions.rs"):
            shutil.copyfile(root / "scripts" / name, stage / "src" / name)
        shutil.copytree(root / "tests/fixtures", stage / "tests/fixtures")
        with (stage / "src/main.rs").open("a", encoding="utf-8") as source:
            source.write('\ninclude!("navigation.rs");\ninclude!("functions.rs");\n')
        subprocess.run(
            ["cargo", "test", "--locked", "--bin", "stitch-design",
             "--", "full_menu_navigation", "--nocapture"],
            cwd=stage,
            env={**os.environ, "CARGO_TARGET_DIR": str(target)},
            check=True,
        )


if __name__ == "__main__":
    check_navigation()

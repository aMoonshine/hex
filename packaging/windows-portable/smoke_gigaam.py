"""Verify a portable ZIP and run GigaAM v4 from a path with Cyrillic characters."""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
from tempfile import TemporaryDirectory
import time
from zipfile import ZipFile


MODEL_NAME = "gigaam-v4-rnnt-q8_0.gguf"
PORTABLE_DIRS = {"Data", "Profile", "Temp"}


def smoke(archive: Path, weights: Path, wav: Path, scratch: Path, require_vulkan=False) -> None:
    with TemporaryDirectory(prefix="Тест Hex Кириллица ", dir=scratch) as directory:
        root = Path(directory).resolve()
        with ZipFile(archive) as package:
            assert PORTABLE_DIRS.isdisjoint(Path(entry).parts[0] for entry in package.namelist())
            assert package.read("LICENSE") == package.read("licenses/Hex-MIT.txt")
            package.extractall(root)

        env = dict(os.environ, HEX_NO_AUDIO="1", HEX_DISABLE_UPDATES="0")

        def hex_cli(*args: str | Path) -> str:
            result = subprocess.run(
                [root / "hex.exe", *args],
                cwd=scratch,
                env=env,
                capture_output=True,
                encoding="utf-8",
                errors="replace",
                timeout=120,
                check=False,
            )
            if result.returncode:
                raise RuntimeError(f"hex {args}: {result.stdout}{result.stderr}")
            return result.stdout

        assert "updates off" in hex_cli("--version")
        assert "Usage:" in hex_cli("--help")
        assert PORTABLE_DIRS.isdisjoint(item.name for item in root.iterdir())
        print("--version and --help leave the portable folders absent", flush=True)

        models = root / "Data" / "models"
        models.mkdir(parents=True)
        shutil.copyfile(weights, models / MODEL_NAME)
        recording = root / "Русская речь.wav"
        shutil.copyfile(wav, recording)

        def check_device(choice: str, expected: str) -> str:
            device = root / "device.json"
            device.write_text(json.dumps({"transcription_device": choice}), encoding="utf-8")
            hex_cli("settings", "apply", device, "--json")
            check = hex_cli("model", "check", "gigaam_v4", "--language", "ru")
            assert "ready" in check and f"audio.cpp ({expected})" in check, check
            return check

        check = check_device("cpu", "CPU")
        if require_vulkan:
            gpu = root / "audiocpp-vulkan.dll"
            disabled = gpu.with_suffix(".disabled")
            gpu.rename(disabled)
            try:
                check_device("gpu", "CPU")
            finally:
                disabled.rename(gpu)
            check_device("auto", "Vulkan")
            check = check_device("gpu", "Vulkan")
        bench = hex_cli("stream-bench", recording, "--model", "gigaam_v4", "--language", "ru", "--speed", "4")
        expected = "Vulkan" if require_vulkan else "CPU"
        assert f"device\taudio.cpp ({expected})" in bench, bench
        assert "(stream)" in bench and re.search(r"word_differences\s+0 of [1-9]\d*", bench), bench
        assert PORTABLE_DIRS.issubset(item.name for item in root.iterdir() if item.is_dir())
        print(root, check, bench, sep="\n", flush=True)

        preset = root / "probe-settings.json"
        preset.write_text(
            json.dumps({
                "transcription.model": "gigaam_v4",
                "transcription.language": "ru",
                "enable_on_launch": False,
            }),
            encoding="utf-8",
        )
        hex_cli("settings", "apply", preset, "--json")
        for runtime in (root / "audiocpp.dll", root / "audiocpp-vulkan.dll"):
            if runtime.exists():
                runtime.rename(runtime.with_suffix(".dll.disabled"))
        (root / "Data" / "onboarding-complete").touch()
        with subprocess.Popen(
            [root / "hex.exe", "--hidden"],
            cwd=scratch,
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        ) as app:
            try:
                # settings get reads the running app rather than the file.
                deadline = time.monotonic() + 16
                while True:
                    try:
                        saved = hex_cli("settings", "get", "transcription.model", "--json")
                        break
                    except RuntimeError:
                        if app.poll() is not None or time.monotonic() >= deadline:
                            raise
                        time.sleep(0.15)
                assert "gigaam_v4" in saved, saved
                hex_cli("quit", "--force", "--json")
                app.wait(timeout=12)
            finally:
                if app.poll() is None:
                    app.terminate()
                    app.wait(timeout=8)
        print("Saved Russian GigaAM v4 choice survives a missing runtime", flush=True)
        print("CYRILLIC PORTABLE GIGAAM SMOKE PASSED", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("weights", type=Path)
    parser.add_argument("russian_wav", type=Path)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--require-vulkan", action="store_true")
    args = parser.parse_args()
    smoke(args.archive, args.weights, args.russian_wav, args.scratch, args.require_vulkan)

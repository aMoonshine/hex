"""Package the Windows x64 release from an explicit list of build outputs."""

import argparse
import hashlib
from pathlib import Path
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo


HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]


def archive_files(args):
    files = {
        "hex.exe": args.exe,
        "audiocpp.dll": args.audio_dll,
        "portable.mode": HERE / "portable.mode",
        "Start-Hex.cmd": HERE / "Start-Hex.cmd",
        "Start-Hex.vbs": HERE / "Start-Hex.vbs",
        "README.md": REPO / "README.md",
        "LICENSE": REPO / "LICENSE",
        "licenses/Hex-MIT.txt": REPO / "LICENSE",
    }
    for dll in args.dll:
        if dll.suffix.lower() != ".dll" or dll.name.lower() in files:
            raise ValueError(f"Invalid or duplicate runtime DLL: {dll.name}")
        files[dll.name.lower()] = dll
    for license_file in args.license:
        name, separator, path = license_file.partition("=")
        if not separator or Path(name).name != name or not name.endswith(".txt"):
            raise ValueError("Use --license NAME.txt=PATH")
        entry = f"licenses/{name}"
        if entry in files:
            raise ValueError(f"Duplicate license: {entry}")
        files[entry] = Path(path)
    if "licenses/audio.cpp.txt" not in files:
        raise ValueError("Include the audio.cpp license as audio.cpp.txt")
    return files


def write_zip(path, files, forbidden):
    patterns = [
        spelling.lower().encode(encoding)
        for path in forbidden
        for spelling in {path, path.replace("/", "\\"), path.replace("\\", "/")}
        for encoding in ("utf-8", "utf-16le")
    ]
    with ZipFile(path, "x", compression=ZIP_DEFLATED, compresslevel=8) as archive:
        for name, source in sorted(files.items()):
            content = source.read_bytes()
            lowered = content.lower()
            if not content or any(pattern in lowered for pattern in patterns):
                raise ValueError(f"Empty file or private path in {name}")
            entry = ZipInfo(name, date_time=(2020, 1, 1, 0, 0, 0))
            archive.writestr(entry, content, compress_type=ZIP_DEFLATED, compresslevel=8)

    with ZipFile(path) as archive:
        if sorted(archive.namelist()) != sorted(files) or archive.testzip() is not None:
            raise ValueError("ZIP contents failed verification")
        for member in archive.infolist():
            print(f"{member.file_size:>12,d}  {member.filename}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--audio-dll", type=Path, required=True)
    parser.add_argument("--dll", type=Path, action="append", default=[])
    parser.add_argument("--license", action="append", default=[])
    parser.add_argument("--forbid-path", action="append", default=[])
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if args.output.suffix.lower() != ".zip":
        parser.error("The output must end in .zip")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    checksum = args.output.with_suffix(".zip.sha256")
    if args.output.exists() or checksum.exists():
        parser.error("Choose an output path that does not exist")
    with tempfile.TemporaryDirectory(dir=args.output.parent) as scratch:
        candidate = Path(scratch) / args.output.name
        write_zip(candidate, archive_files(args), args.forbid_path)
        with candidate.open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
        candidate.rename(args.output)
        checksum.write_text(f"{digest}  {args.output.name}\n", encoding="ascii")
    print(f"SHA256 {digest}")


if __name__ == "__main__":
    main()

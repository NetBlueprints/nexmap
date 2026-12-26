#!/usr/bin/env python3
"""Makes NexMap's package for the Microsoft Store, and checks it.

  package.py make <nexmap.exe> <version> <folder> [--release]
  package.py check <package.msix> [<nexmap.exe>] [--release]

The program is the one the installer has. The package is not signed: the Store does that.
"make" needs Windows and its SDK. With --release, identity.json has to hold what Partner
Center says, and not the words it holds until then.
"""
import glob
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ElementTree
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape

HERE = Path(__file__).resolve().parent
TOP = HERE.parents[2]
# Files of the person's own computer, or keys, have no place in it. A build on GitHub's
# machine names that machine's own folder, which is the same for everybody.
PRIVATE = re.compile(
    rb"/home/[a-z][a-z0-9_-]+/|/Users/[A-Za-z][A-Za-z0-9._-]+/|C:\\Users\\(?!runneradmin\b)[A-Za-z]"
    rb"|gh[opsu]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|-----BEGIN [A-Z ]*PRIVATE KEY-----"
)
# What Windows adds when it packs.
ADDED = {"AppxBlockMap.xml", "[Content_Types].xml", "AppxMetadata/CodeIntegrity.cat", "AppxSignature.p7x"}


def identity(release):
    who = json.loads((HERE / "identity.json").read_text("utf-8"))
    if set(who) != {"name", "publisher", "publisherDisplayName", "displayName"}:
        sys.exit("identity.json has to have name, publisher, publisherDisplayName and displayName")
    if release and any("PLACEHOLDER" in value or not value.strip() for value in who.values()):
        sys.exit("identity.json still has its placeholders. Copy the real words from Partner Center,"
                 " under Product identity: see docs/RELEASING.md")
    return who


def store_version(version):
    """The Store wants four numbers. The first may not be 0 and the last has to be, so NexMap
    0.5.0 is 1.5.0.0 there, and 1.0.0 will be 2.0.0.0. Every later version stays a higher one."""
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        sys.exit(f"{version} is not a version for the Store")
    major, minor, patch = map(int, version.split("."))
    if max(major + 1, minor, patch) > 65535:
        sys.exit(f"{version} is too high for the Store")
    return f"{major + 1}.{minor}.{patch}.0"


# Partner Center refuses a package for 10.0.17134 or older, whatever Microsoft's own check of
# packages says. The next Windows is version 1809.
OLDEST_IN_STORE = "10.0.17763"


def least():
    """The same Windows as for the installer, or the oldest the Store takes."""
    found = re.search(r"^MinVersion=(10\.0\.\d+)$", (HERE.parent / "nexmap.iss").read_text("utf-8"), re.M)
    if not found:
        sys.exit("nexmap.iss does not say which Windows it needs")
    return max(found[1], OLDEST_IN_STORE, key=lambda version: int(version.rsplit(".", 1)[1]))


def tool(name):
    """The newest one of Windows' SDK."""
    root = os.environ.get("WINDOWS_SDK_BIN", r"C:\Program Files (x86)\Windows Kits\10\bin")
    found = glob.glob(rf"{root}\10.*\x64\{name}.exe")
    if not found:
        sys.exit(f"{name}.exe of the Windows SDK is not here")
    return max(found, key=lambda path: [int(n) for n in Path(path).parts[-3].split(".")])


def run(*command):
    done = subprocess.run([str(word) for word in command], capture_output=True, text=True, errors="replace")
    if done.returncode:
        sys.exit(f"{command[0]} failed\n{done.stdout}{done.stderr}")


def files(program):
    """What is in the package, and where each comes from."""
    drawn = hashlib.sha256((TOP / "packaging/icon.svg").read_bytes() + (TOP / "packaging/document.svg").read_bytes())
    if (HERE / "icons/drawn-from").read_text().strip() != drawn.hexdigest():
        sys.exit("The mark has changed since the tiles were drawn. Run packaging/windows/store/icons.sh")
    content = {f"icons/{path.name}": path for path in sorted((HERE / "icons").glob("*.png"))}
    content["nexmap.exe"] = Path(program)
    content["LICENSE.txt"] = TOP / "LICENSE"
    content["Geist-OFL.txt"] = TOP / "crates/app/assets/fonts/OFL.txt"
    return content


def make(program, version, out, release):
    words = identity(release) | {"version": store_version(version), "least": least()}
    manifest = (HERE / "AppxManifest.xml").read_text("utf-8")
    for word, value in words.items():
        manifest = manifest.replace("{" + word + "}", escape(value, {'"': "&quot;"}))
    with tempfile.TemporaryDirectory() as folder:
        stage, config = Path(folder, "stage"), Path(folder, "priconfig.xml")
        for name, source in files(program).items():
            (stage / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, stage / name)
        (stage / "AppxManifest.xml").write_text(manifest, "utf-8")
        # The list by which Windows finds the picture of the right size.
        run(tool("makepri"), "createconfig", "/cf", config, "/dq", "en", "/o")
        # All of it stays in this one package.
        config.write_text(re.sub(r"<packaging>.*?</packaging>", "", config.read_text("utf-8-sig"), flags=re.S), "utf-8")
        run(tool("makepri"), "new", "/pr", stage, "/cf", config, "/mn", stage / "AppxManifest.xml",
            "/of", stage / "resources.pri", "/o")
        Path(out).mkdir(parents=True, exist_ok=True)
        package = Path(out, f"nexmap-{version}-windows-x86_64-store.msix")
        # This also holds the manifest against Microsoft's own rules for it.
        run(tool("makeappx"), "pack", "/o", "/h", "SHA256", "/d", stage, "/p", package)
    check(package, program, release)
    print(package)


def check(package, program=None, release=False):
    wrong = []
    with zipfile.ZipFile(package) as packed:
        inside = {name.replace("%20", " ") for name in packed.namelist()} - ADDED
        wanted = {name for name in files(program or "")} | {"AppxManifest.xml", "resources.pri"}
        wrong += [f"{name} is missing" for name in sorted(wanted - inside)]
        wrong += [f"{name} does not belong in it" for name in sorted(inside - wanted)]
        data = {name: packed.read(name) for name in inside}
    root = ElementTree.fromstring(data["AppxManifest.xml"])
    every = {element.tag.split("}")[1]: element for element in root.iter()}
    who, mine = every["Identity"], identity(release)
    for name, value in (("Name", mine["name"]), ("Publisher", mine["publisher"]), ("ProcessorArchitecture", "x64")):
        if who.get(name) != value:
            wrong.append(f"{name} is {who.get(name)} and not {value}")
    version = re.search(r'^version = "(.*)"', (TOP / "Cargo.toml").read_text("utf-8"), re.M)[1]
    if who.get("Version") != store_version(version):
        wrong.append(f"its version is {who.get('Version')}, which is not NexMap {version}")
    if every["TargetDeviceFamily"].get("MinVersion") != least() + ".0":
        wrong.append("it needs another Windows than the installer")
    asked = [element.get("Name") for element in root.iter() if element.tag.endswith("Capability")]
    if asked != ["runFullTrust"]:
        wrong.append(f"it asks for {asked}")
    logos = [value for element in root.iter() for name, value in element.attrib.items() if name.endswith("Logo")]
    logos += [element.text for element in root.iter() if element.tag.endswith("}Logo")]
    for logo in logos:
        start = logo.replace("\\", "/").removesuffix(".png") + "."
        if not any(name.startswith(start) for name in inside):
            wrong.append(f"there is no picture for {logo}")
    if b"{" in data["AppxManifest.xml"]:
        wrong.append("a word in the manifest was not filled in")
    for name, content in data.items():
        found = PRIVATE.search(content)
        if found:
            wrong.append(f"{name} has a private detail: {found[0][:60]!r}")
    if program and data.get("nexmap.exe") != Path(program).read_bytes():
        wrong.append("nexmap.exe is not the one it was made from")
    with tempfile.TemporaryDirectory() as folder:
        exe = Path(folder, "nexmap.exe")
        exe.write_bytes(data.get("nexmap.exe", b""))
        if subprocess.run([sys.executable, HERE.parent / "needs.py", exe]).returncode:
            wrong.append("nexmap.exe needs what not every Windows has")
    if wrong:
        sys.exit("The package is not right:\n  " + "\n  ".join(wrong))
    print(f"{who.get('Name')} {who.get('Version')}: {len(inside)} files, as they should be")


def main():
    words = [word for word in sys.argv[1:] if word != "--release"]
    release = "--release" in sys.argv
    if len(words) == 4 and words[0] == "make":
        make(*words[1:], release)
    elif len(words) in (2, 3) and words[0] == "check":
        check(*words[1:], release=release)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()

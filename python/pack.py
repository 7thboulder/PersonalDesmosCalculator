"""Packs Python with numpy and scipy into one zip for the app to carry.

    python python/pack.py TARGET OUT.zip

TARGET is x86_64-pc-windows-msvc, aarch64-apple-darwin or
x86_64-unknown-linux-gnu. It runs on any machine: Python itself comes from
python-build-standalone (a standalone build that needs nothing installed),
and numpy and scipy from their wheels on PyPI, unpacked into its
site-packages. Tests, caches and headers are left out to keep it small.
The zip holds a folder `python/`; the app unpacks it on first use.
"""

import compileall
import hashlib
import io
import os
import py_compile
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import zipfile

TAG = "20261211"
VERSION = "3.12.16"
BUILDS = {
    "x86_64-pc-windows-msvc": (
        "7e10570ab4d0c7b21560f86ddf8b2214f4192a9ec4428c57b8250adab68755cd",
        ["win_amd64"],
    ),
    "aarch64-apple-darwin": (
        "3bd0bed8be496ce15ab7cd4e6d0426a43d72c238c3e101a618f078b8204ce937",
        ["macosx_14_0_arm64", "macosx_12_0_arm64", "macosx_11_0_arm64"],
    ),
    "x86_64-unknown-linux-gnu": (
        "cd332a11067f6b347839bc5f88a350b0bc00437a1e1db7629d66e03a7d4fba56",
        ["manylinux_2_17_x86_64", "manylinux2014_x86_64"],
    ),
}
PACKAGES = ["numpy==2.2.6", "scipy==1.16.3"]

# Folders inside packages that a script never needs.
SKIP_DIRS = {"tests", "test", "__pycache__", "idle_test", "idlelib",
             "tkinter", "turtledemo", "ensurepip", "lib2to3", "pydoc_data"}


def fetch(url):
    with urllib.request.urlopen(url) as r:
        return r.read()


def main():
    target, out = sys.argv[1], sys.argv[2]
    digest, platforms = BUILDS[target]
    name = f"cpython-{VERSION}+{TAG}-{target}-install_only_stripped.tar.gz"
    url = f"https://github.com/astral-sh/python-build-standalone/releases/download/{TAG}/{name}"
    print("python:", url)
    data = fetch(url)
    if hashlib.sha256(data).hexdigest() != digest:
        sys.exit(f"{name}: checksum doesn't match")
    work = tempfile.mkdtemp()
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        tar.extractall(work, filter="data")
    root = os.path.join(work, "python")
    windows = "windows" in target
    site = (os.path.join(root, "Lib", "site-packages") if windows
            else os.path.join(root, "lib", "python3.12", "site-packages"))

    wheels = os.path.join(work, "wheels")
    args = [sys.executable, "-m", "pip", "download", "--only-binary=:all:",
            "--python-version", "3.12", "--implementation", "cp", "-d", wheels]
    for p in platforms:
        args += ["--platform", p]
    subprocess.run(args + PACKAGES, check=True)
    for w in sorted(os.listdir(wheels)):
        print("wheel:", w)
        with zipfile.ZipFile(os.path.join(wheels, w)) as z:
            z.extractall(site)

    # Smaller: no tests, caches, headers or static libraries.
    for dirpath, dirnames, filenames in os.walk(root, topdown=True):
        for d in list(dirnames):
            # numpy.testing imports from numpy._core.tests.
            if d in SKIP_DIRS and not (d == "tests" and os.sep + "numpy" in dirpath):
                shutil.rmtree(os.path.join(dirpath, d))
                dirnames.remove(d)
        for f in filenames:
            if f.endswith((".a", ".lib", ".pyc")):
                os.remove(os.path.join(dirpath, f))
    for extra in ["include", "share"]:
        shutil.rmtree(os.path.join(root, extra), ignore_errors=True)

    # Compiled ahead, so Python never compiles numpy and scipy (and the
    # standard library) from source when the app starts it: that took
    # seconds each time. Unchecked hashes, because unpacking gives every
    # file a new date, which would make dated .pyc files look stale.
    if sys.version_info[:2] != (3, 12):
        sys.exit("pack.py must run on Python 3.12 to compile for the bundle")
    compileall.compile_dir(
        root, quiet=1, workers=0,
        invalidation_mode=py_compile.PycInvalidationMode.UNCHECKED_HASH)

    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for dirpath, _, filenames in os.walk(root):
            for f in filenames:
                full = os.path.join(dirpath, f)
                arc = os.path.relpath(full, work).replace(os.sep, "/")
                info = zipfile.ZipInfo.from_file(full, arc)
                info.compress_type = zipfile.ZIP_DEFLATED
                with open(full, "rb") as fh:
                    z.writestr(info, fh.read(), compresslevel=9)
    shutil.rmtree(work)
    print(f"{out}: {os.path.getsize(out) / 1e6:.1f} MB")


if __name__ == "__main__":
    main()

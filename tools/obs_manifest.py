#!/usr/bin/env python3
"""Make crates/core/src/obs-<version>.json: which files of OBS's own release the app
downloads the first time someone shares their screen, where in the archive each one is, and
what its contents must be.

    python3 tools/obs_manifest.py OBS-Studio-33.0.3-Windows-x64.zip

Only what sharing loads is on the list. Left out on purpose:
- OBS's window, its browser, scripting and websocket plugins;
- the game capture's injection files (graphics-hook, inject-helper): windows and screens are
  captured with Windows' own Graphics Capture, and nothing is ever put into a game.

The archive's checksum is the one on OBS's release page. Changing VERSION also means checking
crates/share/src/obs.rs against the new headers.
"""
import hashlib
import json
import pathlib
import re
import struct
import subprocess
import sys
import tempfile
import zipfile

VERSION = '33.0.3'
URL = f'https://github.com/obsproject/obs-studio/releases/download/{VERSION}/OBS-Studio-{VERSION}-Windows-x64.zip'
SHA256 = '18a68c325adbda6f6082d5281021a8d1e35a6432842800618e8690b71925c107'
PLUGINS = ('win-capture', 'win-wasapi', 'obs-ffmpeg', 'obs-nvenc', 'obs-qsv11', 'obs-x264', 'obs-webrtc')
START = ['bin/64bit/' + n for n in ('obs.dll', 'libobs-d3d11.dll', 'libobs-winrt.dll', 'obs-amf-test.exe', 'obs-nvenc-test.exe', 'obs-qsv-test.exe')]
METHODS = {zipfile.ZIP_STORED: 'stored', zipfile.ZIP_DEFLATED: 'deflate'}


def imports(archive, name):
    """The DLLs a program names in its import table."""
    with tempfile.NamedTemporaryFile(suffix='.dll') as f:
        f.write(archive.read(name))
        f.flush()
        out = subprocess.run(['objdump', '-p', f.name], capture_output=True, text=True, check=True).stdout
    return {n.lower() for n in re.findall(r'DLL Name: (\S+)', out)}


def main(path):
    path = pathlib.Path(path)
    if hashlib.sha256(path.read_bytes()).hexdigest() != SHA256:
        sys.exit('That is not the archive OBS released.')
    archive = zipfile.ZipFile(path)
    bins = {n.rsplit('/', 1)[1].lower(): n for n in archive.namelist() if re.fullmatch(r'bin/64bit/[^/]+\.dll', n)}
    want, outside = [], set()
    todo = START + [f'core/{p}/{p}.dll' for p in PLUGINS]
    while todo:
        name = todo.pop()
        if name in want:
            continue
        want.append(name)
        for dll in imports(archive, name):
            if dll in bins:
                todo.append(bins[dll])
            else:
                outside.add(dll)
    want += [n for n in archive.namelist() if n.startswith('data/libobs/') and n.endswith('.effect')]
    want += [f'core/{p}/data/locale/en-US.ini' for p in PLUGINS if f'core/{p}/data/locale/en-US.ini' in archive.namelist()]
    want.append('data/obs-studio/license/gplv2.txt')
    files = []
    with open(path, 'rb') as raw:
        for name in sorted(want, key=lambda n: archive.getinfo(n).header_offset):
            info = archive.getinfo(name)
            raw.seek(info.header_offset)
            head = raw.read(30)
            assert head[:4] == b'PK\x03\x04'
            names, extra = struct.unpack('<HH', head[26:30])
            files.append({'path': name, 'offset': info.header_offset + 30 + names + extra, 'packed': info.compress_size,
                          'size': info.file_size, 'method': METHODS[info.compress_type],
                          'sha256': hashlib.sha256(archive.read(name)).hexdigest()})
    out = pathlib.Path(__file__).parents[1] / f'crates/core/src/obs-{VERSION}.json'
    out.write_text(json.dumps({'version': VERSION, 'url': URL, 'archive': path.stat().st_size, 'files': files}, indent=1) + '\n')
    print(f"{len(files)} files, {sum(f['packed'] for f in files) / 1e6:.1f} MB to download, {sum(f['size'] for f in files) / 1e6:.1f} MB on disk")
    print('From Windows itself:', ', '.join(sorted(d for d in outside if not d.startswith('api-ms-'))))


if __name__ == '__main__':
    main(sys.argv[1])

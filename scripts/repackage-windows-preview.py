#!/usr/bin/env python3
"""Rename the verified Windows preview executable without rebuilding its bytes."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import zipfile

SOURCE = 'd16a330bb674e35c4256f0002456a282ecd91e09'
ZIP_HASH = 'a44c1d1c6b920e3493e0a0f781c9cfd164e0a26d96b1aeba9bd558baa59d688c'
EXE_HASH = 'a98e4ce939993d8dad3dc0ed3e7b77195ba2c22e386528d8ce7f02db1f25f5fd'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--input', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if hashlib.sha256(args.input.read_bytes()).hexdigest() != ZIP_HASH:
        raise ValueError('Original artifact ZIP digest mismatch')
    args.output.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.input) as original:
        expected = {'ctdozlite.exe', 'BUILD_INFO.json', 'SHA256SUMS.txt', 'README.txt', 'LICENSE-MIT', 'LICENSE-APACHE'}
        if set(original.namelist()) != expected:
            raise ValueError('Unexpected original ZIP entries')
        exe = original.read('ctdozlite.exe')
        info = json.loads(original.read('BUILD_INFO.json'))
        if info['source_commit'] != SOURCE or info['sha256'] != EXE_HASH or hashlib.sha256(exe).hexdigest() != EXE_HASH:
            raise ValueError('Executable/source mismatch')
        info['executable_name'] = 'zalite.exe'
        info['packaging_revision'] = 2
        info_bytes = (json.dumps(info, ensure_ascii=False, indent=2, sort_keys=True) + '\n').encode()
        replacements = {
            'BUILD_INFO.json': info_bytes,
            'SHA256SUMS.txt': (EXE_HASH + '  zalite.exe\n').encode(),
            'README.txt': original.read('README.txt').replace(b'ctdozlite.exe', b'zalite.exe'),
        }
        target = args.output / 'Zalite-Windows-x64.zip'
        with zipfile.ZipFile(target, 'w') as renamed:
            for entry in original.infolist():
                new_entry = copy.copy(entry)
                if entry.filename == 'ctdozlite.exe':
                    new_entry.filename = 'zalite.exe'
                renamed.writestr(new_entry, replacements.get(entry.filename, original.read(entry.filename)))
    (args.output / 'zalite.exe').write_bytes(exe)
    (args.output / 'BUILD_INFO.json').write_bytes(info_bytes)
    sums = ''.join(hashlib.sha256((args.output / n).read_bytes()).hexdigest() + '  ' + n + '\n' for n in ['zalite.exe', 'Zalite-Windows-x64.zip'])
    (args.output / 'SHA256SUMS.txt').write_text(sums)
    with zipfile.ZipFile(target) as check:
        if 'ctdozlite.exe' in check.namelist() or check.read('zalite.exe') != exe:
            raise ValueError('Renamed ZIP validation failed')
    print(sums, end='')


if __name__ == '__main__':
    main()

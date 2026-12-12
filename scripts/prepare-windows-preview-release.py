"""Verify an Actions Windows package before uploading its unchanged ZIP to a draft."""
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import zipfile


def require(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    commit = os.environ['SOURCE_COMMIT']
    run_id = os.environ['BUILD_RUN_ID']
    artifact_id = int(os.environ['ARTIFACT_ID'])
    tag = os.environ['RELEASE_TAG']
    require(re.fullmatch(r'[0-9a-f]{40}', commit), 'Invalid source commit')
    require(re.fullmatch(r'v\d+\.\d+\.\d+-windows-preview\.\d+', tag), 'Preview tag required')
    run = json.loads(Path('build-run.json').read_text())
    artifacts = json.loads(Path('build-artifacts.json').read_text())['artifacts']
    release = json.loads(Path('release.json').read_text())
    require(run['head_sha'] == commit and str(run['id']) == run_id, 'Wrong build source')
    require(run['path'] == '.github/workflows/windows-preview.yml', 'Wrong workflow')
    require(run['status'] == 'completed' and run['conclusion'] == 'success', 'Build not successful')
    artifact = next(a for a in artifacts if a['id'] == artifact_id)
    require(artifact['name'] == 'Zalite-Windows-x64' and not artifact['expired'], 'Wrong artifact')
    require(release['tag_name'] == tag and release['target_commitish'] == commit, 'Wrong release source')
    require(release['draft'] and release['prerelease'] and not release['assets'], 'Empty preview draft required')
    archive = Path('preview.zip').read_bytes()
    digest = hashlib.sha256(archive).hexdigest()
    require(artifact['digest'] == 'sha256:' + digest, 'Artifact digest mismatch')
    require(len(archive) < 64 * 1024 * 1024, 'Archive too large')
    output = Path('release-files')
    output.mkdir(exist_ok=False)
    with zipfile.ZipFile('preview.zip') as z:
        expected = {'zalite.exe', 'BUILD_INFO.json', 'SHA256SUMS.txt', 'README.txt', 'LICENSE-MIT', 'LICENSE-APACHE'}
        require(len(z.infolist()) == len(expected) and set(z.namelist()) == expected, 'Unexpected archive entries')
        require(sum(i.file_size for i in z.infolist()) < 128 * 1024 * 1024, 'Expanded package too large')
        info = json.loads(z.read('BUILD_INFO.json'))
        require(info['source_commit'] == commit and info['target'] == 'x86_64-pc-windows-msvc', 'Wrong package source/target')
        require(info['executable_name'] == 'zalite.exe' and info['library_tests'] == 'passed', 'Invalid package status')
        require(info['performance_acceptance'] == 'pending' and info['real_account_test'] == 'not performed', 'Unexpected acceptance status')
        require(info['signed'] is False and info['lifecycle_probe'] in {'success', 'failure'}, 'Unexpected probe/signing status')
        exe = z.read('zalite.exe')
        exe_hash = hashlib.sha256(exe).hexdigest()
        require(exe_hash == info['sha256'], 'EXE hash mismatch')
        require(z.read('SHA256SUMS.txt').decode('utf-8-sig').strip() == exe_hash + '  zalite.exe', 'Checksum file mismatch')
        require(exe[:2] == b'MZ', 'Not a Windows executable')
        pe = struct.unpack_from('<I', exe, 0x3c)[0]
        require(exe[pe:pe+4] == b'PE\0\0' and struct.unpack_from('<H', exe, pe+4)[0] == 0x8664, 'Not AMD64 PE')
        for name in expected:
            (output / name).write_bytes(z.read(name))
    (output / 'Zalite-Windows-x64.zip').write_bytes(archive)
    print(json.dumps({'source': commit, 'zip_sha256': digest, 'exe_sha256': exe_hash, 'lifecycle_probe': info['lifecycle_probe']}))


if __name__ == '__main__':
    main()

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request


ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / '.cache/sg'
REVISION = '8a4b6b5f656f1f7121ad5060454b34cdaa5ef54d'
ARCHIVE_SHA256 = '10e9c0b7a5a3b1b5fa73a47c360f76f57c0abffa1b3ceebf45f57cf0702ca868'
NSH_VERSION = 'nsh 0.11.0 (02c8f4f)'


def public_layer(project):
    archive = CACHE / f'{REVISION}.tar.gz'
    if not archive.exists():
        url = f'https://codeload.github.com/jixoai/nsh-solid-glass/tar.gz/{REVISION}'
        urllib.request.urlretrieve(url, archive)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != ARCHIVE_SHA256:
        raise SystemExit(f'Solid Glass sg-v2.4.2 checksum mismatch: {archive}')
    with tarfile.open(archive) as source:
        prefix = f'nsh-solid-glass-{REVISION}/'
        for member in source:
            name = member.name.removeprefix(prefix)
            if not member.isfile() or '.test.' in name or '.fixture.' in name:
                continue
            if name.startswith('src/sg/') or name == 'theme/solid-glass.json':
                dest = project / name
                dest.parent.mkdir(exist_ok=True, parents=True)
                dest.write_bytes(source.extractfile(member).read())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='fail instead of updating stale assets')
    args = parser.parse_args()
    cli = shutil.which(os.environ.get('NSH', 'nsh'))
    if not cli or subprocess.check_output([cli, '--version'], text=True).strip() != NSH_VERSION:
        raise SystemExit(f'Set NSH to the path of {NSH_VERSION}')
    cli = str(Path(cli).resolve())
    CACHE.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=CACHE) as work:
        project = Path(work) / 'chrome'
        shutil.copytree(ROOT / 'src/ui/glass', project)
        public_layer(project)
        for command in (['check'], ['test'], ['build', '--release', '-o', 'out']):
            subprocess.run([cli, *command], cwd=project, check=True)
        assets = ROOT / 'assets/solid-glass'
        bundle = (project / 'out/bundle.js').read_bytes()
        destination = assets / 'chrome.js'
        if args.check:
            if not destination.exists() or destination.read_bytes() != bundle:
                raise SystemExit(f'Stale {destination}: run scripts/build-chrome.py')
        else:
            assets.mkdir(exist_ok=True)
            destination.write_bytes(bundle)


if __name__ == '__main__':
    main()

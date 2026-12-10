"""Package an already-tested release build. Requires Python 3.11+.

Windows: Inno Setup 6 on PATH (or its default installation directory).
macOS: Xcode command-line tools. Linux: standard tar.gz archive.
All outputs go to release/; no Electron or network downloads are used.
"""
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

NATIVE = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((NATIVE / 'Cargo.toml').read_text())['package']['version']
OUTPUT = NATIVE.parent / 'release'


def run(*args):
    subprocess.run([str(arg) for arg in args], check=True)


def main():
    OUTPUT.mkdir(exist_ok=True)
    system = platform.system()
    arch = 'arm64' if platform.machine().lower() in ('arm64', 'aarch64') else 'x64'
    binary = NATIVE / 'target/release' / ('swaralaya.exe' if system == 'Windows' else 'swaralaya')
    if not binary.is_file() or not (NATIVE / 'assets/Metronome.aac').is_file():
        raise SystemExit('Build native/ with cargo build --release first; audio assets must be present.')
    if system == 'Windows':
        candidates = [
            Path(os.environ.get('LOCALAPPDATA', '')) / 'Programs/Inno Setup 6/ISCC.exe',
            Path(os.environ.get('ProgramFiles(x86)', 'C:/Program Files (x86)')) / 'Inno Setup 6/ISCC.exe',
        ]
        compiler = os.environ.get('ISCC') or shutil.which('ISCC') or next((str(p) for p in candidates if p.is_file()), None)
        if compiler is None:
            raise SystemExit('Install Inno Setup 6, add ISCC to PATH, or set ISCC to its full executable path.')
        run(compiler, f'/DAppVersion={VERSION}', NATIVE / 'packaging/windows.iss')
        return
    with tempfile.TemporaryDirectory(prefix='swaralaya-package-') as temp:
        stage = Path(temp)
        if system == 'Darwin':
            app = stage / 'Swaralaya.app'
            macos = app / 'Contents/MacOS'
            resources = app / 'Contents/Resources'
            macos.mkdir(parents=True)
            resources.mkdir(parents=True)
            shutil.copy2(binary, macos / 'swaralaya')
            shutil.copytree(NATIVE / 'assets', resources / 'assets')
            for license in (NATIVE / 'fonts').glob('OFL*.txt'):
                shutil.copy2(license, resources / license.name)
            iconset = stage / 'Swaralaya.iconset'
            iconset.mkdir()
            for size in (16, 32, 128, 256, 512):
                for scale in (1, 2):
                    name = f'icon_{size}x{size}' + ('@2x' if scale == 2 else '') + '.png'
                    run('sips', '-z', size * scale, size * scale, NATIVE / 'icons/icon.png', '--out', iconset / name)
            run('iconutil', '-c', 'icns', iconset, '-o', resources / 'Swaralaya.icns')
            info = dict(CFBundleName='Swaralaya', CFBundleDisplayName='Swaralaya',
                        CFBundleIdentifier='in.swaralaya.native', CFBundleExecutable='swaralaya',
                        CFBundlePackageType='APPL', CFBundleShortVersionString=VERSION,
                        CFBundleVersion=VERSION, CFBundleIconFile='Swaralaya.icns',
                        NSHighResolutionCapable=True,
                        NSMicrophoneUsageDescription='Swaralaya uses the microphone for tuning and recording your riyaz.')
            (app / 'Contents/Info.plist').write_bytes(plistlib.dumps(info))
            run('codesign', '--force', '--deep', '--sign', '-', app)
            shutil.rmtree(iconset)
            (stage / 'Applications').symlink_to('/Applications')
            run('hdiutil', 'create', '-ov', '-volname', 'Swaralaya', '-srcfolder', stage,
                '-format', 'UDZO', OUTPUT / f'Swaralaya-{VERSION}-macos-{arch}.dmg')
        elif system == 'Linux':
            bundle = stage / 'Swaralaya'
            bundle.mkdir()
            shutil.copy2(binary, bundle / 'swaralaya')
            shutil.copytree(NATIVE / 'assets', bundle / 'assets')
            shutil.copy2(NATIVE / 'icons/icon.png', bundle / 'icon.png')
            for license in (NATIVE / 'fonts').glob('OFL*.txt'):
                shutil.copy2(license, bundle / license.name)
            with tarfile.open(OUTPUT / f'Swaralaya-{VERSION}-linux-{arch}.tar.gz', 'w:gz') as archive:
                archive.add(bundle, arcname='Swaralaya')
        else:
            raise SystemExit(f'Unsupported platform: {system}')


if __name__ == '__main__':
    main()

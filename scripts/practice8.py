"""Assemble the 0.8 offline practice pack from freshly generated synthetic examples."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from tempfile import TemporaryDirectory
import subprocess

root = Path(__file__).resolve().parents[1]
dist = root / 'dist'
dist.mkdir(exist_ok=True)
docs = root / 'docs'
practice = dist / 'Stitch-Design-Practice-zh-TW.zip'
project_names = ['01 雙緞帶.stitch', '02 重排後的緞帶.stitch', '03 四色走線.stitch',
                 '04 山海字樣.stitch', '山海.stitchfont']
sample_names = ['05 雙緞帶模擬縮圖.PFD', 'Pairs.csv', 'BANDS08.DST']

subprocess.run(['cargo', 'build', '--locked', '--release', '--example', 'studio8'],
               cwd=root, check=True)
with TemporaryDirectory(dir=root / 'target') as scratch:
    app = root / 'target/release/examples/studio8'
    if not app.is_file():
        app = app.with_suffix('.exe')
    subprocess.run([app], cwd=scratch, check=True)
    source = Path(scratch) / 'work/Studio08'
    with ZipFile(practice, 'w', ZIP_DEFLATED) as z:
        for f in project_names:
            z.write(source / f, f)
        for f in sample_names:
            z.write(source / f, '05 舊檔配對/' + f)
        z.write(docs / '08-guide.html', '00 先看操作說明.html')
        z.write(docs / '功能清單.html', '功能清單.html')
        for key in ('SIZE', 'COL', 'BRAND', 'SAM'):
            f = '08-' + key + '.png'
            z.write(docs / f, f)
        z.write(root / 'licenses/OFL.txt', 'OFL.txt')
        z.write(root / 'LICENSE', 'LICENSE')
    with ZipFile(practice) as z:
        assert z.testzip() is None and len(z.namelist()) == 16
        for f in project_names:
            assert z.read(f) == (source / f).read_bytes()
        for f in sample_names:
            assert z.read('05 舊檔配對/' + f) == (source / f).read_bytes()
print(practice)

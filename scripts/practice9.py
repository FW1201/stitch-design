"""Assemble the 0.9 offline practice pack from freshly generated synthetic examples."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from tempfile import TemporaryDirectory
import subprocess

root = Path(__file__).resolve().parents[1]
dist = root / 'dist'
dist.mkdir(exist_ok=True)
docs = root / 'docs'
practice = dist / 'Stitch-Design-Practice-zh-TW.zip'
project_names = ['01 往返填繡.stitch', '02 錯針重排.stitch', '03 閉合名牌.stitch',
                 '04 貼布三段.stitch', '05 三色山線.stitch', '名牌裁片.svg', 'Needles.csv']
sample_names = ['示範縮圖.PFD', 'EDGE.DST', 'PEAKS.DST', 'GRID.DST']

subprocess.run(['cargo', 'build', '--locked', '--release', '--example', 'studio9'],
               cwd=root, check=True)
with TemporaryDirectory(dir=root / 'target') as scratch:
    app = root / 'target/release/examples/studio9'
    if not app.is_file():
        app = app.with_suffix('.exe')
    subprocess.run([app], cwd=scratch, check=True)
    source = Path(scratch) / 'work/Studio09'
    with ZipFile(practice, 'w', ZIP_DEFLATED) as z:
        for f in project_names:
            z.write(source / f, f)
        for f in sample_names:
            z.write(source / f, '圖形核對/' + f)
        z.write(docs / '09-guide.html', '00 先看操作說明.html')
        z.write(docs / '功能清單.html', '功能清單.html')
        for key in ('PIVOT9', 'FILL9', 'MATCH9', 'RACK9','PATCH9'):
            f = '09-' + key + '.png'
            z.write(docs / f, f)
        z.write(root / 'licenses/OFL.txt', 'OFL.txt')
        z.write(root / 'LICENSE', 'LICENSE')
    with ZipFile(practice) as z:
        assert z.testzip() is None and len(z.namelist()) == 20
        for f in project_names:
            assert z.read(f) == (source / f).read_bytes()
        for f in sample_names:
            assert z.read('圖形核對/' + f) == (source / f).read_bytes()
print(practice)

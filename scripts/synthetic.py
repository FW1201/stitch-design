# Test fixtures for the public zigzag-core stitch reader. No font assets used.
import struct,bz2,zlib,base64
def u(n):return struct.pack("<I",n)
def e(n,v):return u(len(n)+1)+n+b'\0'+u(len(v))+v
def glyph(ch,i,h):
 xy=[(-60,-100),(0,h),(0,-h),(120,0),(0,h)]
 n=len(xy)
 return u(2)+u(2)+u(n)+bytes(4*n)+u(2)+bytes(4*(n-1))+b''.join(struct.pack('<h',v) for axis in zip(*xy) for v in axis)+b'IDMDTL'+u(1)+e(b'Expanded',b'')+bytes(66)+struct.pack('<i',-100*65536)+b'treeitem\0'+e(b'index',u(i))+b'\t\t\tg\t\0'+e(b'key',ch)
b=u(2)+glyph(b'H',0,200)+glyph(b'h',1,120)
font=b'BX001BRITONLEAPDIG003\0'+u(len(b))+bz2.compress(b)[4:]
def chunk(k,v):return struct.pack('>I',len(v))+k+v+struct.pack('>I',zlib.crc32(k+v))
png=base64.b64encode(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>2I5B',2,2,8,2,0,0,0))+chunk(b'IDAT',zlib.compress((b'\0'+b'\xaa\x22\x11'*2)*2))+chunk(b'IEND',b'')).decode()
from pathlib import Path
path=Path("tests/fixtures")
path.mkdir(exist_ok=True)
(path/"synthetic.bx").write_bytes(font)
(path/"embedded.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><image width="80" height="80" href="data:image/png;base64,{png}"/></svg>',encoding="utf8")

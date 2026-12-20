"""Read-only regression. Only anonymous totals go to stdout."""
import hashlib
import json
from pathlib import Path
from subprocess import run
import sys

def decode(buf):
    assert buf[-3:] == bytes.fromhex('0000f3')
    assert len(buf[512:]) % 3 == 0
    x = y = 0
    result = []
    for i in range(512,len(buf)-3,3):
        a,b,c = buf[i:i+3]
        def d(n,hi,lo):
            return ((n>>hi)&1)-((n>>lo)&1)
        x += d(a,0,1)+3*d(b,0,1)+9*d(a,2,3)+27*d(b,2,3)+81*d(c,2,3)
        y += d(a,7,6)+3*d(b,7,6)+9*d(a,5,4)+27*d(b,5,4)+81*d(c,5,4)
        result.append(dict(x=x,y=y,op={3:"Sew",131:"Jump",195:"Color"}[c&195]))
    return result

def audit(folder):
    files=[p for p in folder.rglob("*") if p.is_file() and p.name.lower().endswith(".dst")]
    totals=dict(files=len(files),stitches=0,jumps=0,changes=0,four_zero_groups=0,
                exact_bounds=0,near_bounds=0,review_bounds=0)
    unique=set()
    for path in files:
        data=path.read_bytes()
        unique.add(hashlib.sha256(data).digest())
        parsed=run([sys.argv[2]],input=data,stdout=-1,check=True)
        rec=json.loads(parsed.stdout)
        pts=decode(data)
        assert rec['points']==pts
        assert (pts[-1]['x'],pts[-1]['y'])==(0,0)
        diff=max(abs(x-y) for x,y in zip(rec['bounds'],rec['reported'][2:]))
        totals['exact_bounds' if not diff else 'near_bounds' if diff==1 else 'review_bounds']+=1
        for op,k in [('Sew','stitches'),('Jump','jumps'),('Color','changes')]:
            totals[k]+=sum(p['op']==op for p in pts)
        totals['four_zero_groups']+=rec['groups']
        assert data == path.read_bytes()
    print(json.dumps(dict(**totals,unique=len(unique)),indent=2))
    assert len(unique)==len(files)>0

if __name__=='__main__':
    audit(Path(sys.argv[1]))


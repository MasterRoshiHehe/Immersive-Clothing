import sys; sys.path.insert(0,'/tmp/rg')
from real import *
PT=E.part
for f in sorted(glob.glob('/tmp/work/tops/*.zdd')+glob.glob('/tmp/work/bottoms/*.zdd')):
    try:
        m=loadall(f); n=len(m['p']); t=len(m['faces'])
        if n in (2867,4683,1249,5220,3345) or 'tshirtcrop_fr1_010' in f: print(os.path.basename(f),n,t)
    except Exception as e: pass

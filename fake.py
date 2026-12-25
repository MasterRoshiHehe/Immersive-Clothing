"""A person for the fake game: skeleton as made, poses from clip reports, and the skin as a clothing file.
argv: out-dir, poses between, reports..."""
import sys; A=sys.argv[1:]
src=open('/tmp/ogcw/path.py').read()
head=src[src.index('def ups'):src.index('rep,out,K')]
sys.path.insert(0,'/tmp/rg'); exec(head)
from real import *
from scipy.spatial.transform import Rotation as Ro, Slerp
out,K,reps=A[0],int(A[1]),A[2:]; os.makedirs(out,exist_ok=True); UP=ups(); PT=E.part
I4=np.linalg.inv(C4); G={n:I4@rest[n]@C4 for n in S2.names}
def dec(M):
    s=np.linalg.norm(M[:3,:3],axis=0).copy()
    if np.linalg.det(M[:3,:3])<0: s[2]*=-1
    return Ro.from_matrix(M[:3,:3]/s).as_quat(),M[:3,3],s
def pose(rep):
    b,O=dumpG(rep); P=b['pose']
    for n in S2.names:
        if n in O or n not in rest: continue
        q=UP.get(n)
        while q is not None and q not in P: q=UP.get(q)
        if q is not None: O[n]=O[q]@np.linalg.inv(G[q])@G[n]   # game axes on both sides
    return O
Os=[pose(r) for r in reps]
# bones the person has: the skeleton of the body, then the clothing bones of the reports
names=[]; 
def add(n):
    if n in names or n not in G: return
    if UP.get(n) in G: add(UP[n])
    names.append(n)
for n in S2.names: add(n)
own=len(names); extra=[n for n in Os[0] if n not in G and all(n in o for o in Os)]; every=names+extra
par=[names.index(UP[n]) if UP.get(n) in names else -1 for n in names]
h=lambda n: PT.bone_hash(n.lower().replace('0x','') if n.startswith('0x') else n)
rec=b''
for n,p in zip(names,par):
    q,t,s=dec(np.linalg.inv(G[names[p]])@G[n] if p>=0 else G[n]); rec+=np.array([*q,*t],'<f4').tobytes()+struct.pack('<I',h(n))+np.array([*s,0],'<f4').tobytes()+bytes(32)
mats=b''.join(np.r_[np.c_[G[n][:3,:3].T,[0,0,0]].ravel(),G[n][:3,3],0].astype('<f4').tobytes() for n in names)
def slots(O):
    r=b''
    for n in every:
        q,t,s=dec(O[n]) if n in O else dec(np.eye(4)); r+=np.array([*q,*t,0,*s,0],'<f4').tobytes()
    return r
seq=[]
for i in range(len(Os)):
    a,b=Os[i],Os[(i+1)%len(Os)]; m=[n for n in every if n in a and n in b]; Da={n:dec(a[n]) for n in m}; Db={n:dec(b[n]) for n in m}
    for k in range(K):
        u=(1-np.cos(np.pi*k/K))/2; o={}
        for n in m:
            (q0,t0,s0),(q1,t1,s1)=Da[n],Db[n]; M=np.eye(4); M[:3,:3]=Slerp([0,1],Ro.from_quat([q0,q1]))(u).as_matrix()*(s0+(s1-s0)*u); M[:3,3]=t0+(t1-t0)*u; o[n]=M
        seq.append(slots(o))
open(out+'/person.bin','wb').write(struct.pack('<4I',own,len(every),len(seq),0)+rec+np.array(par,'<i2').tobytes()+np.array([h(n) for n in every],'<u4').tobytes()+mats+b''.join(seq))
print('own bones',own,'with clothing bones',len(every),'poses',len(seq))
# the skin as a clothing file
f=A and '/tmp/work/tops/tanktopcasual_fr1_000_regular_cc_un_non_full.zdd'
def ok(f):
    b=open(f,'rb').read(); r=PT.Resource(b,L.V[os.path.basename(f)]); g=PT.geometries(r)
    return all(r.u16(m+0x36)==1 for _,m,_ in g) and {16,17,20,21}<={s for s,*_ in g[0][2].slots} and not PT.simulated(b,L.V[os.path.basename(f)]) and len(r.drawables())==1
P=S2.X; N=np.asarray(S2.N); F=np.asarray(S2.F).reshape(-1,3); game=lambda v: np.stack([v[:,0],-v[:,2],v[:,1]],1)
o=np.argsort(-S2.W,1); W=np.take_along_axis(S2.W,o,1); J_=np.take_along_axis(S2.J,o,1)
M=PT.Mesh(game(P),game(N),np.zeros((len(P),2)),J_,W/W.sum(1,keepdims=True),list(S2.names),F).compact()
for f in sorted(glob.glob('/tmp/work/tops/*.zdd')+glob.glob('/tmp/work/bottoms/*.zdd'),key=os.path.getsize)[::-1]:
    if not ok(f): continue
    try: v,ph=PT.write(open(f,'rb').read(),L.V[os.path.basename(f)],M)
    except Exception as e: print(os.path.basename(f),e); continue
    open(out+'/body.zdd','wb').write(v+ph); r=PT.Resource(v+ph,len(v)); print('body from',os.path.basename(f),len(v),r.drawables()[0]); open(out+'/args.txt','w').write(f"{out}/body.zdd {len(v)} {r.drawables()[0]}\n"); break
# what the offline rebuild says for the first pose, to compare with
for g in ('jacketdenim_fr1_007_regular_o_hl_long_full','tshirtcrop_fr1_010_regular_cc_un_short_full'):
    m=loadall(f'/tmp/work/tops/{g}.zdd'); posed(m,Os[0]).astype('<f4').tofile(f'{out}/{g}.pts')
skinreal(Os[0]).astype('<f4').tofile(out+'/skin.pts')

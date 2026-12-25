"""Like export.py, but the way from the made pose to the real one in steps. argv: report, out, steps, garments"""
import sys; sys.path.insert(0,'/tmp/rg')
def ups():
    import json as J,struct as st
    d=open('/tmp/work/body.glb','rb').read(); n=st.unpack_from('<I',d,12)[0]; N=J.loads(d[20:20+n])['nodes']
    return {N[c].get('name'):p.get('name') for p in N for c in p.get('children',[])}
rep,out,K,gs_=sys.argv[1],sys.argv[2],int(sys.argv[3]),sys.argv[4:]
from real import *
from scipy.spatial.transform import Rotation as Ro, Slerp
b,O=dumpG(rep); P=b['pose']
# the report leaves out hands and forearms: they follow the next bone up that it has
UP=ups(); filled=0
for n in S2.names:
    if n in O or n not in rest: continue
    q=UP.get(n)
    while q is not None and q not in P: q=UP.get(q)
    if q is not None: O[n]=O[q]@np.linalg.inv(rest[q]@C4)@rest[n]@C4; filled+=1
print('bones filled in',filled)
def rest0(m):
    r={}
    for n in O:
        if n in m['rec'] and m['rec'][n][2] in rest and n not in rest:
            t,q,p=m['rec'][n]; M0=np.eye(4); M0[:3,:3]=qm(q); M0[:3,3]=t; r[n]=rest[p]@C4@M0
        elif n in rest: r[n]=rest[n]@C4
    return r
ms=[loadall(g) for g in gs_]; R0={}
for m in ms: R0.update(rest0(m))
# the figure stands elsewhere in the game's frame: take the hips' own move out of the start
A=O['SKEL_Pelvis']@np.linalg.inv(R0['SKEL_Pelvis']) if 'SKEL_Pelvis' in O and 'SKEL_Pelvis' in R0 else np.eye(4)
print('hips turn deg',np.degrees(np.arccos(np.clip((np.trace(A[:3,:3])-1)/2,-1,1))).round(1),'move',A[:3,3].round(3))
def split(M): s=np.linalg.norm(M[:3,:3],axis=0); R=M[:3,:3]/np.maximum(s,1e-9); 
def dec(M):
    s=np.linalg.norm(M[:3,:3],axis=0)
    if np.linalg.det(M[:3,:3])<0: s=s*np.array([1,1,-1])
    return M[:3,3],Ro.from_matrix(M[:3,:3]/s).as_quat(),s
D={}
for n in O:
    if n in R0: D[n]=(dec(A@R0[n]),dec(O[n]))
def at(u):
    o={}
    for n,((t0,q0,s0),(t1,q1,s1)) in D.items():
        M=np.eye(4); M[:3,:3]=Slerp([0,1],Ro.from_quat([q0,q1]))(u).as_matrix()*(s0+(s1-s0)*u); M[:3,3]=t0+(t1-t0)*u; o[n]=M
    return o
TA=lambda p: p@A[:3,:3].T+A[:3,3]
W=lambda f,a,t: f.write(np.asarray(a,dtype=t).tobytes())
def weld(p,F):
    u,first,ix=np.unique(np.round(p/2e-5).astype(np.int64),axis=0,return_index=True,return_inverse=True); ix=ix.ravel(); G=ix[F]
    return first,G[(G[:,0]!=G[:,1])&(G[:,1]!=G[:,2])&(G[:,0]!=G[:,2])]
fi,sF=weld(S2.X,np.asarray(S2.F).reshape(-1,3)); sk=cKDTree(S2.X[fi]); L_=[at(k/K) for k in range(1,K+1)]
with open(out,'wb') as f:
    W(f,[len(fi),len(sF),len(gs_),K],'<u4'); W(f,TA(S2.X[fi]),'<f4'); W(f,sF,'<u4')
    for o in L_: W(f,skinreal(o)[fi],'<f4')
    for m in ms:
        f2,F=weld(m['p'],m['faces']); p=m['p'][f2]; c=p[F].mean(1); n=np.cross(p[F[:,1]]-p[F[:,0]],p[F[:,2]]-p[F[:,0]]); _,k=sk.query(c); s=np.sign((n*S2.N[fi][k]).sum(1)); s[s==0]=1
        W(f,[len(p),len(F)],'<u4'); W(f,TA(p),'<f4'); W(f,F,'<u4'); W(f,s,'<f4')
        T=[posed(m,o)[f2] for o in L_]
        for t in T: W(f,t,'<f4')
        e=posed(m,O)[f2]; print(len(p),len(F),'end differs',np.abs(T[-1]-e).max().round(5),'first step mm',(np.linalg.norm(T[0]-TA(p),axis=1).max()*1e3).round(1),'largest step mm',(max(np.linalg.norm(b-a,axis=1).max() for a,b in zip(T,T[1:]))*1e3).round(1))

"""Generates the interface sounds. Every sound is the same glass, computed from scratch: no samples, no licences.

Usage: python3 design/tools/sounds.py design/prototype/s
"""
import math,random,struct,wave,sys
R=44100
def cam(f,d,g=1,t0=0):
    return [(t0,f*r,d*k,g*a) for r,k,a in((1,1,1),(2.32,.5,.28),(4.25,.25,.09))]
def yap(ad,sure,not_,db,dokun=.25,firca=0):
    n=int(R*sure);x=[0.]*n;rn=random.Random(7)
    for t0,f,d,g in not_:
        for i in range(int(t0*R),n):
            t=i/R-t0;x[i]+=g*min(1,t/.002)*math.exp(-t/d)*math.sin(2*math.pi*f*t)
    for i in range(n):
        t=i/R;x[i]+=dokun*min(1,t/.001)*math.exp(-t/.007)*math.sin(2*math.pi*240*t)
    if firca:
        y=z=0
        for i in range(n):
            t=i/R;k=.22*math.exp(-t/.05)+.02;y+=k*(rn.uniform(-1,1)-y);z+=k*(y-z);x[i]+=firca*z*math.sin(math.pi*min(1,t/sure))
    for i in range(n): x[i]*=min(1,(n-i)/(R*.012))
    p=max(map(abs,x));a=10**(db/20)/p
    w=wave.open(f'{sys.argv[1]}/{ad}.wav','wb');w.setnchannels(1);w.setsampwidth(2);w.setframerate(R)
    w.writeframes(b''.join(struct.pack('<h',round(v*a*32767)) for v in x));w.close()
yap('tik',.07,cam(1175,.012),-21,.5)
yap('sec',.09,cam(1568,.018),-20,.35)
yap('ac',.2,cam(1175,.028,.8)+cam(1568,.04,1,.045),-20)
yap('kapa',.18,cam(1568,.024,.8)+cam(1175,.035,1,.045),-21)
yap('basla',.34,cam(784,.06)+cam(1175,.08,1,.09),-15)
yap('dur',.32,cam(1175,.05)+cam(784,.08,1,.08),-15)
yap('bitti',.42,cam(1175,.06,.8)+cam(1568,.07,.8,.07)+cam(1976,.1,1,.14),-17,.15)
yap('at',.17,cam(392,.02,.25),-19,.4,3)
yap('carp',.2,cam(2093,.045)+cam(2790,.03,.4),-15,.3)

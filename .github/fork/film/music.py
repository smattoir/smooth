# All of it is made here from sines and noise, so nobody has rights to it.
import numpy as np, soundfile as sf
from scipy.signal import butter,sosfilt,fftconvolve
R=48000;D=38;N=R*D;rng=np.random.default_rng(3)
def buf():return np.zeros((N,2))
def add(b,x,t,g=1,p=0):
    i=int(t*R)
    if i>=N or i<0:return
    x=x[:N-i];b[i:i+len(x),0]+=x*g*np.sqrt((1-p)/2);b[i:i+len(x),1]+=x*g*np.sqrt((1+p)/2)
def T(d):return np.arange(int(d*R))/R
def flt(x,k,f,o=2):return sosfilt(butter(o,f,k,fs=R,output='sos'),x,axis=0)
f=lambda m:440*2**((m-69)/12)
CH=[[53,60,64,67,72],[57,60,64,67,76],[48,60,64,67,71],[55,59,62,69,74]]
def pad(m,d):
    t=T(d);x=sum(np.sin(2*np.pi*f(m)*k*c*t+rng.random()*6)/k**1.7 for k in range(1,8) for c in(.9965,1.0035));return x*np.minimum(1,t/.35)*np.minimum(1,(d-t)/.5)
def pluck(m,d=.9):
    t=T(d);w=2*np.pi*f(m)*t;return (np.sin(w+2.4*np.exp(-t*14)*np.sin(2*w))+.25*np.sin(2*w))*np.exp(-t*5.5)*np.minimum(1,t/.003)
def bass(m,d):
    t=T(d);w=2*np.pi*f(m)*t;return np.tanh(1.5*(np.sin(w)+.35*np.sin(2*w)))*np.minimum(1,t/.006)*np.minimum(1,(d-t)/.04)
def kick():
    t=T(.36);return np.sin(2*np.pi*(48*t+ 5.2*(1-np.exp(-t*32))))*np.exp(-t*9)
def noise(d,lo,hi,dec):
    t=T(d);return flt(rng.normal(size=len(t)),'band',[lo,hi])*np.exp(-t*dec)
def whoosh(d,lo=300,hi=5000):
    t=T(d);u=t/d;x=rng.normal(size=len(t));a=flt(x,'band',[lo,1200]);b=flt(x,'band',[1200,hi]);e=np.sin(np.pi*u**.7)**2;return (a*(1-u)+b*u)*e
def pop(m):
    t=T(.22);return np.sin(2*np.pi*(f(m)*t+3*(1-np.exp(-t*60))))*np.exp(-t*22)
def click():return noise(.03,1500,9000,220)*.9
pads,arp,low,dr,fx=buf(),buf(),buf(),buf(),buf()
for bar in range(18):
    c=CH[bar%4];t=bar*2
    for i,m in enumerate(c):add(pads,pad(m,2.5),t,.05,(i-2)*.3)
    if bar>=1:
        pat=[0,2,4,3,1,4,2,3] if bar<16 else [0,2,4,3]
        for k in range(len(pat)*2 if bar<16 else 4):
            if bar<4 and k%2:continue
            step=.125 if bar<16 else .5
            m=c[pat[k%len(pat)]]+12+(12 if k%8==6 else 0);add(arp,pluck(m),t+k*step,.13*(1 if k%4==0 else .7),np.sin(k*1.9)*.6)
    if 2<=bar<16:
        for s,d in[(0,.4),(.75,.2),(1,.35),(1.5,.4)]:add(low,bass(c[0]-12,d),t+s,.26)
    if (4<=bar<7) or 9<=bar<16:
        for k in range(4):add(dr,kick(),t+k*.5,.75);add(dr,noise(.09,6000,15000,45),t+k*.5+.25,.16,.2)
        for k in(1,3):add(dr,noise(.22,900,8000,20),t+k*.5,.22,-.05)
        for k in range(16):add(dr,noise(.03,8000,16000,120),t+k*.125,.05,.4*(-1)**k)
    elif bar in(2,3,7,8):
        add(dr,kick(),t,.7);add(dr,kick(),t+1,.5)
for m in CH[2]:add(pads,pad(m,4),34,.06);add(arp,pluck(m+12,3),36,.09)
# the duck of the kick, and the wheel of the film
g=np.ones(N);tt=np.arange(N)/R
for k in range(16,64):
    if k*.5<14 or k*.5>=18:g*=1-.42*np.exp(-np.maximum(tt-k*.5,0)*9)*(tt>=k*.5)
o=lambda a,d:1-(1-np.clip((tt-a)/d,0,1))**4
v=np.full(N,80.)
for i in range(7):v-=10*o(20+i*.2,.16);add(fx,click(),20+i*.2,.3)
for i in range(5):v+=10*o(22.3+i*.13,.13);add(fx,click(),22.3+i*.13,.3)
vol=np.clip(v/80,0,1)[:,None]**1.4;vol=np.where((tt>=20)[:,None]&(tt<24)[:,None],vol,1);w=np.where(tt<24,0,1)[:,None]
s=np.clip((tt-23.6)/.4,0,1)[:,None];vol=np.where(w==1,1,vol*(1-s)+s)
lead=arp+pads*.6;rest=pads*.4
ir=rng.normal(size=(int(R*2.2),2))*np.exp(-np.arange(int(R*2.2))/R*3)[:,None];ir=flt(ir,'high',300);ir/=np.sqrt((ir**2).sum(0))
rev=lambda x:np.stack([fftconvolve(x[:,i],ir[:,i])[:N] for i in(0,1)],1)
dl=np.zeros_like(arp);n=int(.375*R);dl[n:]=arp[:-n]*.38;dl[2*n:]+=arp[:-2*n]*.15;lead=lead+dl[:,::-1]
for t in(10,11,12,13):add(fx,click(),t,.6);add(fx,whoosh(.9),t,.16);add(fx,pop(72+[0,4,7,12][int(t)-10]),t,.2)
for t in(1.7,8.0,13.7,17.5,23.6,27.6,31.5):add(fx,whoosh(.75),t,.2)
for i in range(24):add(fx,click(),14.5+i*.029,.12,.3)
add(fx,whoosh(.8,600,9000),15.25,.24);add(fx,pop(79),16,.32);add(fx,pop(84),16.1,.25)
for i,m in enumerate((60,64,67,72)):add(fx,pop(m),25+i*.5,.5);add(fx,noise(.3,400,5000,14),25+i*.5,.15);add(fx,pop(m+12),32.2+i*.11,.3,(i-1.5)*.4)
for t in(28,29,30):add(fx,pop(67+t-28),t,.2)
t=T(1.6);add(fx,np.sin(2*np.pi*38*t)*np.exp(-t*3),32,.5)
mix=(lead*vol+rest)*g[:,None]+low*g[:,None]+dr+fx
mix+=rev(lead*vol+rest)*.20+rev(fx)*.12+rev(dr)*.02
mix=flt(mix,'high',28);mix*=np.clip(tt/.6,0,1)[:,None]*np.clip((38-tt)/1.6,0,1)[:,None]
mix/=np.percentile(np.abs(mix),99.9);mix=np.tanh(mix*.95)*.88
sf.write('music.wav',mix,R,subtype='PCM_24')

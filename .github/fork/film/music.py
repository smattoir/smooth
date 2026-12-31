# The sounds are made here from sines and noise. The music under them is score.mp3; its first big beat is at 17.03 s and comes at 8 s here.
import numpy as np, soundfile as sf
from scipy.signal import butter,sosfilt,fftconvolve
R=48000;D=47;N=R*D;rng=np.random.default_rng(3)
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
import subprocess
fx=buf();tt=np.arange(N)/R
raw=np.frombuffer(subprocess.run(['ffmpeg','-v','error','-ss','9.03','-i','score.mp3','-ac','2','-ar',str(R),'-f','f32le','-'],capture_output=True).stdout,np.float32).reshape(-1,2)[:N].astype(float)
mus=np.zeros((N,2));mus[:len(raw)]=raw
# The quiet beginning and the end come up a little.
env=np.interp(tt,[0,.5,7.6,7.98,8,40,40.6,45,47],[0,2.4,2.4,1.6,1,1,2.2,3,0]);mus*=env[:,None]
o=lambda a,d:1-(1-np.clip((tt-a)/d,0,1))**4
# The wheel: the music follows it a good part of the way.
v=np.full(N,80.)
for i in range(7):v-=10*o(24+i*.2,.16);add(fx,click(),24+i*.2,.35)
for i in range(5):v+=10*o(26.3+i*.13,.13);add(fx,click(),26.3+i*.13,.35)
vol=np.where((tt>=24)&(tt<28),.22+.78*np.clip(v/80,0,1)**1.2,1);back=np.clip((tt-27.5)/.5,0,1);vol=np.where(tt<28,vol*(1-back)+back,1);mus*=vol[:,None]
# letters under the pointer, like fingers over glass
for i in range(16):add(fx,pop(77+[0,3,5,7,10,12][i%6]),2.05+i*.11,.10,-.6+i*.08)
add(fx,click(),4.5,.7)
for i in range(6):add(fx,pop(72+[0,4,7,12,16,19][i]),4.52+i*.035,.22,(i-2.5)*.2)
add(fx,whoosh(1.1),6.1,.22);add(fx,whoosh(.9,400,9000),7.2,.30)
for i,x in enumerate([8.25,8.5,8.72,8.95,9.2,9.45]+[10.15,10.35,10.55,10.75]):add(fx,pop(84+(i%5)*2),x,.09,.3)
add(fx,click(),11.8,.6);add(fx,pop(79),11.9,.25);add(fx,pop(79),12.45,.14)
for t in(14,15,16,17):add(fx,click(),t,.6);add(fx,whoosh(.9),t,.2);add(fx,pop(72+[0,4,7,12][t-14]),t,.22)
for t in(12.1,17.7,21.5,27.6,31.6):add(fx,whoosh(.7),t,.2)
for i in range(24):add(fx,click(),18.5+i*.029,.14,.3)
add(fx,whoosh(.8,600,9000),19.25,.3);add(fx,pop(79),20,.35);add(fx,pop(84),20.1,.28)
for i,m in enumerate((60,64,67,72)):add(fx,pop(m),29+i*.5,.5);add(fx,noise(.3,400,5000,14),29+i*.5,.18);add(fx,pop(m+12),40.2+i*.11,.32,(i-1.5)*.4)
for i in range(8):add(fx,whoosh(.28,800,8000),31.88+i,.16,(-1)**i*.3);add(fx,click(),32+i,.3)
add(fx,click(),34.38,.3);add(fx,click(),34.66,.3)
t=T(1.6);add(fx,np.sin(2*np.pi*38*t)*np.exp(-t*3),40,.45)
ir=rng.normal(size=(int(R*1.6),2))*np.exp(-np.arange(int(R*1.6))/R*4)[:,None];ir=flt(ir,'high',300);ir/=np.sqrt((ir**2).sum(0))
fx+=np.stack([fftconvolve(fx[:,i],ir[:,i])[:N] for i in(0,1)],1)*.18
mix=mus*.8+fx*.55;mix*=np.clip((47-tt)/.8,0,1)[:,None]
print('peak',np.abs(mix).max());mix/=max(1,np.abs(mix).max()/.95)
sf.write('music.wav',mix,R,subtype='PCM_24')

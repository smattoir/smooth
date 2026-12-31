# The sounds are made here from sines and noise. The music under them is score.mp3, in phrases of 8 s that begin with the film. The four sounds of the soundboard are in memes/.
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
from scipy.signal import butter,sosfiltfilt
fx=buf();mem=buf();tt=np.arange(N)/R
def load(f,a=0):
    x=np.frombuffer(subprocess.run(['ffmpeg','-v','error','-ss',str(a),'-i',f,'-ac','2','-ar',str(R),'-f','f32le','-'],capture_output=True).stdout,np.float32).reshape(-1,2).astype(float)
    return x
mus=np.zeros((N,2));raw=load('score.mp3')[:N];mus[:len(raw)]=raw
o=lambda a,d:1-(1-np.clip((tt-a)/d,0,1))**4
v=np.full(N,80.)
for i in range(7):v-=10*o(24+i*.2,.16);add(fx,click(),24+i*.2,.35)
for i in range(5):v+=10*o(26.3+i*.13,.13);add(fx,click(),26.3+i*.13,.35)
vol=np.where((tt>=24)&(tt<28),.22+.78*np.clip(v/80,0,1)**1.2,1);back=np.clip((tt-27.4)/.5,0,1);vol=np.where(tt<28,vol*(1-back)+back,1)
# The soundboard has the stage to itself: the music sinks away, dull and far, and comes back afterwards.
s=lambda a,b:(lambda x:x*x*(3-2*x))(np.clip((tt-a)/(b-a),0,1))
gone=s(28.2,28.95)*(1-s(33.2,34.3))
dull=sosfiltfilt(butter(3,380,'low',fs=R,output='sos'),mus,axis=0)
mus=(mus*(1-gone)[:,None]+dull*(gone*.32)[:,None])*vol[:,None]
for w,a,g,l in(('vine',29,.95,1.25),('bruh',30.3,.95,.82),('ah',31.3,.85,1.0),('horn',32.4,.62,1.7)):
    x=load(f'memes/{w}.mp3');x=x[:int(l*R)];q=np.abs(x).max(1);x=x[np.argmax(q>.04*q.max()):];x/=np.sqrt((x**2).mean())*4.6;n=len(x);x*=np.minimum(1,(n-np.arange(n))/(R*.25 if w=='horn' else R*.03))[:,None]
    k=int(a*R);n=min(n,N-k);mem[k:k+n]+=np.tanh(x[:n]*g)
for i in range(16):add(fx,pop(77+[0,3,5,7,10,12][i%6]),2.05+i*.11,.10,-.6+i*.08)
add(fx,click(),4.5,.7)
for i in range(6):add(fx,pop(72+[0,4,7,12,16,19][i]),4.52+i*.035,.22,(i-2.5)*.2)
add(fx,whoosh(1.1),6.1,.2);add(fx,whoosh(.9,400,9000),7.2,.22)
for i,x in enumerate([8.25,8.5,8.72,8.95,9.2,9.45]+[10.15,10.35,10.55,10.75]):add(fx,pop(77+(i%5)*2),x,.09,.3)
add(fx,click(),11.8,.6);add(fx,pop(79),11.9,.25);add(fx,pop(79),12.45,.14)
for t in(14,15,16,17):add(fx,click(),t,.6);add(fx,whoosh(.9),t,.16);add(fx,pop(72+[0,4,7,12][t-14]),t,.18)
for t in(12.1,17.7,21.5,27.6):add(fx,whoosh(.7),t,.16)
for i in range(24):add(fx,click(),18.5+i*.029,.12,.3)
add(fx,whoosh(.8,600,9000),19.25,.26);add(fx,pop(79),20,.3);add(fx,pop(84),20.1,.24)
for t in(29,30.3,31.3,32.4):add(fx,click(),t-.03,.4)
for t in(33.9,36.9,38.4):add(fx,whoosh(.35,800,8000),t,.16)
add(fx,click(),35,.6);add(fx,whoosh(1.0,300,9000),35,.3);add(fx,pop(79),35.05,.2)
for i,n in enumerate((60,64,67,72)):add(fx,pop(n+12),40.2+i*.11,.26,(i-1.5)*.4)
ir=rng.normal(size=(int(R*1.6),2))*np.exp(-np.arange(int(R*1.6))/R*4)[:,None];ir=flt(ir,'high',300);ir/=np.sqrt((ir**2).sum(0))
fx+=np.stack([fftconvolve(fx[:,i],ir[:,i])[:N] for i in(0,1)],1)*.18
mix=mus*.95+fx*.5+mem*.8;mix*=np.clip((47-tt)/.8,0,1)[:,None]
print('peak',np.abs(mix).max());mix/=max(1,np.abs(mix).max()/.95)
db=lambda x,a,b:round(float(20*np.log10(np.sqrt((x[int(a*R):int(b*R)]**2).mean())+1e-9)),1)
print('music',[db(mus,i,i+2) for i in range(0,46,2)]);print('sounds',db(mem,29,30),db(mem,30.3,31),db(mem,31.3,32.2),db(mem,32.4,34))
sf.write('music.wav',mix,R,subtype='PCM_24')

# shoot.py stills t t t  |  shoot.py part i n
import sys,subprocess,os
from playwright.sync_api import sync_playwright
H=os.path.dirname(os.path.abspath(__file__)).replace('\\','/');FPS=60;UP=bool(os.environ.get('UP'));DUR=47;SRC=os.environ.get('SRC','film.html');ST=os.environ.get('ST','st');OUT=os.environ.get('OUT','p2_')
with sync_playwright() as p:
    b=p.chromium.launch(channel='msedge',args=['--enable-gpu','--use-angle=d3d11','--ignore-gpu-blocklist','--allow-file-access-from-files'])
    g=b.new_page(viewport=dict(width=1080,height=1920) if UP else dict(width=1920,height=1080));g.on('console',lambda m:print(m.text));g.on('pageerror',lambda e:print('ERR',e))
    g.goto('file:///'+H+'/'+SRC+('#v' if UP else ''));g.evaluate('ready')
    if sys.argv[1]=='stills':
        for t in sys.argv[2:]: g.evaluate(f'go({t})');g.screenshot(path=f'{H}/{ST}/{float(t):05.2f}.jpg',type='jpeg',quality=85)
    else:
        i,n=int(sys.argv[2]),int(sys.argv[3]);N=FPS*DUR;a,z=N*i//n,N*(i+1)//n
        f=subprocess.Popen(['ffmpeg','-y','-v','error','-f','image2pipe','-c:v','mjpeg','-r',str(FPS),'-i','-','-c:v','h264_nvenc','-preset','p7','-rc','vbr','-cq','20','-b:v','0','-g','60','-bf','0','-pix_fmt','yuv420p','-color_range','tv','-vf','scale=in_range=pc:out_range=tv',f'{H}/{OUT}{i}.mp4'],stdin=subprocess.PIPE)
        for k in range(a,z): g.evaluate(f'go({k/FPS})');f.stdin.write(g.screenshot(type='jpeg',quality=97))
        f.stdin.close();f.wait()
    b.close()

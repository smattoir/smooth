# cut.sh <folder for pictures> t t t : joins the parts and takes a look
d=$1; shift; mkdir -p $d
printf "file 'part%d.mp4'\n" 0 1 2 3 > l.txt
ffmpeg -y -v error -f concat -i l.txt -i music.wav -map 0:v -map 1:a -c:v copy -af loudnorm=I=-15:TP=-1.2 -ar 48000 -c:a aac -b:a 256k -movflags +faststart -t 38 opaline.mp4
ffprobe -v error -show_entries stream=codec_name,nb_frames,duration,width,height -show_entries format=size -of csv opaline.mp4
ffmpeg -hide_banner -i opaline.mp4 -af ebur128=peak=true -vn -f null - 2>&1 | tail -14 | grep -i 'I:\|peak:\|LRA:'
for t in $*; do ffmpeg -y -v error -ss $t -i opaline.mp4 -frames:v 1 $d/$(LC_ALL=C printf %05.2f $t).jpg & done; wait
python -c "
import glob
from PIL import Image
f=sorted(glob.glob('$d/*.jpg'));W=Image.new('RGB',(1932,364*((len(f)+2)//3)))
for i,p in enumerate(f):W.paste(Image.open(p).resize((640,360)),(i%3*646,i//3*364))
W.save('sheet.jpg',quality=88)"
ffmpeg -y -v error -ss 6.3 -i opaline.mp4 -frames:v 1 -vf crop=1400:500:260:480 z.png

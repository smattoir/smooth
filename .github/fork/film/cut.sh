# cutv.sh: puts the sound under both films, the wide one and the upright one
for f in "p2_ opaline" "pv_ opaline-upright"; do set -- $f; printf "file '$1%d.mp4'\n" 0 1 2 3 > l$1.txt
ffmpeg -y -v error -f concat -i l$1.txt -i music.wav -map 0:v -map 1:a -c:v copy -af loudnorm=I=-15:TP=-2.5 -ar 48000 -c:a aac -b:a 256k -movflags +faststart -t 47 $2.mp4
ffprobe -v error -show_entries stream=codec_name,nb_frames,duration,width,height -show_entries format=size -of csv $2.mp4
ffmpeg -hide_banner -i $2.mp4 -af ebur128=peak=true -vn -f null - 2>&1 | tail -14 | grep -i 'I:\|peak:'; done

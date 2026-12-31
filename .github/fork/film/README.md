# The film of Opaline

47 seconds at 60 pictures a second, wide (1920 × 1080) and upright for telephones (1080 × 1920). The program draws its own views,
`film.html` moves them, `shoot.py` takes the pictures with Edge without a window, `music.py` makes the sounds and puts them over the
music.

The music, `score.mp3`, was made with ElevenLabs for this film and is not in here. Any piece at 120 beats a minute does, with its first
big beat at 17.03 s.

Copy this folder somewhere outside the repository, together with `.github/images/logo.png` and the music, and in it:

```sh
for a in violet:#a78bfa cyan:#38bdf8 coral:#ff7d5c mint:#2fd0b0; do
    smooth.exe --render layers lay/${a%%:*} accent=${a#*:} scale=3 bar pill-music start quick themes-shared soundbar switcher:0 switcher:1 switcher:2 signs lyrics "search:timer 10" calendar weather
done
python -c "import json;open('data.js','w').write('const D='+json.dumps({t:json.load(open(f'lay/{t}/layers.json',encoding='utf8')) for t in('violet','cyan','coral','mint')}))"
pip install playwright numpy scipy pillow soundfile
python music.py
for i in 0 1 2 3; do python shoot.py part $i 4 & done; wait
for i in 0 1 2 3; do UP=1 OUT=pv_ python shoot.py part $i 4 & done; wait
sh cut.sh
```

`mkdir st; python shoot.py stills 6.3 12` takes single pictures. The bar, the panels and the themes are the real ones with made-up
data, and the icons move by the same sums as in the program. The two browser windows, their previews, the volume card, the two small
desktops, the pictures in Alt+Tab and the wallpaper are drawn for the film.

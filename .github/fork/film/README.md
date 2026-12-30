# The film of Opaline

38 seconds, 1920 × 1080, 60 pictures a second. The program draws its own views, `film.html` moves them, `shoot.py` takes the pictures
with Edge without a window, `music.py` makes the music and the sounds from sines and noise, so no one else has rights to them.

Copy this folder somewhere outside the repository, together with `.github/images/logo.png`, and in it:

```sh
for a in violet:#a78bfa cyan:#38bdf8 coral:#ff7d5c mint:#2fd0b0; do
    smooth.exe --render layers lay/${a%%:*} accent=${a#*:} scale=3 bar pill-music home quick start themes-shared soundbar sound
done
python -c "import json;open('data.js','w').write('const D='+json.dumps({t:json.load(open(f'lay/{t}/layers.json',encoding='utf8')) for t in('violet','cyan','coral','mint')}))"
pip install playwright numpy scipy pillow soundfile
python music.py
for i in 0 1 2 3; do python shoot.py part $i 4 & done; wait
sh cut.sh look 3 10 20 30
```

`python shoot.py stills 6.3 12` takes single pictures. The bar, the panels and the themes are the real ones with made-up data. The
two browser windows, their previews, the volume card, the two small desktops and the wallpaper are drawn for the film.

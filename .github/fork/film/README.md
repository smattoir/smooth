# The film of Opaline

47 seconds at 60 pictures a second, wide (1920 × 1080) and upright for telephones (1080 × 1920). The program draws its own views,
`film.html` moves them, `shoot.py` takes the pictures with Edge without a window, `music.py` makes the sounds and puts them over the
music.

The music, `score.mp3`, was made with ElevenLabs for this film; any piece in phrases of 8 seconds does. `memes/` holds four sounds for the
soundboard, `vine.mp3`, `bruh.mp3`, `ah.mp3` and `horn.mp3`. They belong to others and are not in here, and neither is the music.

Copy this folder somewhere outside the repository, together with `.github/images/logo.png` and the music, and in it:

```sh
for a in violet:#a78bfa cyan:#38bdf8 coral:#ff7d5c mint:#2fd0b0; do
    smooth.exe --render layers lay/${a%%:*} accent=${a#*:} scale=3 bar pill-music themes-shared soundbar convert signs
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
desktops, the window that turns to glass and the wallpaper are drawn for the film.

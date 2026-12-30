"""The package and the pictures for the Chrome Web Store: python .github/fork/store/make.py <smooth.exe> <folder for the result>"""
import json, pathlib, subprocess, sys, zipfile
from PIL import Image, ImageDraw, ImageFilter, ImageFont

root = pathlib.Path(__file__).resolve().parents[3]
src, out = root / "crates/extras/browser", pathlib.Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
m = json.loads((src / "manifest.json").read_text("utf8"))
version = m["version"]
# The store gives it a key of its own and refuses one that is there already.
del m["key"]
with zipfile.ZipFile(out / f"smooth-opaline-{version}.zip", "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("manifest.json", json.dumps(m, indent=2))
    for f in sorted(src.rglob("*")):
        if f.is_file() and f.name != "manifest.json":
            z.write(f, f.relative_to(src).as_posix())

FONT = "C:/Windows/Fonts/segoeui{}.ttf"
font = lambda size, bold=False: ImageFont.truetype(FONT.format("b" if bold else ""), size)


def ground(w, h):
    a, b, c = (24, 27, 62), (88, 60, 130), (196, 98, 140)
    small = Image.new("RGB", (64, 40))
    for y in range(40):
        for x in range(64):
            t = (x / 63 * 0.7 + y / 39 * 0.3) * 2
            p, q, t = (a, b, t) if t < 1 else (b, c, t - 1)
            small.putpixel((x, y), tuple(round(i + (j - i) * t) for i, j in zip(p, q)))
    return small.resize((w, h), Image.BICUBIC)


def view(name, *more):
    """A view as the program draws it, cut out of its background."""
    f = out / "view.png"
    subprocess.run([sys.argv[1], "--render", name, str(f), "en", "scale=2", *more], check=True)
    whole = Image.open(f).convert("RGBA")
    i = whole.crop((80, 80, whole.width - 80, whole.height - 80))
    mask = Image.new("L", (i.width * 2, i.height * 2))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, i.width * 2 - 1, i.height * 2 - 1), min(i.height, 88), fill=255)
    i.putalpha(mask.resize(i.size, Image.LANCZOS))
    f.unlink()
    return i


def put(page, i, x, y):
    dark = Image.new("RGBA", page.size)
    dark.paste((0, 0, 0, 120), (x, y + 14), i.getchannel("A"))
    page.alpha_composite(dark.filter(ImageFilter.GaussianBlur(22)))
    page.alpha_composite(i, (x, y))


def scene(w, h, colours, playing):
    i = Image.new("RGB", (w, h), colours[0])
    d = ImageDraw.Draw(i)
    d.ellipse((w * 0.55, -h * 0.3, w * 1.2, h * 0.9), fill=colours[1])
    d.polygon([(0, h), (0, h * 0.7), (w * 0.35, h * 0.45), (w * 0.7, h * 0.8), (w, h * 0.6), (w, h)], fill=colours[2])
    i = i.filter(ImageFilter.GaussianBlur(3))
    d = ImageDraw.Draw(i)
    x, y = w // 2, h // 2
    d.ellipse((x - 34, y - 34, x + 34, y + 34), fill=(255, 255, 255))
    if playing:
        d.rectangle((x - 13, y - 14, x - 4, y + 14), fill=(20, 20, 30))
        d.rectangle((x + 4, y - 14, x + 13, y + 14), fill=(20, 20, 30))
    else:
        d.polygon([(x - 9, y - 16), (x - 9, y + 16), (x + 17, y)], fill=(20, 20, 30))
    return i


def words(page, title, sub, y=70):
    d = ImageDraw.Draw(page)
    d.text((page.width / 2, y), title, font=font(50, True), fill="white", anchor="ma")
    d.text((page.width / 2, y + 74), sub, font=font(25), fill=(226, 220, 240), anchor="ma")


SCENES = [((255, 158, 100), (255, 214, 150), (120, 50, 90)), ((40, 70, 140), (120, 190, 240), (18, 30, 70)), ((40, 110, 90), (170, 220, 150), (16, 50, 50))]
# The previews of three windows, with something in them.
p = view("windows")
for n, c in enumerate(SCENES):
    s, x = scene(430, 258, c, n == 1), 40 + n * 472
    mask = Image.new("L", s.size)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, 429, 257), 17, fill=255)
    p.paste(s, (x, 93), mask)
    # The made-up windows of the program are notes. These are films, so they get other names.
    p.paste(p.crop((x + 270, 40, x + 280, 90)).resize((270, 50)), (x, 40))
    ImageDraw.Draw(p).text((x + 5, 46), ("Evening film", "Night drive", "Forest walk")[n], font=font(24), fill="white")
p = p.resize((1160, round(p.height * 1160 / p.width)), Image.LANCZOS)
page = ground(1280, 800).convert("RGBA")
words(page, "Every browser window has its own volume", "Turn the mouse wheel over its preview on the Smooth Opaline bar")
card = view("level")
card.paste(card.crop((82, 16, 84, 72)).resize((58, 56)), (24, 16))
d = ImageDraw.Draw(card)
for box in ((32, 24, 70, 62), (42, 24, 60, 62)):
    d.ellipse(box, outline=(130, 170, 255), width=3)
d.line((33, 43, 69, 43), fill=(130, 170, 255), width=3)
put(page, card, (1280 - card.width) // 2, 268)
put(page, p, 60, 410)
page.convert("RGB").save(out / "screenshot-1.png")

page = ground(1280, 800).convert("RGBA")
words(page, "Only the volume, nothing else", "Free and open source, no account, nothing goes to the internet")
d = ImageDraw.Draw(page)
icon = Image.open(src / "icon128.png").convert("RGBA")
for n, (a, b) in enumerate((("The page keeps its own volume slider", "Its sound is only made quieter on top of that"), ("New tabs follow their window", "Move a tab to another window and it follows that one"), ("One click for 100 %", "The icon shows the volume, and a click brings it back"))):
    y = 262 + n * 152
    box = Image.new("RGBA", (900, 126), (0, 0, 0, 0))
    ImageDraw.Draw(box).rounded_rectangle((0, 0, 899, 125), 28, fill=(24, 24, 40, 232))
    put(page, box, 190, y)
    page.alpha_composite(icon.resize((64, 64), Image.LANCZOS), (222, y + 31))
    d.text((314, y + 26), a, font=font(28, True), fill="white")
    d.text((314, y + 68), b, font=font(22), fill=(200, 196, 214))
page.convert("RGB").save(out / "screenshot-2.png")

tile = ground(440, 280).convert("RGBA")
tile.alpha_composite(icon.resize((96, 96), Image.LANCZOS), (172, 40))
d = ImageDraw.Draw(tile)
d.text((220, 152), "Smooth Opaline", font=font(34, True), fill="white", anchor="ma")
d.text((220, 200), "A volume for each window", font=font(20), fill=(226, 220, 240), anchor="ma")
tile.convert("RGB").save(out / "tile.png")
print(*sorted(f.name for f in out.iterdir()))

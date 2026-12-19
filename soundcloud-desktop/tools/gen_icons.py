"""Рисует иконку приложения (оранжевый скруглённый квадрат с «волной») и сохраняет PNG/ICO в src-tauri/icons.
Для .icns (macOS-бандл) выполните: cargo tauri icon src-tauri/icons/icon.png"""
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
OUT.mkdir(parents=True, exist_ok=True)
S = 1024


def draw() -> Image.Image:
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((0, 0, S - 1, S - 1), radius=int(S * 0.22), fill=(255, 85, 0, 255))
    heights = [0.20, 0.42, 0.62, 0.34, 0.5, 0.26]
    bw, gap = S * 0.075, S * 0.052
    total = len(heights) * bw + (len(heights) - 1) * gap
    x = (S - total) / 2
    base = S * 0.68
    for h in heights:
        d.rounded_rectangle((x, base - S * h, x + bw, base), radius=int(bw / 2), fill=(255, 255, 255, 255))
        x += bw + gap
    return img


big = draw()
for name, size in [("icon.png", 512), ("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256)]:
    big.resize((size, size), Image.LANCZOS).save(OUT / name)
big.save(OUT / "icon.ico", sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("ok", sorted(p.name for p in OUT.iterdir()))

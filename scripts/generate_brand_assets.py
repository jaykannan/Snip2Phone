"""Regenerate Snip2Phone SVG/PNG/ICO artwork. Requires Pillow (pip install pillow)."""
from pathlib import Path
import sys
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets"
ASSETS.mkdir(exist_ok=True)
TOOL_MODE = "--tool2phone" in sys.argv
PALETTE = {
    "#101b24": "#352113", "#344b55": "#90602e", "#16262f": "#4a2e18",
    "#a4efd1": "#ffc56d", "#28434b": "#765330", "#709e9d": "#c48b50",
} if TOOL_MODE else {}
SCALE = 4
image = Image.new("RGBA", (512*SCALE, 512*SCALE))
draw = ImageDraw.Draw(image)
svg = []

def box(rect, radius, fill, outline=None, width=1):
    fill = PALETTE.get(fill, fill)
    outline = PALETTE.get(outline, outline)
    coords = tuple(n*SCALE for n in rect)
    draw.rounded_rectangle(coords, radius=radius*SCALE, fill=fill, outline=outline, width=width*SCALE)
    x,y,r,b = rect
    svg.append(f'<rect x="{x}" y="{y}" width="{r-x}" height="{b-y}" rx="{radius}" fill="{fill}"' + (f' stroke="{outline}" stroke-width="{width}"' if outline else '') + '/>')

def line(points, fill, width):
    fill = PALETTE.get(fill, fill)
    draw.line([(x*SCALE,y*SCALE) for x,y in points], fill=fill, width=width*SCALE, joint="curve")
    for x,y in (points[0],points[-1]):
        d=width*SCALE/2
        draw.ellipse((x*SCALE-d,y*SCALE-d,x*SCALE+d,y*SCALE+d),fill=fill)
    svg.append('<polyline points="'+' '.join(f'{x},{y}' for x,y in points)+f'" fill="none" stroke="{fill}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>')

box((16,16,496,496),104,"#101b24", "#344b55",2)
box((45,45,467,467),80,"#16262f")
# Four capture brackets frame a small image.
for points in [[(132,154),(88,154),(88,198)],[(244,154),(284,154),(284,194)],[(88,280),(88,324),(132,324)],[(244,324),(284,324),(284,284)]]:
    line(points,"#a4efd1",16)
box((118,184,254,294),12,"#28434b")
line([(136,274),(172,232),(198,260),(216,240),(238,272)],"#709e9d",9)
box((218,200,234,216),8,"#a4efd1")
# Phone, with a clear transfer arrow crossing its screen.
box((302,106,426,406),29,"#101b24","#a4efd1",16)
line([(344,130),(384,130)],"#a4efd1",7)
line([(350,381),(378,381)],"#a4efd1",7)
line([(204,254),(366,254)],"#101b24",36)
line([(334,218),(370,254),(334,290)],"#101b24",36)
line([(204,254),(366,254)],"#a4efd1",18)
line([(334,218),(370,254),(334,290)],"#a4efd1",18)
body = ''.join(svg)
if TOOL_MODE:
    (ASSETS/'tool2phone.svg').write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" role="img" aria-label="Tool2Phone mode: Windows snips to your phone">'+body+'</svg>\n', encoding='utf-8')
    image.resize((512,512), Image.Resampling.LANCZOS).save(ASSETS/'tool2phone.ico', sizes=[(16,16),(20,20),(24,24),(32,32),(40,40),(48,48),(64,64),(128,128),(256,256)])
    print('Created amber Tool2Phone SVG and nine-size tray ICO.')
    raise SystemExit(0)
(ASSETS/'snip2phone.svg').write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" role="img" aria-label="Snip2Phone: capture an image and send it to your phone">'+body+'</svg>\n')
icon = image.resize((512,512), Image.Resampling.LANCZOS)
icon.save(ASSETS/'snip2phone.png')
icon.save(ASSETS/'snip2phone.ico', sizes=[(16,16),(20,20),(24,24),(32,32),(40,40),(48,48),(64,64),(128,128),(256,256)])
(ASSETS/'banner.svg').write_text(f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 440" role="img" aria-labelledby="title desc">
<title id="title">Snip2Phone</title><desc id="desc">Capture. Scan. Share. Screenshots from your computer to your phone.</desc>
<rect width="1600" height="440" rx="28" fill="#10151b"/>
<circle cx="1440" cy="10" r="330" fill="#162a2c"/>
<circle cx="1540" cy="80" r="270" fill="none" stroke="#28423f" stroke-width="2"/>
<g transform="translate(54 32) scale(.735)">{body}</g>
<g font-family="Segoe UI,Inter,Arial,sans-serif">
<text x="494" y="176" fill="#eef3f5" font-size="86" font-weight="700" letter-spacing="-3">Snip2Phone</text>
<text x="500" y="250" fill="#a4efd1" font-size="38" font-weight="600">Capture. Scan. Share.</text>
<text x="500" y="310" fill="#a2b0bb" font-size="27">Your screenshots, ready on your phone.</text>
</g></svg>\n''')
print('Created SVG icon, 512px PNG, nine-size Windows ICO and documentation banner.')

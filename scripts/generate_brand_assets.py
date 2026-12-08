"""Generate matching vector, PNG and optical-size Windows icons. Requires Pillow."""
from pathlib import Path
import math
import sys
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
TOOL_MODE = "--tool2phone" in sys.argv
PALETTE = {
    "#101b24": "#352113", "#1c343c": "#4a301e", "#35515b": "#785434",
    "#a4efd1": "#ffc56d", "#142830": "#36271c", "#25444a": "#63472b",
    "#527d7e": "#ad804e", "#d7faea": "#ffdfab",
} if TOOL_MODE else {}


def color(value):
    return PALETTE.get(value, value)


def render(small=False):
    scale = 3
    image = Image.new("RGBA", (512 * scale, 512 * scale))
    draw = ImageDraw.Draw(image)
    prefix = "tool" if TOOL_MODE else "snip"
    svg = [f'<defs><linearGradient id="{prefix}-tile" x2="0" y2="1"><stop stop-color="{color("#1c343c")}"/><stop offset="1" stop-color="{color("#101b24")}"/></linearGradient></defs>']

    def box(rect, radius, fill, outline=None, width=1):
        x, y, r, b = rect
        draw.rounded_rectangle(tuple(round(n * scale) for n in rect), radius=round(radius * scale),
                               fill=color(fill), outline=color(outline) if outline else None,
                               width=round(width * scale))
        svg.append(f'<rect x="{x}" y="{y}" width="{r-x}" height="{b-y}" rx="{radius}" fill="{color(fill)}"'
                   + (f' stroke="{color(outline)}" stroke-width="{width}"' if outline else "") + "/>" )

    def line(points, fill, width):
        coords = [(x * scale, y * scale) for x, y in points]
        draw.line(coords, fill=color(fill), width=round(width * scale), joint="curve")
        radius = width * scale / 2
        for x, y in coords:
            draw.ellipse((x-radius, y-radius, x+radius, y+radius), fill=color(fill))
        svg.append('<polyline points="' + " ".join(f"{x:g},{y:g}" for x, y in points)
                   + f'" fill="none" stroke="{color(fill)}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>')

    # One softly shaded tile, with transparent corners and a fine rim.
    mask = Image.new("L", image.size)
    ImageDraw.Draw(mask).rounded_rectangle((16*scale, 16*scale, 496*scale, 496*scale), radius=104*scale, fill=255)
    top, bottom = [tuple(bytes.fromhex(color(c)[1:])) for c in ("#1c343c", "#101b24")]
    gradient = Image.new("RGBA", image.size)
    gradient_draw = ImageDraw.Draw(gradient)
    for y in range(image.height):
        t = max(0, min(1, (y / scale - 16) / 480))
        shade = tuple(round(a + (b-a)*t) for a, b in zip(top, bottom)) + (255,)
        gradient_draw.line((0, y, image.width, y), fill=shade)
    image.paste(gradient, (0, 0), mask)
    draw.rounded_rectangle((16*scale, 16*scale, 496*scale, 496*scale), radius=104*scale,
                           outline=color("#35515b"), width=round(1.5*scale))
    svg.append(f'<rect x="16" y="16" width="480" height="480" rx="104" fill="url(#{prefix}-tile)" stroke="{color("#35515b")}" stroke-width="1.5"/>')

    weight = 11 if small else 8
    # Open capture corners leave room around the picture and transfer path.
    for points in [[(110,164),(80,164),(80,196)], [(236,164),(268,164),(268,196)],
                   [(80,300),(80,334),(110,334)], [(236,334),(268,334),(268,302)]]:
        line(points, "#a4efd1", weight)
    box((104,188,246,310), 14, "#25444a", "#527d7e", 1)
    if not small:
        line([(121,287),(158,245),(185,275),(207,254),(231,283)], "#527d7e", 5)
        box((208,207,222,221), 7, "#d7faea")

    # A slender phone silhouette with an intentional opening for the arrow.
    box((292,104,412,408), 28, "#142830")
    phone = [(292,226),(292,132)]
    for cx, cy, start in [(320,132,180),(384,132,270),(384,380,0),(320,380,90)]:
        for step in range(13):
            angle = math.radians(start + step * 90 / 12)
            phone.append((cx + 28*math.cos(angle), cy + 28*math.sin(angle)))
    phone.append((292,274))
    line(phone, "#a4efd1", weight)
    if not small:
        line([(338,127),(366,127)], "#527d7e", 4)
        line([(340,385),(364,385)], "#a4efd1", 4)
        box((318,291,386,298), 3.5, "#25444a")
        box((330,308,374,313), 2.5, "#25444a")
    # No heavy halo: the phone opening provides clean negative space.
    line([(228,250),(356,250)], "#d7faea", weight)
    line([(335,229),(356,250),(335,271)], "#d7faea", weight)
    return image.resize((512,512), Image.Resampling.LANCZOS), "\n".join(svg)


ASSETS.mkdir(exist_ok=True)
icon, body = render()
small_icon, _ = render(small=True)
name = "tool2phone" if TOOL_MODE else "snip2phone"
label = "Tool2Phone mode: Windows snips to your phone" if TOOL_MODE else "Snip2Phone: capture an image and send it to your phone"
(ASSETS / f"{name}.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" role="img" aria-label="{label}">\n{body}\n</svg>\n', encoding="utf-8")
frames = [(small_icon if size <= 32 else icon).resize((size,size), Image.Resampling.LANCZOS) for size in SIZES]
icon.save(ASSETS / f"{name}.ico", sizes=[(n,n) for n in SIZES], append_images=frames)
if not TOOL_MODE:
    icon.save(ASSETS / "snip2phone.png")
    (ASSETS / "banner.svg").write_text(f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 440" role="img" aria-labelledby="title desc">
<title id="title">Snip2Phone</title><desc id="desc">Capture. Scan. Share. Direct sharing between your computer and phone.</desc>
<rect width="1600" height="440" rx="28" fill="#10151b"/>
<circle cx="1440" cy="10" r="330" fill="#162a2c"/>
<circle cx="1540" cy="80" r="270" fill="none" stroke="#28423f" stroke-width="1"/>
<g transform="translate(54 32) scale(.735)">{body}</g>
<g font-family="Segoe UI,Inter,Arial,sans-serif">
<text x="494" y="176" fill="#eef3f5" font-size="86" font-weight="700" letter-spacing="-3">Snip2Phone</text>
<text x="500" y="250" fill="#a4efd1" font-size="38" font-weight="600">Capture. Scan. Share.</text>
<text x="500" y="310" fill="#a2b0bb" font-size="27">Direct sharing. Your devices. Your network.</text>
</g></svg>
''', encoding="utf-8")
print(f"Created {name}: thin-line SVG and nine optical-size ICO frames" + (", PNG and banner." if not TOOL_MODE else "."))

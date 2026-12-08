# Snip2Phone artwork

The capture brackets, image, transfer arrow and phone share the app's mint/charcoal palette. The refreshed mark uses slender rounded strokes, an open phone edge for the transfer arrow, and a single subtly shaded tile instead of heavy overlapping outlines. The artwork is original project artwork under the repository MIT license.

- `snip2phone.svg`: editable vector master used in the docs and phone page.
- `snip2phone.png`: 512-pixel transparent icon.
- `snip2phone.ico`: 16, 20, 24, 32, 40, 48, 64, 128 and 256-pixel Windows icons. Sizes up to 32 pixels use optically adjusted strokes and omit small interior details for tray readability.
- `tool2phone.svg` / `tool2phone.ico`: amber variant for Tool2Phone's tray mode; regenerate with `python scripts/generate_brand_assets.py --tool2phone`.
- `banner.svg`: GitHub README banner.
- `windows.rc`: executable icon resource ID 1, also used automatically by GPUI for the window/taskbar icon; amber tray resource ID 2; tag-derived Windows VERSIONINFO.

Regenerate the primary assets with `python scripts/generate_brand_assets.py` and the amber variant with `python scripts/generate_brand_assets.py --tool2phone` after installing Pillow. Regular Rust builds use the committed assets and do not require Python. The artwork is drawn from code; no image-generation service is required.

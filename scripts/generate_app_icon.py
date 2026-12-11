





from pathlib import Path
import struct

from PIL import Image
import resvg_py


assets = Path(__file__).resolve().parents[1] / "assets"
sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
images = [
    resvg_py.svg_to_bytes(
        svg_path=str(assets / "app_icon.svg"), width=size, height=size
    )
    for size in sizes
]

offset = 6 + 16 * len(images)
directory = bytearray(struct.pack("<HHH", 0, 1, len(images)))
for size, png in zip(sizes, images):
    directory.extend(
        struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), offset)
    )
    offset += len(png)
icon = assets / "app_icon.ico"
icon.write_bytes(directory + b"".join(images))

with Image.open(icon) as result:
    assert result.ico.sizes() == {(size, size) for size in sizes}
    for size in sizes:
        result.ico.getimage((size, size)).load()
print(f"Generated {icon} ({', '.join(map(str, sizes))} px)")

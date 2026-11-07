"""Freeze the focused monitor: one grim shot, taken before our overlay maps."""

import json
import subprocess
from dataclasses import dataclass
from pathlib import Path

from PIL import Image


@dataclass
class Shot:
    path: Path
    image: Image.Image  # full resolution, RGB
    monitor: str        # connector name, e.g. eDP-1
    width: int          # logical size (what the layer surface gets)
    height: int

    @property
    def scale(self) -> float:
        """Image pixels per logical pixel."""
        return self.image.width / self.width

    def crop(self, x: float, y: float, w: float, h: float) -> Image.Image:
        s = self.scale
        box = (round(x * s), round(y * s), round((x + w) * s), round((y + h) * s))
        return self.image.crop(box)


def focused_monitor() -> dict:
    monitors = json.loads(subprocess.run(["hyprctl", "monitors", "-j"], capture_output=True, check=True).stdout)
    return next((m for m in monitors if m.get("focused")), monitors[0])


def grab(directory: Path) -> Shot:
    mon = focused_monitor()
    path = directory / "screen.png"
    subprocess.run(["grim", "-o", mon["name"], "-l", "0", str(path)], check=True)
    image = Image.open(path).convert("RGB")
    # grim saves the output as displayed (already rotated), so take the
    # orientation from the image and the logical size from the scale.
    width, height = round(image.width / mon["scale"]), round(image.height / mon["scale"])
    return Shot(path, image, mon["name"], width, height)

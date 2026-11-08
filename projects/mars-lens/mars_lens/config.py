"""Settings. Plain constants on purpose: one place, tracked in git.

Each can be overridden with an environment variable for a one-off run,
e.g. MARS_LENS_TRANSLATE_TO=de mars-lens
"""

import os
from pathlib import Path

APP_ID = "dev.marsian.lens"
NAMESPACE = "mars-lens"  # layer-shell namespace (hyprland layerrules match on it)

# Tesseract languages, "+"-joined. Each needs its tesseract-data-<lang> package.
OCR_LANGS = os.environ.get("MARS_LENS_LANGS", "eng")
# Translation targets you can cycle through (source is auto-detected). The first is the
# default unless MARS_LENS_TRANSLATE_TO names another.
TRANSLATE_LANGS = [("en", "English"), ("hi", "Hindi"), ("mr", "Marathi"), ("de", "German"),
                   ("fr", "French"), ("es", "Spanish"), ("ja", "Japanese")]
TRANSLATE_TO = os.environ.get("MARS_LENS_TRANSLATE_TO", TRANSLATE_LANGS[0][0])

SEARCH_URL = "https://www.google.com/search?q={}"
# Unofficial: answers a multipart upload with a redirect to the results page.
# The browser posts to it (see actions.open_lens), never us.
LENS_UPLOAD_URL = "https://lens.google.com/v3/upload"
CACHE_DIR = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "mars-lens"

# Same folder hyprshot uses (HYPRSHOT_DIR in hypr/envs.conf is relative to ~).
SAVE_DIR = Path.home() / os.environ.get("HYPRSHOT_DIR", "Pictures/screenshots")

COLORS_CSS = Path.home() / ".config/mars/theme/colors.css"

"""The media lookups' HTTP, recorded once and replayed after (INTERFACE.md 7.2).

Each answer is a file in daemon/tests/fixtures/http named by the SHA-1 of its URL (as
daemon/src/modules/media/http.rs looks it up): {url, status, body} for an answer,
{url, status: null, error} for no answer. `patch(record)` points panels/media's
`download` at it: recording calls the real one (the network) and writes what came back;
replaying reads it, and a URL not recorded is "offline" (urllib.error.URLError).
"""

import hashlib
import json
import urllib.error
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "daemon/tests/fixtures/http"
REQUESTS = []


def path_of(url: str) -> Path:
    return FIXTURES / f"{hashlib.sha1(url.encode()).hexdigest()}.json"


def patch(record: bool) -> None:
    from mars_shell.panels.media import common, lyrics, sponsorblock
    real = common.download

    def recording(url: str) -> bytes:
        REQUESTS.append(url)
        p = path_of(url)
        try:
            body = real(url)
            p.write_text(json.dumps({"url": url, "status": 200, "body": body.decode("utf-8")}, ensure_ascii=False))
            return body
        except urllib.error.HTTPError as e:
            p.write_text(json.dumps({"url": url, "status": e.code}))
            raise
        except OSError as e:
            p.write_text(json.dumps({"url": url, "status": None, "error": str(e)}))
            raise

    def replaying(url: str) -> bytes:
        REQUESTS.append(url)
        p = path_of(url)
        if not p.exists():
            raise urllib.error.URLError(f"not recorded: {url}")
        r = json.loads(p.read_text())
        if r["status"] == 200:
            return r["body"].encode("utf-8")
        if r["status"] is None:
            raise urllib.error.URLError(r.get("error", "offline"))
        raise urllib.error.HTTPError(url, r["status"], "recorded", None, None)

    fn = recording if record else replaying
    for mod in (common, lyrics, sponsorblock):
        mod.download = fn

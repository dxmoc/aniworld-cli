"""Serve a fake GitHub release on 127.0.0.1:8765, to test install.sh offline.

Usage: python3 packaging/fake-release.py DIR
DIR holds download/<tag>/ (one tag) with the assets and SHA256SUMS. Point
install.sh at it with:
    sed 's|^RELEASES=.*|RELEASES=http://127.0.0.1:8765|' install.sh | bash
/latest redirects to /tag/<tag> like GitHub does, which is how install.sh finds
the tag; everything else is served from DIR.
"""

import http.server
import os
import sys

root = sys.argv[1]
(tag,) = os.listdir(os.path.join(root, "download"))


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=root, **kwargs)

    def send_head(self):
        if self.path not in ("/latest", f"/tag/{tag}"):
            return super().send_head()
        if self.path == "/latest":
            self.send_response(302)
            self.send_header("Location", f"/tag/{tag}")
        else:  # the release page; install.sh only reads its URL
            self.send_response(200)
        self.send_header("Content-Length", "0")
        self.end_headers()
        return None


http.server.HTTPServer(("127.0.0.1", 8765), Handler).serve_forever()

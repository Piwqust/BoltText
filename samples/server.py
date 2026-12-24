"""Небольшой сервер: отвечает тем, что лежит в папке."""

from dataclasses import dataclass, field
from pathlib import Path
import http.server
import re

PORT = 8080
SAFE = re.compile(r"^[\w\-./]+$")


@dataclass
class Page:
    path: Path
    title: str = "Без названия"
    tags: list[str] = field(default_factory=list)

    def render(self) -> bytes:
        body = self.path.read_text(encoding="utf-8")
        if not body:
            raise ValueError(f"{self.path!r} is empty")
        return f"<h1>{self.title}</h1>\n{body}".encode()


class Handler(http.server.BaseHTTPRequestHandler):
    pages: dict[str, Page] = {}

    def do_GET(self):  # noqa: N802
        page = self.pages.get(self.path)
        if page is None or not SAFE.match(self.path):
            self.send_error(404, "Not found")
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(page.render())


if __name__ == "__main__":
    with http.server.ThreadingHTTPServer(("", PORT), Handler) as server:
        print(f"http://localhost:{PORT}")
        server.serve_forever()

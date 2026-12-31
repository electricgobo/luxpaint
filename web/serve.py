"""Shows out/web on this computer only: http://localhost:8231. The browser never keeps an old version."""
import functools, http.server, pathlib
class Fresh(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm", ".js": "text/javascript"}
    def end_headers(self): self.send_header("Cache-Control", "no-store"); super().end_headers()
    def log_message(self, *_): pass
root = pathlib.Path(__file__).resolve().parent.parent / "out/web"
http.server.ThreadingHTTPServer(("127.0.0.1", 8231), functools.partial(Fresh, directory=str(root))).serve_forever()

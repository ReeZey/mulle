#!/usr/bin/env python3
"""Local server for playing Mulle Meck in the DirPlayer web build.

Serves the project folder (player/ and game/) on 127.0.0.1 with Windows-style
file name resolution, so the 1997 Lingo finds its files:
  * case-insensitive lookup of every path component
  * backslashes (raw or %5C) treated as path separators
  * extension fallbacks: .cst/.cct -> .cxt, .dir/.dcr -> .dxr, and none -> .dxr/.dir/.cxt/.cst
  * a file missing from one game/ folder is looked up in game/Movies, Data and Plugins
    (DirPlayer asks for linked casts next to the movie, e.g. Movies/data.cct)
Every miss is logged as "MISS" so broken references are easy to spot.

PUT requests under game/ write the file, so a player-side save hook can persist
data.cst and saved cars.

Usage: python3 -I tools/serve.py [port]    (default 8642)
"""
import http.server
import os
import sys
import urllib.parse

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WRITABLE = os.path.join(ROOT, "game")
FALLBACK_EXT = {
    ".cst": [".cxt"], ".cxt": [".cst"], ".cct": [".cxt", ".cst"],
    ".dir": [".dxr"], ".dxr": [".dir"], ".dcr": [".dxr", ".dir"],
    "": [".dxr", ".dir", ".cxt", ".cst"],
}
# Like the game's searchPath: a file asked for in one game folder may live in another.
SEARCH_DIRS = [os.path.join(ROOT, "game", d) for d in ("Movies", "Data", "Plugins")]


def ci_child(folder, name):
    """Return the entry in folder matching name case-insensitively, or None."""
    try:
        entries = os.listdir(folder)
    except OSError:
        return None
    if name in entries:
        return os.path.join(folder, name)
    low = name.lower()
    for e in entries:
        if e.lower() == low:
            return os.path.join(folder, e)
    return None


def resolve(urlpath):
    hit = resolve_exact(urlpath)
    if hit is None and urlpath.lower().startswith("/game/"):
        name = urllib.parse.unquote(urlpath.split("?", 1)[0]).replace("\\", "/").rstrip("/").rsplit("/", 1)[-1]
        for d in SEARCH_DIRS:
            hit = resolve_in(d, [name])
            if hit:
                break
    return hit


def resolve_exact(urlpath):
    path = urllib.parse.unquote(urlpath.split("?", 1)[0].split("#", 1)[0]).replace("\\", "/")
    parts = [p for p in path.split("/") if p not in ("", ".")]
    if ".." in parts:
        return None
    return resolve_in(ROOT, parts)


def resolve_in(cur, parts):
    for i, part in enumerate(parts):
        last = i == len(parts) - 1
        nxt = ci_child(cur, part)
        if nxt is None and last:
            stem, ext = os.path.splitext(part)
            for alt in FALLBACK_EXT.get(ext.lower(), []):
                nxt = ci_child(cur, stem + alt)
                if nxt:
                    break
        if nxt is None:
            return None
        cur = nxt
    return cur


class Handler(http.server.SimpleHTTPRequestHandler):
    def translate_path(self, path):
        hit = resolve(path)
        if hit is None:
            self.log_message("MISS %s", path)
            return os.path.join(ROOT, "__missing__")
        if hit != os.path.join(ROOT, urllib.parse.unquote(path.split("?")[0]).lstrip("/")):
            self.log_message("MAP %s -> %s", path, os.path.relpath(hit, ROOT))
        return hit

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        self.send_header("Access-Control-Allow-Origin", "*")
        super().end_headers()

    def do_PUT(self):
        target = resolve(self.path)
        if target is None:  # new file: resolve the folder, keep the given name
            folder, name = os.path.split(urllib.parse.unquote(self.path).replace("\\", "/").rstrip("/"))
            base = resolve(folder)
            target = os.path.join(base, name) if base else None
        if not target or not os.path.realpath(target).startswith(WRITABLE + os.sep):
            self.send_error(403, "writes only allowed under game/")
            return
        data = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        with open(target, "wb") as f:
            f.write(data)
        self.log_message("WROTE %s (%d bytes)", os.path.relpath(target, ROOT), len(data))
        self.send_response(204)
        self.end_headers()


http.server.SimpleHTTPRequestHandler.extensions_map.update({".wasm": "application/wasm", ".js": "text/javascript"})

if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8642
    os.chdir(ROOT)
    print(f"Serving {ROOT} on http://127.0.0.1:{port}/player/", flush=True)
    http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()

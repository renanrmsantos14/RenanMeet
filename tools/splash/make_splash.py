"""Gera crates/meet-app/assets/splash.webp, a animação do popup de atualização do RenanMeet.

A cena (scene.html: o logo de assets/logo.svg com as barras "falando", ondas e o nome em Inter) é
renderizada quadro a quadro num Chromium headless e vira um WebP animado em cor cheia, no dobro do
tamanho da janela (960x600) e a 30 quadros por segundo. O laço emenda sem salto.

    python3 tools/splash/make_splash.py            # acha o Chromium do Playwright ou o Chrome
    python3 tools/splash/make_splash.py --chrome /caminho/do/chrome --quality 80

Precisa de Pillow com WebP e de um Chrome/Chromium. Prévia ao vivo: abra scene.html servido de uma
pasta que tenha os Inter-*.ttf de assets/fonts (o script faz isso sozinho ao renderizar).
"""

import argparse
import base64
import glob
import http.server
import os
import shutil
import subprocess
import sys
import tempfile
import threading

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "crates", "meet-app", "assets", "splash.webp")
FONTS = ["Inter-ExtraBold.ttf", "Inter-SemiBold.ttf"]


def find_chrome():
    pats = [
        os.path.expanduser("~/.cache/ms-playwright/chromium_headless_shell-*/chrome-linux/headless_shell"),
        os.path.expanduser("~/.cache/ms-playwright/chromium-*/chrome-linux/chrome"),
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    ]
    for p in pats:
        hits = sorted(glob.glob(p))
        if hits:
            return hits[-1]
    return shutil.which("google-chrome") or shutil.which("chromium") or shutil.which("chromium-browser")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=OUT)
    ap.add_argument("--chrome", default=None)
    ap.add_argument("--fps", type=int, default=30)
    ap.add_argument("--scale", type=int, default=2)
    ap.add_argument("--quality", type=int, default=80)
    a = ap.parse_args()
    chrome = a.chrome or find_chrome()
    if not chrome:
        sys.exit("não achei Chrome/Chromium; passe --chrome")

    work = tempfile.mkdtemp(prefix="rm-splash-")
    frames = os.path.join(work, "frames")
    os.makedirs(frames)
    shutil.copy(os.path.join(HERE, "scene.html"), os.path.join(work, "index.html"))
    for f in FONTS:
        shutil.copy(os.path.join(ROOT, "assets", "fonts", f), work)
    done = threading.Event()

    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kw):
            super().__init__(*args, directory=work, **kw)

        def log_message(self, *_):
            pass

        def do_POST(self):
            body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            if self.path.startswith("/frame"):
                i = int(self.path.split("i=")[1])
                with open(os.path.join(frames, f"f{i:03d}.png"), "wb") as fh:
                    fh.write(base64.b64decode(body.split(b",", 1)[1]))
            elif self.path.startswith("/done"):
                done.set()
            self.send_response(200)
            self.send_header("Content-Length", "2")
            self.end_headers()
            self.wfile.write(b"ok")

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    port = srv.server_address[1]
    w, h = 480 * a.scale, 300 * a.scale
    proc = subprocess.Popen([
        chrome, "--headless=new", "--no-first-run", "--hide-scrollbars", f"--user-data-dir={os.path.join(work, 'perfil')}",
        f"--window-size={w},{h}", "--remote-debugging-port=0", f"http://127.0.0.1:{port}/index.html?scale={a.scale}&fps={a.fps}&post=1",
    ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        if not done.wait(timeout=600):
            sys.exit("a cena não terminou em 10 min")
    finally:
        proc.kill()
        srv.shutdown()

    ims = [Image.open(f).convert("RGB") for f in sorted(glob.glob(os.path.join(frames, "f*.png")))]
    os.makedirs(os.path.dirname(a.out), exist_ok=True)
    ims[0].save(a.out, save_all=True, append_images=ims[1:], duration=round(1000 / a.fps), loop=0, quality=a.quality, method=6)
    print(a.out, os.path.getsize(a.out), "bytes,", len(ims), "quadros,", ims[0].size)
    shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())

import json, os, subprocess, time, urllib.request
from pathlib import Path
ROOT = Path.cwd()
env = dict(os.environ)
env.update({"PORT": "18125", "SECRET_KEY": "ui-test-secret", "APOTEK_DB_PATH": str(ROOT / "storage" / "record-pristine.db"), "APOTEK_STORAGE_DIR": str(ROOT / "storage")})
orig = env.get("PATH") or env.get("Path") or ""
env["PATH"] = str(Path.home() / ".cargo" / "bin") + ";" + orig
env["Path"] = env["PATH"]
proc = subprocess.Popen([str(ROOT / "rust" / "app" / "target" / "debug" / "app.exe")], cwd=str(ROOT), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    deadline = time.time() + 60
    while time.time() < deadline:
        try:
            with urllib.request.urlopen("http://127.0.0.1:18125/api/health", timeout=5) as r:
                if r.status == 200:
                    break
        except Exception:
            time.sleep(1)
    for url in ["/ui/", "/ui/ui.js", "/ui/ui_bg.wasm", "/api/docs", "/api/openapi.json", "/api/tidak-ada"]:
        try:
            with urllib.request.urlopen("http://127.0.0.1:18125" + url, timeout=10) as r:
                body = r.read()
                print(url, r.status, r.headers.get_content_type(), len(body), body[:60])
        except Exception as e:
            code = getattr(e, "code", None)
            print(url, "ERR", code, str(e)[:100])
finally:
    subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True)

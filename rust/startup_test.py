import json, os, subprocess, sys, time, urllib.request, urllib.error, urllib.parse
from pathlib import Path
ROOT = Path.cwd()
for suffix in ["", "-wal", "-shm", "-journal"]:
    try:
        (ROOT / "storage" / f"empty-test.db{suffix}").unlink()
    except FileNotFoundError:
        pass
env = dict(os.environ)
env.update({
    "PORT": "18124",
    "SECRET_KEY": "startup-test-secret-key-123456",
    "APOTEK_DB_PATH": str(ROOT / "storage" / "empty-test.db"),
    "APOTEK_STORAGE_DIR": str(ROOT / "storage"),
})
orig = env.get("PATH") or env.get("Path") or ""
env["PATH"] = str(Path.home() / ".cargo" / "bin") + ";" + orig
env["Path"] = env["PATH"]
log = open(ROOT / "rust" / "startup-test.log", "wb")
proc = subprocess.Popen([str(ROOT / "rust" / "app" / "target" / "release" / "app.exe")], cwd=str(ROOT), env=env, stdout=log, stderr=subprocess.STDOUT)
BASE = "http://127.0.0.1:18124"
started = time.time()
ok = False
try:
    while time.time() - started < 540:
        if proc.poll() is not None:
            print("PROCESS EXITED EARLY code", proc.returncode)
            break
        try:
            with urllib.request.urlopen(BASE + "/api/health", timeout=5) as r:
                body = json.loads(r.read().decode())
                if r.status == 200 and body.get("medicines") == 20:
                    ok = True
                    print(f"HEALTH OK after {time.time()-started:.0f}s:", body)
                    break
        except Exception:
            pass
        time.sleep(5)
    if ok:
        data = urllib.parse.urlencode({"username": "admin", "password": "admin123"}).encode()
        req = urllib.request.Request(BASE + "/api/auth/login", data=data, headers={"Content-Type": "application/x-www-form-urlencoded"}, method="POST")
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                b = json.loads(r.read().decode())
                print("LOGIN", r.status, "token?" , bool(b.get("access_token")), "user:", b.get("user", {}).get("username"))
                ok = ok and r.status == 200 and bool(b.get("access_token"))
        except urllib.error.HTTPError as e:
            print("LOGIN FAIL", e.code, e.read().decode()[:200])
            ok = False
    print("STARTUP_TEST", "PASS" if ok else "FAIL", f"{time.time()-started:.0f}s")
finally:
    try:
        subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True)
    except Exception:
        pass
    log.close()
sys.exit(0 if ok else 1)

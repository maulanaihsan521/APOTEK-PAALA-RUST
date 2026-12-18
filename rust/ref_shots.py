import os, sys, time
os.environ["QT_QPA_PLATFORM"] = "offscreen"
sys.path.insert(0, r"C:\Users\lenovo\Music\CAPSTON PITON-rust\desktop")
from pathlib import Path
out = Path(os.environ["TEMP"]) / "opencode" / "refshots"
out.mkdir(parents=True, exist_ok=True)
from PySide6.QtWidgets import QApplication
app = QApplication([])
from app.main import MainWindow, PAGE_META
w = MainWindow()
w.resize(1600, 970)
w.show()

def pump(seconds):
    end = time.time() + seconds
    while time.time() < end:
        app.processEvents()
        time.sleep(0.05)

pump(3)
w.grab().save(str(out / "ref-login.png"))
print("login shot done, shell:", w.shell)
res = w.api.login("admin", "admin123")
print("login result type:", type(res), str(res)[:200])
user = res.get("user") if isinstance(res, dict) else None
if not user:
    user = w.api.me()
print("user:", user)
w._enter_shell(user)
pump(4)
for key in PAGE_META.keys():
    w.shell.navigate(key)
    pump(3)
    fn = out / f"ref-{key}.png"
    w.grab().save(str(fn))
    print("shot", key, fn.stat().st_size if fn.exists() else "MISSING")
print("DONE", out)

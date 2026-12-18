import base64, hashlib, json, os, sqlite3, time
import jwt

DB = r"storage/record-pristine.db"

def hash_pw(pw):
    salt = os.urandom(16)
    d = hashlib.pbkdf2_hmac("sha256", pw.encode(), salt, 210000)
    return "pbkdf2_sha256$210000$%s$%s" % (base64.b64encode(salt).decode(), base64.b64encode(d).decode())

c = sqlite3.connect(DB)
c.execute("update users set password_hash=? where username='admin'", (hash_pw("admin123"),))
c.execute("update users set password_hash=? where username='petugas'", (hash_pw("petugas123"),))
c.commit(); c.close()

SECRET = "record-secret-key-for-rust-port-0001"
now = int(time.time())
def tok(sub, role):
    return jwt.encode({"sub": sub, "role": role, "iat": now, "exp": now + 10*365*86400}, SECRET, algorithm="HS256")

ADMIN = tok("admin", "admin")
PETUGAS = tok("petugas", "petugas")

def H(t): return {"Authorization": "Bearer " + t}
rows = [
 ("00-health", "GET", "/api/health", None, None),
 ("01-app-info", "GET", "/api/app-info", None, None),
 ("02-landing", "GET", "/", None, None),
 ("03-medicines-anon", "GET", "/api/medicines", None, None),
 ("04-login-wrong", "POST", "/api/auth/login", {"Content-Type": "application/x-www-form-urlencoded"}, "username=admin&password=salah"),
 ("05-me-admin", "GET", "/api/auth/me", H(ADMIN), None),
 ("06-medicines", "GET", "/api/medicines?page=1&page_size=5", H(ADMIN), None),
 ("07-medicine-detail", "GET", "/api/medicines/1", H(PETUGAS), None),
 ("08-categories", "GET", "/api/medicines/categories", H(ADMIN), None),
 ("09-sales-list", "GET", "/api/sales?medicine_id=1&page=1&page_size=5", H(ADMIN), None),
 ("10-sales-summary", "GET", "/api/sales/summary?medicine_id=1", H(PETUGAS), None),
 ("11-weather-list", "GET", "/api/weather?start=2025-12-01&end=2025-12-31&page=1&page_size=5", H(ADMIN), None),
 ("12-weather-summary", "GET", "/api/weather/summary?weeks=12", H(PETUGAS), None),
 ("13-inventory", "GET", "/api/inventory", H(ADMIN), None),
 ("14-inventory-summary", "GET", "/api/inventory/summary", H(PETUGAS), None),
 ("15-inventory-movements", "GET", "/api/inventory/movements?medicine_id=1", H(ADMIN), None),
 ("16-dashboard", "GET", "/api/dashboard/overview?weeks=4", H(ADMIN), None),
 ("17-pred-options", "GET", "/api/predictions/options", H(ADMIN), None),
 ("18-pred-latest", "GET", "/api/predictions/latest?medicine_id=1", H(PETUGAS), None),
 ("19-pred-series", "GET", "/api/predictions/series?medicine_id=1&weeks=52", H(ADMIN), None),
 ("20-pred-comparison", "GET", "/api/predictions/comparison?medicine_id=1", H(ADMIN), None),
 ("21-pred-evaluations", "GET", "/api/predictions/evaluations/summary", H(ADMIN), None),
 ("22-pred-model-status", "GET", "/api/predictions/model/status", H(ADMIN), None),
 ("23-procurement-latest", "GET", "/api/procurement/latest", H(PETUGAS), None),
 ("24-procurement-list", "GET", "/api/procurement?page=1&page_size=5", H(ADMIN), None),
 ("25-reports-types", "GET", "/api/reports/types", H(PETUGAS), None),
 ("26-reports-summary", "GET", "/api/reports/summary?type=sales", H(PETUGAS), None),
 ("27-reports-range", "GET", "/api/reports/range", H(ADMIN), None),
 ("28-settings", "GET", "/api/settings", H(ADMIN), None),
 ("29-users-admin", "GET", "/api/users", H(ADMIN), None),
 ("30-users-forbidden", "GET", "/api/users", H(PETUGAS), None),
 ("31-notifications", "GET", "/api/notifications?unread_only=false", H(ADMIN), None),
 ("32-activities", "GET", "/api/activities?page_size=5", H(ADMIN), None),
 ("33-import-history", "GET", "/api/imports/history", H(ADMIN), None),
 ("34-unknown-route", "GET", "/api/tidak-ada", None, None),
 ("35-login-admin", "POST", "/api/auth/login", {"Content-Type": "application/x-www-form-urlencoded"}, "username=admin&password=admin123"),
]
with open(r"rust/app-inputs.jsonl", "w", encoding="utf-8") as f:
    for name, method, path, headers, body in rows:
        o = {"name": name, "method": method, "path": path}
        if headers: o["headers"] = headers
        if body is not None: o["body"] = body
        f.write(json.dumps(o, ensure_ascii=False) + "\n")
print("wrote", len(rows), "inputs; admin token len", len(ADMIN))

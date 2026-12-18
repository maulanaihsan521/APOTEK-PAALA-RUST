import json, os, shutil, subprocess, sys, time, urllib.request, urllib.error, urllib.parse
from pathlib import Path

ROOT = Path.cwd()
for _sfx in ["", "-wal", "-shm", "-journal"]:
    try:
        (ROOT / "storage" / f"verify.db{_sfx}").unlink()
    except FileNotFoundError:
        pass
shutil.copyfile(ROOT / "storage" / "record-pristine.db", ROOT / "storage" / "verify.db")
env = dict(os.environ)
env.update({
    "PORT": "18123",
    "SECRET_KEY": "verify-secret-key-1234567890abcdef",
    "APOTEK_DB_PATH": str(ROOT / "storage" / "verify.db"),
    "APOTEK_STORAGE_DIR": str(ROOT / "storage"),
    "APOTEK_BACKUP_DIR": str(ROOT / "storage" / "verify-backups"),
})
orig_path = env.get("PATH") or env.get("Path") or ""
new_path = str(Path.home() / ".cargo" / "bin") + ";" + orig_path
env["PATH"] = new_path
env["Path"] = new_path
log = open(ROOT / "rust" / "verify-server.log", "wb")
proc = subprocess.Popen([str(ROOT / "rust" / "app" / "target" / "debug" / "app.exe")], cwd=str(ROOT), env=env, stdout=log, stderr=subprocess.STDOUT)
BASE = "http://127.0.0.1:18123"
results = []

def req(method, path, token=None, body=None, form=None):
    data = None
    headers = {}
    if form is not None:
        data = urllib.parse.urlencode(form).encode()
        headers["Content-Type"] = "application/x-www-form-urlencoded"
    elif body is not None:
        data = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = "Bearer " + token
    r = urllib.request.Request(BASE + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(r, timeout=60) as resp:
            raw = resp.read().decode("utf-8", "replace")
            try:
                return resp.status, json.loads(raw)
            except Exception:
                return resp.status, raw
    except urllib.error.HTTPError as e:
        raw = e.read().decode("utf-8", "replace")
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, raw

def check(name, cond, extra=""):
    results.append((name, bool(cond)))
    print(("PASS " if cond else "FAIL ") + name + (f" :: {extra}" if not cond and extra else ""))

try:
    deadline = time.time() + 180
    while True:
        try:
            s, b = req("GET", "/api/health")
            if s == 200:
                break
        except Exception:
            pass
        if time.time() > deadline:
            raise RuntimeError("server not ready")
        time.sleep(1)
    check("health", s == 200 and b.get("medicines") == 20, str(b)[:200])
    s, b = req("POST", "/api/auth/login", form={"username": "admin", "password": "salah"})
    check("login wrong 401", s == 401, str(s))
    s, b = req("POST", "/api/auth/login", form={"username": "admin", "password": "admin123"})
    check("login admin", s == 200 and b.get("access_token"), str(s) + str(b)[:150])
    ADMIN = b["access_token"]
    s, b2 = req("POST", "/api/auth/login", form={"username": "petugas", "password": "petugas123"})
    check("login petugas", s == 200 and b2.get("access_token"), str(s))
    PET = b2["access_token"]
    s, me = req("GET", "/api/auth/me", ADMIN)
    check("me admin", s == 200 and me.get("username") == "admin" and me.get("role") == "admin", str(me)[:150])
    ADMIN_ID = me.get("id")
    s, b = req("GET", "/api/medicines")
    check("medicines anon 401", s == 401, str(s))
    s, b = req("GET", "/api/medicines", "token-palsu")
    check("medicines bad token 401", s == 401, str(s))
    s, b = req("GET", "/api/dashboard/overview?weeks=12", ADMIN)
    check("dashboard weeks12", s == 200 and b.get("period", {}).get("weeks") == 12, str(s) + str(b)[:150])
    payload = {"code": "TEST-RS-001", "name": "Obat Uji Rust 5mg", "category": "Uji", "unit": "Strip", "price": 1500, "min_stock": 40, "safety_stock": 60, "purchase_unit": "Box", "is_priority": False, "system_stock": 10, "physical_stock": 12}
    s, b = req("POST", "/api/medicines", PET, payload)
    check("create medicine petugas 403", s == 403, str(s))
    s, b = req("POST", "/api/medicines", ADMIN, payload)
    check("create medicine", s == 201 and b.get("code") == "TEST-RS-001", str(s) + str(b)[:200])
    MED_ID = b.get("id")
    s, b = req("POST", "/api/medicines", ADMIN, payload)
    check("create medicine duplicate 409", s == 409, str(s))
    s, b = req("GET", f"/api/medicines/{MED_ID}", PET)
    check("medicine detail", s == 200 and b.get("id") == MED_ID, str(s))
    s, b = req("PUT", f"/api/medicines/{MED_ID}", ADMIN, {"name": "Obat Uji Rust Diubah"})
    check("update medicine", s == 200 and b.get("name") == "Obat Uji Rust Diubah", str(s) + str(b)[:150])
    s, b = req("DELETE", f"/api/medicines/{MED_ID}", ADMIN)
    check("delete medicine", s == 200, str(s))
    s, b = req("GET", "/api/medicines?include_inactive=true", ADMIN)
    check("medicine inactive listed", s == 200 and any(x.get("id") == MED_ID for x in b), str(s))
    sale_payload = {"transaction_code": "TEST-SALE-RS-001", "sale_date": "2025-12-30", "medicine_id": 1, "quantity": 10, "unit_price": 0}
    s, b = req("POST", "/api/sales", PET, sale_payload)
    check("create sale total from price", s == 201 and b.get("total_price") == 4500, str(s) + str(b)[:200])
    SALE_ID = b.get("id")
    s, b = req("POST", "/api/sales", PET, sale_payload)
    check("create sale duplicate 409", s == 409, str(s))
    s, b = req("GET", "/api/sales?q=TEST-SALE-RS-001", ADMIN)
    check("sales list q", s == 200 and b.get("total") == 1, str(b)[:150])
    s, b = req("GET", "/api/sales/summary?medicine_id=1", PET)
    check("sales summary", s == 200 and b.get("transactions", 0) >= 1, str(b)[:150])
    s, b = req("PUT", f"/api/sales/{SALE_ID}", PET, {"quantity": 5})
    check("update sale recomputes total", s == 200 and b.get("total_price") == 2250, str(s) + str(b)[:150])
    s, b = req("DELETE", f"/api/sales/{SALE_ID}", PET)
    check("delete sale", s == 200, str(s))
    s, b = req("GET", f"/api/sales/{SALE_ID}", ADMIN)
    check("sale gone 404", s == 404, str(s))
    wx = {"weather_date": "2030-01-15", "temperature": 25.0, "rainfall": 10.0, "humidity": 80.0}
    s, b = req("POST", "/api/weather", PET, wx)
    check("create weather petugas 403", s == 403, str(s))
    s, b = req("POST", "/api/weather", ADMIN, wx)
    check("create weather", s == 201 and b.get("weather_date") == "2030-01-15", str(s) + str(b)[:150])
    WXID = b.get("id")
    s, b = req("POST", "/api/weather", ADMIN, wx)
    check("create weather duplicate 409", s == 409, str(s))
    s, b = req("GET", "/api/weather?start=2030-01-15&end=2030-01-15", ADMIN)
    check("weather list range", s == 200 and b.get("total") == 1, str(b)[:150])
    s, b = req("PUT", f"/api/weather/{WXID}", ADMIN, {"temperature": 26.5})
    check("update weather", s == 200, str(s))
    s, b = req("GET", "/api/weather/summary?weeks=12", PET)
    check("weather summary", s == 200 and b.get("daily_count", 0) > 3000, str(b)[:150])
    s, b = req("DELETE", f"/api/weather/{WXID}", ADMIN)
    check("delete weather", s == 200, str(s))
    s, b = req("POST", "/api/inventory/2/adjust", PET, {"system_stock": 999, "physical_stock": 999, "change_type": "koreksi", "note": "penyesuaian uji rust"})
    check("inventory adjust", s == 200 and b.get("physical_stock") == 999, str(s) + str(b)[:150])
    s, b = req("GET", "/api/inventory/movements?medicine_id=2", ADMIN)
    check("inventory movements", s == 200 and b.get("total", 0) >= 1 and b["items"][0].get("stock_after") == 999, str(b)[:150])
    s, b = req("GET", "/api/inventory/2/history", ADMIN)
    check("medicine history", s == 200 and len(b) >= 1 and b[0].get("stock_after") == 999, str(b)[:150])
    s, b = req("GET", "/api/inventory/summary", PET)
    check("inventory summary", s == 200 and b.get("total_units", 0) > 0, str(b)[:150])
    s, b = req("POST", "/api/inventory/999999/adjust", PET, {"change_type": "koreksi", "note": "obat tidak ada"})
    check("inventory adjust 404", s == 404, str(s))
    s, b = req("GET", "/api/users", PET)
    check("users petugas 403", s == 403, str(s))
    s, b = req("POST", "/api/users", ADMIN, {"username": "tester_rs", "full_name": "Tester Rust", "email": "tester@example.local", "password": "tester123", "role": "petugas"})
    check("create user", s == 201 and b.get("username") == "tester_rs", str(s) + str(b)[:150])
    USER_ID = b.get("id")
    s, b = req("POST", "/api/users", ADMIN, {"username": "tester_rs", "full_name": "Tester Rust", "password": "tester123", "role": "petugas"})
    check("create user duplicate 409", s == 409, str(s))
    s, b = req("POST", "/api/auth/login", form={"username": "tester_rs", "password": "tester123"})
    check("login new user", s == 200 and b.get("access_token"), str(s))
    TESTER = b["access_token"]
    s, b = req("PUT", f"/api/users/{USER_ID}", ADMIN, {"full_name": "Tester Rust Diubah"})
    check("update user", s == 200 and b.get("full_name") == "Tester Rust Diubah", str(b)[:150])
    s, b = req("PUT", f"/api/users/{ADMIN_ID}", ADMIN, {"is_active": False})
    check("self deactivate 400", s == 400, str(s))
    s, b = req("POST", "/api/auth/change-password", TESTER, {"old_password": "salah", "new_password": "newpass123"})
    check("change password wrong old 400", s == 400, str(s))
    s, b = req("POST", "/api/auth/change-password", TESTER, {"old_password": "tester123", "new_password": "newpass123"})
    check("change password", s == 200, str(s) + str(b)[:120])
    s, b = req("POST", "/api/auth/login", form={"username": "tester_rs", "password": "newpass123"})
    check("login changed password", s == 200, str(s))
    TESTER = b.get("access_token", TESTER)
    s, b = req("POST", "/api/auth/logout", TESTER, {})
    check("logout", s == 200, str(s))
    s, b = req("DELETE", f"/api/users/{USER_ID}", ADMIN)
    check("delete user", s == 200, str(s))
    s, b = req("GET", "/api/notifications?unread_only=true", PET)
    check("notifications list", s == 200 and isinstance(b.get("unread"), int), str(b)[:150])
    first_id = b["items"][0]["id"] if b.get("items") else None
    if first_id:
        s, b = req("POST", f"/api/notifications/{first_id}/read", PET, {})
        check("notification read", s == 200, str(s))
    s, b = req("POST", "/api/notifications/999999/read", PET, {})
    check("notification read 404", s == 404, str(s))
    s, b = req("POST", "/api/notifications/read-all", ADMIN, {})
    check("notifications read-all", s == 200, str(s))
    s, b = req("GET", "/api/activities?page_size=5", ADMIN)
    check("activities", s == 200 and 0 < len(b.get("items", [])) <= 5, str(b)[:150])
    s, b = req("GET", "/api/settings", ADMIN)
    check("settings", s == 200 and "database" in b and "model" in b, str(b)[:150])
    s, b = req("PUT", "/api/settings/display", PET, {"theme": "dark"})
    check("settings display", s == 200 and b.get("theme") == "dark", str(s) + str(b)[:120])
    s, b = req("PUT", "/api/settings/profile", PET, {"full_name": "Petugas Uji"})
    check("settings profile", s == 200, str(s))
    s, b = req("PUT", "/api/settings/model", PET, {})
    check("settings model petugas 403", s == 403, str(s))
    s, b = req("PUT", "/api/settings/model", ADMIN, {"n_estimators": 32})
    check("settings model update", s == 200 and b.get("model", {}).get("n_estimators") == 32, str(b)[:150])
    s, b = req("GET", "/api/app-info")
    check("app-info", s == 200 and "Random Forest" in " ".join(b.get("technology", [])), str(b)[:120])
    s, b = req("POST", "/api/settings/database/backup", PET, {})
    check("backup petugas 403", s == 403, str(s))
    s, b = req("POST", "/api/settings/database/backup", ADMIN, {})
    check("backup admin", s == 200 and str(b.get("file", "")).endswith(".db"), str(s) + str(b)[:150])
    BF = b.get("file")
    s, b = req("GET", "/api/settings/database/backups", ADMIN)
    check("backups list", s == 200 and any(r.get("name") == BF for r in b), str(b)[:150])
    s, b = req("GET", "/api/predictions/latest?medicine_id=1", PET)
    check("pred latest stored", s == 200 and b.get("available") is True and len(b.get("forecast", [])) >= 1, str(b)[:120])
    s, b = req("GET", "/api/predictions/options", ADMIN)
    check("pred options 20", s == 200 and len(b) == 20, str(len(b) if isinstance(b, list) else b)[:80])
    s, b = req("GET", "/api/predictions/comparison?medicine_id=1", ADMIN)
    check("pred comparison", s == 200 and len(b) >= 1, str(b)[:120])
    s, b = req("GET", "/api/predictions/evaluations/summary", ADMIN)
    check("pred evaluations", s == 200 and any(r.get("model_name") == "random_forest" for r in b), str(b)[:120])
    s, b = req("GET", "/api/predictions/model/status", ADMIN)
    check("pred model status", s == 200 and b.get("ready") is True, str(b)[:120])
    s, b = req("GET", "/api/predictions/series?medicine_id=1&weeks=52", ADMIN)
    check("pred series", s == 200 and b.get("available") is True and len(b.get("history", [])) == 52, str(b)[:120])
    s, b = req("GET", "/api/procurement/latest", PET)
    check("procurement latest", s == 200 and b.get("available") is True and b["items"][0].get("category"), str(b)[:150])
    s, b = req("GET", "/api/reports/types", PET)
    check("reports types", s == 200 and len(b) == 6, str(b)[:120])
    s, b = req("GET", "/api/reports/summary?type=sales", PET)
    check("reports summary sales", s == 200 and b.get("title") == "Laporan Penjualan" and len(b.get("rows", [])) >= 1, str(b)[:120])
    s, b = req("GET", "/api/reports/summary?type=tidak-ada", ADMIN)
    check("reports invalid type 400", s == 400, str(s))
    s, b = req("POST", "/api/procurement/generate", PET, {"period_weeks": 4})
    check("procurement generate", s == 201 and str(b.get("code", "")).startswith("PRC-") and len(b.get("items", [])) >= 1, str(s) + str(b)[:200])
    REC_ID = b.get("id")
    ITEM0 = b["items"][0] if b.get("items") else {}
    s, b = req("GET", f"/api/procurement/{REC_ID}", PET)
    check("procurement detail", s == 200 and b.get("id") == REC_ID, str(s))
    s, b = req("PATCH", f"/api/procurement/{REC_ID}/items/{ITEM0.get('id')}", ADMIN, {"final_qty": 1, "reason": "alasan uji rust"})
    _it = [i for i in b.get("items", []) if i.get("id") == ITEM0.get("id")] if isinstance(b, dict) else []
    check("procurement edit item", s == 200 and _it and _it[0].get("final_qty") == 1 and _it[0].get("adjustment_reason") == "alasan uji rust", str(s) + str(b)[:200])
    s, b = req("POST", f"/api/procurement/{REC_ID}/approve", PET, {})
    check("procurement approve petugas 403", s == 403, str(s))
    s, b = req("POST", f"/api/procurement/{REC_ID}/approve", ADMIN, {})
    check("procurement approve", s == 200 and b.get("status") == "approved", str(s) + str(b)[:150])
    s, b = req("POST", f"/api/procurement/{REC_ID}/approve", ADMIN, {})
    check("procurement approve again 400", s == 400, str(s))
    s, b = req("POST", "/api/procurement/generate", PET, {"period_weeks": 4})
    REC2 = b.get("id")
    s, b = req("POST", f"/api/procurement/{REC2}/cancel", ADMIN, {})
    check("procurement cancel", s == 200 and b.get("status") == "cancelled", str(s) + str(b)[:150])
    s, b = req("GET", f"/api/procurement/{REC_ID}/export?fmt=csv", PET)
    check("procurement export csv", s == 200 and "Nama Obat" in str(b), str(s) + str(b)[:120])
    s, b = req("GET", f"/api/procurement/{REC_ID}/export?fmt=xlsx", PET)
    check("procurement export xlsx", s == 200 and str(b)[:2] == "PK", str(s))
    s, b = req("GET", f"/api/procurement/{REC_ID}/export?fmt=pdf", PET)
    check("procurement export pdf", s == 200 and "%PDF" in str(b)[:10], str(s))
    for rt in ["demand", "prediction", "model_evaluation", "stock", "procurement"]:
        s, b = req("GET", f"/api/reports/summary?type={rt}", PET)
        check(f"reports summary {rt}", s == 200 and "rows" in b, str(s) + str(b)[:120])
    s, b = req("GET", "/api/reports/export?type=sales&fmt=csv", ADMIN)
    check("reports export csv", s == 200 and "Nama Obat" in str(b), str(s))
    s, b = req("GET", "/api/reports/export?type=sales&fmt=pdf", ADMIN)
    check("reports export pdf", s == 200 and "%PDF" in str(b)[:10], str(s))
    s, b = req("GET", "/api/reports/export?type=sales&fmt=xlsx", ADMIN)
    check("reports export xlsx", s == 200 and str(b)[:2] == "PK", str(s))
    s, b = req("GET", "/api/reports/export?type=sales&fmt=bad", ADMIN)
    check("reports export bad fmt 400", s == 400, str(s))
    s, b = req("GET", "/api/sales/export?fmt=csv", ADMIN)
    check("sales export csv", s == 200 and "ID Transaksi" in str(b), str(s))
    s, b = req("GET", "/api/sales/export?fmt=xlsx", ADMIN)
    check("sales export xlsx", s == 200 and str(b)[:2] == "PK", str(s))
    s, b = req("GET", "/api/weather/export?fmt=csv", ADMIN)
    check("weather export csv", s == 200 and "Suhu" in str(b), str(s))
    s, b = req("GET", "/api/inventory/export?fmt=csv", ADMIN)
    check("inventory export csv", s == 200 and "Kode Obat" in str(b), str(s))
    s, b = req("GET", "/api/predictions/latest?medicine_id=1", ADMIN)
    RUN_ID = b.get("run_id")
    s, b = req("GET", f"/api/predictions/{RUN_ID}/export?fmt=csv", ADMIN)
    check("prediction export csv", s == 200 and "Prediksi (unit)" in str(b), str(s) + str(b)[:120])
    s, b = req("GET", f"/api/predictions/{RUN_ID}/export?fmt=pdf", ADMIN)
    check("prediction export pdf", s == 200 and "%PDF" in str(b)[:10], str(s))
    s, b = req("GET", f"/api/predictions/{RUN_ID}/export?fmt=xlsx", ADMIN)
    check("prediction export xlsx", s == 200 and str(b)[:2] == "PK", str(s))
    def multipart_req(path, token, fields, file_field, file_name, file_bytes, ctype):
        import uuid as _uuid
        boundary = "----verify" + _uuid.uuid4().hex
        parts = []
        for k, v in fields.items():
            parts.append(f"--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n".encode())
        parts.append(f"--{boundary}\r\nContent-Disposition: form-data; name=\"{file_field}\"; filename=\"{file_name}\"\r\nContent-Type: {ctype}\r\n\r\n".encode() + file_bytes + b"\r\n")
        parts.append(f"--{boundary}--\r\n".encode())
        data = b"".join(parts)
        headers = {"Content-Type": f"multipart/form-data; boundary={boundary}"}
        if token:
            headers["Authorization"] = "Bearer " + token
        r = urllib.request.Request(BASE + path, data=data, headers=headers, method="POST")
        try:
            with urllib.request.urlopen(r, timeout=60) as resp:
                raw = resp.read().decode("utf-8", "replace")
                try:
                    return resp.status, json.loads(raw)
                except Exception:
                    return resp.status, raw
        except urllib.error.HTTPError as e:
            raw = e.read().decode("utf-8", "replace")
            try:
                return e.code, json.loads(raw)
            except Exception:
                return e.code, raw
        except Exception as e:
            return 0, str(e)
    s, b = req("GET", "/api/imports/template/sales", ADMIN)
    check("import template sales", s == 200 and "," in str(b), str(s) + str(b)[:100])
    s, b = req("GET", "/api/imports/template/tidak-ada", ADMIN)
    check("import template unknown 404", s == 404, str(s))
    csv_sales = "Tanggal,Kode Obat,Jumlah,Harga Satuan\n2025-12-30,40100,5,450\n2025-12-30,XXXX,5,450\nbad-date,40100,abc,450\n".encode()
    s, b = multipart_req("/api/imports/preview", ADMIN, {"import_type": "sales"}, "file", "sales.csv", csv_sales, "text/csv")
    check("import preview csv", s == 200 and b.get("total_rows") == 3 and b.get("valid_preview") == 1 and len(b.get("error_preview", [])) == 2, str(s) + str(b)[:250])
    FTOKEN = b.get("file_token") if isinstance(b, dict) else None
    MAPJ = json.dumps(b.get("mapping", {})) if isinstance(b, dict) else "{}"
    s, b = multipart_req("/api/imports/commit", ADMIN, {"file_token": FTOKEN or "", "import_type": "sales", "mapping_json": MAPJ, "skip_duplicates": "true"}, "file", "x.csv", b"", "text/csv")
    check("import commit sales", s == 200 and b.get("inserted") == 1 and b.get("skipped") == 2, str(s) + str(b)[:250])
    s, b = req("GET", "/api/sales?q=IMP-", ADMIN)
    check("imported sale listed", s == 200 and b.get("total", 0) >= 1, str(b)[:150])
    s, b = multipart_req("/api/imports/preview", ADMIN, {"import_type": "sales"}, "file", "sales.txt", csv_sales, "text/plain")
    check("import preview bad ext 400", s == 400, str(s))
    try:
        import io as _io
        from openpyxl import Workbook as _WB
        _wb = _WB()
        _ws = _wb.active
        _ws.append(["Tanggal", "Kode Obat", "Jumlah", "Harga Satuan"])
        _ws.append(["2031-02-01", "40100", 7, 450])
        _buf = _io.BytesIO()
        _wb.save(_buf)
        s, b = multipart_req("/api/imports/preview", ADMIN, {"import_type": "sales"}, "file", "sales.xlsx", _buf.getvalue(), "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
        check("import preview xlsx", s == 200 and b.get("valid_preview") == 1, str(s) + str(b)[:250])
    except Exception as ex:
        check("import preview xlsx", False, repr(ex))
    csv_wx = "Tanggal,Suhu,Curah Hujan,Kelembapan\n2031-01-01,25,10,80\n".encode()
    s, b = multipart_req("/api/imports/preview", ADMIN, {"import_type": "weather"}, "file", "wx.csv", csv_wx, "text/csv")
    check("import preview weather", s == 200 and b.get("valid_preview") == 1, str(s) + str(b)[:200])
    FTOKEN2 = b.get("file_token") if isinstance(b, dict) else ""
    MAPJ2 = json.dumps(b.get("mapping", {})) if isinstance(b, dict) else "{}"
    s, b = multipart_req("/api/imports/commit", ADMIN, {"file_token": FTOKEN2 or "", "import_type": "weather", "mapping_json": MAPJ2, "skip_duplicates": "true"}, "file", "x.csv", b"", "text/csv")
    check("import commit weather", s == 200 and b.get("inserted") == 1, str(s) + str(b)[:200])
    s, b = req("POST", "/api/weather/bmkg/banjar", ADMIN, {})
    check("bmkg endpoint responds", s in (200, 404, 502), f"status={s} body={str(b)[:120]}")
    db_bytes = (ROOT / "storage" / "verify.db").read_bytes()
    s, b = multipart_req("/api/settings/database/restore?confirm=true", PET, {}, "file", "restore.db", db_bytes, "application/octet-stream")
    check("restore petugas 403", s == 403, str(s))
    s, b = multipart_req("/api/settings/database/restore", ADMIN, {}, "file", "restore.db", db_bytes, "application/octet-stream")
    check("restore without confirm 400", s == 400, str(s))
    s, b = multipart_req("/api/settings/database/restore?confirm=true", ADMIN, {}, "file", "restore.db", db_bytes[:1000], "application/octet-stream")
    check("restore small file 400", s == 400, str(s))
    s, b = multipart_req("/api/settings/database/restore?confirm=true", ADMIN, {}, "file", "restore.db", db_bytes, "application/octet-stream")
    check("restore valid db", s == 200 and "backup_before_restore" in str(b), str(s) + str(b)[:200])
    s, b = req("PUT", "/api/settings/model", ADMIN, {"n_estimators": 8})
    check("settings model small trees", s == 200 and b.get("model", {}).get("n_estimators") == 8, str(s) + str(b)[:120])
    s, b = req("POST", "/api/predictions/run", PET, {"medicine_id": 1, "horizon_weeks": 4})
    check("pred run retrain", s == 200 and b.get("run_id") and len(b.get("forecast", [])) == 4 and "random_forest" in b.get("metrics", {}), str(s) + str(b)[:250])
    s, b = req("POST", "/api/predictions/run", PET, {"medicine_id": 1, "horizon_weeks": 4, "model_name": "linear_regression"})
    check("pred run linear", s == 200 and b.get("model_name") == "linear_regression", str(s) + str(b)[:200])
    s, b = req("POST", "/api/predictions/run", PET, {"medicine_id": 999999})
    check("pred run medicine 404", s == 404, str(s))
    s, b = req("POST", "/api/predictions/run", PET, {"medicine_id": 1, "horizon_weeks": 3})
    check("pred run horizon 422", s == 422, str(s))
    s, b = req("POST", "/api/predictions/train-all", PET, {})
    check("pred train-all petugas 403", s == 403, str(s))
    s, b = req("POST", "/api/predictions/train-all", ADMIN, {})
    check("pred train-all", s == 200 and b.get("trained", 0) >= 20 and b.get("failed") == [], str(s) + str(b)[:250])
    s, b = req("GET", "/")
    check("landing", s == 200 and "<html" in str(b).lower(), str(s))
finally:
    passed = sum(1 for _, ok in results if ok)
    print(f"RESULT {passed}/{len(results)} checks passed")
    try:
        subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True)
    except Exception:
        proc.kill()
    log.close()
    sys.exit(0 if passed == len(results) else 1)

"""Ambil cuaca harian historis untuk Apotek Pahala (Banjarnegara).

Sumber: Open-Meteo Archive API (ERA5) — tanpa kunci API.
Variabel: suhu rata-rata 2m (°C), curah hujan harian (mm),
kelembapan relatif 2m rata-rata (%).

Contoh:
    python scripts/fetch_weather.py
    python scripts/fetch_weather.py --start 2017-08-01 --end 2025-12-31
"""
from __future__ import annotations

import argparse
import csv
import json
import time
import urllib.parse
import urllib.request
from datetime import date, timedelta
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_OUT = ROOT / "datasets" / "cuaca_banjarnegara_harian.csv"
API_URL = "https://archive-api.open-meteo.com/v1/archive"


def _chunks(start: date, end: date):
    cursor = start
    while cursor <= end:
        year_end = date(cursor.year, 12, 31)
        chunk_end = min(year_end, end)
        yield cursor, chunk_end
        cursor = chunk_end + timedelta(days=1)


def fetch_chunk(lat: float, lon: float, start: date, end: date) -> list[dict]:
    params = {
        "latitude": lat,
        "longitude": lon,
        "start_date": start.isoformat(),
        "end_date": end.isoformat(),
        "daily": "temperature_2m_mean,precipitation_sum,relative_humidity_2m_mean",
        "timezone": "Asia/Jakarta",
    }
    url = API_URL + "?" + urllib.parse.urlencode(params)
    last_exc = None
    for attempt in range(3):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": "ApotekPahala/1.0"})
            with urllib.request.urlopen(request, timeout=120) as response:
                payload = json.loads(response.read().decode("utf-8"))
            break
        except Exception as exc:  # noqa: BLE001
            last_exc = exc
            time.sleep(2 * (attempt + 1))
    else:
        raise RuntimeError(f"Gagal mengambil cuaca {start}..{end}: {last_exc}") from last_exc
    daily = payload.get("daily") or {}
    rows = []
    times = daily.get("time", [])
    temps = daily.get("temperature_2m_mean", [])
    rains = daily.get("precipitation_sum", [])
    hums = daily.get("relative_humidity_2m_mean", [])
    for day, temp, rain, hum in zip(times, temps, rains, hums):
        if temp is None or rain is None or hum is None:
            continue
        rows.append({
            "weather_date": day,
            "temperature": round(float(temp), 2),
            "rainfall": round(float(rain), 2),
            "humidity": round(float(hum), 2),
        })
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description="Ambil cuaca harian Banjarnegara (Open-Meteo ERA5)")
    parser.add_argument("--latitude", type=float, default=-7.3956)
    parser.add_argument("--longitude", type=float, default=109.6983)
    parser.add_argument("--start", default="2017-08-01")
    parser.add_argument("--end", default="2026-12-31")
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    args = parser.parse_args()

    start = date.fromisoformat(args.start)
    # ERA5 tertinggal beberapa hari; batasi akhir ke hari aman agar tidak 400.
    safe_end = date.today() - timedelta(days=5)
    end = min(date.fromisoformat(args.end), safe_end)
    merged: dict[str, dict] = {}
    for chunk_start, chunk_end in _chunks(start, end):
        rows = fetch_chunk(args.latitude, args.longitude, chunk_start, chunk_end)
        for row in rows:
            merged[row["weather_date"]] = row
        print(f"{chunk_start}..{chunk_end}: {len(rows)} baris")
    ordered = [merged[key] for key in sorted(merged)]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=["weather_date", "temperature", "rainfall", "humidity"])
        writer.writeheader()
        writer.writerows(ordered)
    print(f"Ditulis {len(ordered)} baris ke {args.out}")
    if ordered:
        print(f"Rentang: {ordered[0]['weather_date']} .. {ordered[-1]['weather_date']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

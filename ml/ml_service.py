import os, sys, json, time, sqlite3, subprocess, joblib
from datetime import datetime
import pandas as pd
from fastapi import FastAPI
from pydantic import BaseModel

app = FastAPI(title="Thermo ML Sidecar")
BASE_DIR = os.path.dirname(__file__)
MODEL_PATH = os.path.join(BASE_DIR, "rework_risk_model.joblib")
DB_PATH = "/home/zach/projects/thermo_rs/thermo_rs.db"

def load_bundle():
    if not os.path.exists(MODEL_PATH):
        return None, 0
    obj = joblib.load(MODEL_PATH)
    if isinstance(obj, dict) and "pipeline" in obj:
        return obj["pipeline"], int(obj.get("n_samples", 20))
    return obj, 20

model, n_samples = load_bundle()

class PieceQuery(BaseModel):
    width: float
    height: float
    quantity: int = 1
    color: str = "White"
    part_type: str = "Door"
    wood_grain: bool = False
    is_slab: bool = False
    is_hamper: bool = False
    thermofoil_ready_date: str = ""
    installation_date: str = ""
    job_total_pcs: int = 1
    job_total_sqft: float = 0.0

def read_store():
    conn = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
    row = conn.execute("SELECT payload_json FROM store_snapshot WHERE id = 1").fetchone()
    conn.close()
    return json.loads(row[0]) if row else {}

def calc_turnaround_days(ready_str: str, install_str: str):
    try:
        if not ready_str or not install_str:
            return None
        d1 = datetime.strptime(ready_str.strip()[:10], "%Y-%m-%d")
        d2 = datetime.strptime(install_str.strip()[:10], "%Y-%m-%d")
        return (d2 - d1).days
    except Exception:
        return None

@app.post("/predict")
def predict_risk(p: PieceQuery):
    area_sqft = (p.width * p.height) / 144.0
    tdays = calc_turnaround_days(p.thermofoil_ready_date, p.installation_date)
    tdays_num = float(tdays) if tdays is not None else -1.0
    tot_sqft = p.job_total_sqft if p.job_total_sqft > 0 else (area_sqft * p.quantity)
    reasons, warnings = ["Base shop rate (~7%)"], []

    if tdays is not None and tdays < 7:
        if tdays < 0:
            warnings.append(f"Install date is {abs(tdays)} day(s) BEFORE Received Date!")
        else:
            warnings.append(f"Tight turnaround ({tdays} day(s) from Received Date to Install): pushing jobs out under 7 days increases Go Back risk.")
    if tot_sqft > 120.0 or p.job_total_pcs >= 40:
        warnings.append(f"Large batch ({p.job_total_pcs} pcs / {round(tot_sqft, 1)} sq ft): allow extra QC buffer.")

    base_prior = 0.07
    if model is not None:
        df = pd.DataFrame([{
            "width": p.width, "height": p.height, "area_sqft": area_sqft,
            "quantity": p.quantity, "color": p.color, "part_type": p.part_type,
            "wood_grain": int(p.wood_grain), "is_slab": int(p.is_slab), "is_hamper": int(p.is_hamper),
            "turnaround_days": tdays_num, "job_total_pcs": p.job_total_pcs, "job_total_sqft": tot_sqft,
        }])
        try:
            raw_rf = float(model.predict_proba(df)[0][1])
            weight = min(1.0, max(0.15, n_samples / 120.0))
            prob = (weight * raw_rf) + ((1.0 - weight) * base_prior)
            source = f"RandomForest ({n_samples} pcs)"
            if raw_rf >= 0.35:
                reasons.append(f"Historical pattern match ({round(raw_rf * 100)}% raw RF)")
        except Exception:
            prob, source = base_prior, "RetrainNeeded"
    else:
        prob, source = base_prior, "CalibratedBaseline"

    if area_sqft > 6.5:
        prob += 0.14
        reasons.append(f"Oversized surface ({round(area_sqft, 1)} sq ft)")
    if p.is_slab and p.wood_grain:
        prob += 0.10
        reasons.append("Wood-grain slab sensitivity")
    if p.is_hamper:
        prob += 0.07
        reasons.append("Hamper cutout geometry")
    if tdays is not None and tdays < 7:
        prob += 0.28 if tdays < 3 else 0.18
        reasons.append(f"Rushed turnaround ({tdays}d < 7d)")

    prob = min(0.96, max(0.02, prob))
    level = "HIGH" if prob >= 0.45 else ("MEDIUM" if prob >= 0.22 else "LOW")
    return {"risk_pct": round(prob * 100.0, 1), "risk_level": level, "source": source, "turnaround_days": tdays, "reasons": reasons, "warnings": warnings}

@app.post("/retrain")
def retrain_model():
    global model, n_samples
    script = os.path.join(BASE_DIR, "train_and_predict.py")
    proc = subprocess.run([sys.executable, script], capture_output=True, text=True)
    if proc.returncode != 0:
        return {"ok": False, "error": proc.stderr.strip() or proc.stdout.strip()}
    model, n_samples = load_bundle()
    return {"ok": True, "loaded": model is not None, "output": proc.stdout.strip()}

@app.get("/forecast")
def inventory_and_demand_forecast():
    st = read_store()
    logs, inv, jobs = st.get("run_logs", []), st.get("inventory", []), st.get("jobs", [])
    now_ms = int(time.time() * 1000)
    span_days = max(1.0, (now_ms - min(int(l.get("timestamp_ms", now_ms)) for l in logs)) / 86_400_000.0) if logs else 14.0

    sqft_by_color, total_sqft_logged, total_tables_logged = {}, 0.0, 0
    for l in logs:
        sf = float(l.get("sq_ft", 0.0))
        col = str(l.get("color", "")).strip().lower()
        sqft_by_color[col] = sqft_by_color.get(col, 0.0) + sf
        total_sqft_logged += sf
        total_tables_logged += int(l.get("tables_count", 0))

    open_demand_sqft, total_open_sqft = {}, 0.0
    for j in jobs:
        if j.get("status") not in ("active", "rework_required"):
            continue
        for p in j.get("pieces", []):
            rem = max(0, int(p.get("quantity", 0)) - int(p.get("completed_qty", 0)))
            if rem <= 0:
                continue
            sf = ((float(p.get("width", 0)) * float(p.get("height", 0))) / 144.0) * rem
            col = str(p.get("color", "")).strip().lower()
            open_demand_sqft[col] = open_demand_sqft.get(col, 0.0) + sf
            total_open_sqft += sf

    items_out = []
    for iv in inv:
        cat, name, qty, unit = str(iv.get("category", "")).lower(), str(iv.get("name", "")), float(iv.get("quantity", 0.0)), str(iv.get("unit", "")).lower()
        daily_burn, committed_need = 0.0, 0.0
        if cat == "mdf sheets":
            daily_burn = (total_sqft_logged / 32.0) / span_days
            committed_need = total_open_sqft / 32.0
        elif cat == "thermofoil rolls":
            nlow = name.lower()
            matched_sf = sum(sf for c, sf in sqft_by_color.items() if c and (c == nlow or c in nlow))
            open_sf = sum(sf for c, sf in open_demand_sqft.items() if c and (c == nlow or c in nlow))
            yds_per_day = ((matched_sf / 22.0) * 3.0) / span_days
            yds_needed = (open_sf / 22.0) * 3.0
            is_yds = ("yd" in unit or "yard" in unit)
            daily_burn = yds_per_day if is_yds else (yds_per_day / 100.0)
            committed_need = yds_needed if is_yds else (yds_needed / 100.0)
        days_left = round(qty / daily_burn, 1) if daily_burn > 1e-5 else None
        shortfall = round(max(0.0, committed_need - qty), 2)
        items_out.append({"name": name, "category": iv.get("category", ""), "on_hand": round(qty, 2), "unit": iv.get("unit", ""), "daily_burn": round(daily_burn, 3), "days_left": days_left, "open_jobs_need": round(committed_need, 2), "shortfall": shortfall})

    avg_sqft_per_table = round(total_sqft_logged / total_tables_logged, 1) if total_tables_logged > 0 else 22.0
    est_tables_for_open = round(total_open_sqft / avg_sqft_per_table, 1) if avg_sqft_per_table > 0 else 0.0
    return {"open_jobs_sqft": round(total_open_sqft, 1), "est_tables_for_open_jobs": est_tables_for_open, "avg_sqft_per_table": avg_sqft_per_table, "items": items_out}

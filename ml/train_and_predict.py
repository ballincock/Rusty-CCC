import os
import json
import sqlite3
from datetime import datetime
import pandas as pd
from sklearn.ensemble import RandomForestClassifier
from sklearn.preprocessing import OneHotEncoder
from sklearn.compose import ColumnTransformer
from sklearn.pipeline import Pipeline
import joblib

DB_PATH = "/home/zach/projects/thermo_rs/thermo_rs.db"
MODEL_OUT = os.path.join(os.path.dirname(__file__), "rework_risk_model.joblib")

def parse_turnaround_days(ready_str: str, install_str: str) -> float:
    try:
        if not ready_str or not install_str:
            return -1.0
        d1 = datetime.strptime(ready_str.strip()[:10], "%Y-%m-%d")
        d2 = datetime.strptime(install_str.strip()[:10], "%Y-%m-%d")
        return float((d2 - d1).days)
    except Exception:
        return -1.0

def load_shop_data():
    conn = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
    row = conn.execute("SELECT payload_json FROM store_snapshot WHERE id = 1").fetchone()
    conn.close()
    if not row:
        raise RuntimeError("No store_snapshot found in thermo_rs.db")
    return json.loads(row[0])

def build_training_df(store):
    rework_job_ids = {
        inc["job_id"] for inc in store.get("incidents", [])
    } | {
        j["id"] for j in store.get("jobs", []) if j.get("status") == "rework_required"
    }

    rows = []
    for j in store.get("jobs", []):
        has_issue = 1 if j["id"] in rework_job_ids else 0
        pcs = j.get("pieces", [])
        turnaround = parse_turnaround_days(j.get("thermofoil_ready_date", ""), j.get("installation_date", ""))
        job_total_pcs = sum(int(p.get("quantity", 1)) for p in pcs)
        job_total_sqft = sum(((float(p.get("width", 0)) * float(p.get("height", 0))) / 144.0) * int(p.get("quantity", 1)) for p in pcs)

        for p in pcs:
            rows.append({
                "width": float(p.get("width", 0)),
                "height": float(p.get("height", 0)),
                "area_sqft": (float(p.get("width", 0)) * float(p.get("height", 0))) / 144.0,
                "quantity": int(p.get("quantity", 1)),
                "color": str(p.get("color", "White")),
                "part_type": str(p.get("part_type", "Door")),
                "wood_grain": int(bool(p.get("wood_grain", False))),
                "is_slab": int(bool(p.get("is_slab", False))),
                "is_hamper": int(bool(p.get("is_hamper", False))),
                "turnaround_days": turnaround,
                "job_total_pcs": job_total_pcs,
                "job_total_sqft": job_total_sqft,
                "rework_risk": has_issue,
            })
    return pd.DataFrame(rows)

if __name__ == "__main__":
    store = load_shop_data()
    df = build_training_df(store)
    n_jobs = len(store.get("jobs", []))
    print(f"Loaded {len(df)} piece records across {n_jobs} jobs.")

    if len(df) >= 10 and df["rework_risk"].nunique() > 1:
        num_cols = [
            "width", "height", "area_sqft", "quantity",
            "wood_grain", "is_slab", "is_hamper",
            "turnaround_days", "job_total_pcs", "job_total_sqft"
        ]
        cat_cols = ["color", "part_type"]

        pre = ColumnTransformer([
            ("num", "passthrough", num_cols),
            ("cat", OneHotEncoder(handle_unknown="ignore"), cat_cols),
        ])
        clf = Pipeline([
            ("prep", pre),
            ("rf", RandomForestClassifier(n_estimators=200, min_samples_leaf=2, random_state=42)),
        ])
        clf.fit(df[num_cols + cat_cols], df["rework_risk"])
        bundle = {"pipeline": clf, "n_samples": len(df), "n_jobs": n_jobs}
        joblib.dump(bundle, MODEL_OUT)
        print(f"Saved calibrated model ({len(df)} pieces / {n_jobs} jobs) to {MODEL_OUT}")
    else:
        print("Need at least 10 pieces with both clean and rework examples to train classifier.")

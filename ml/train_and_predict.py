import os, json, math, sqlite3
from datetime import datetime
import numpy as np
import pandas as pd
from sklearn.ensemble import RandomForestClassifier, GradientBoostingClassifier, GradientBoostingRegressor, VotingClassifier
from sklearn.preprocessing import OneHotEncoder
from sklearn.compose import ColumnTransformer
from sklearn.pipeline import Pipeline
from sklearn.model_selection import StratifiedKFold, cross_val_score
import joblib

DB_PATH = "/home/zach/projects/thermo_rs/thermo_rs.db"
MODEL_OUT = os.path.join(os.path.dirname(__file__), "rework_risk_model.joblib")

def parse_date(s: str):
    try:
        return datetime.strptime(s.strip()[:10], "%Y-%m-%d") if s else None
    except Exception:
        return None

def parse_turnaround_days(ready_str: str, install_str: str) -> float:
    d1, d2 = parse_date(ready_str), parse_date(install_str)
    return float((d2 - d1).days) if (d1 and d2) else -1.0

def load_shop_data():
    conn = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
    row = conn.execute("SELECT payload_json FROM store_snapshot WHERE id = 1").fetchone()
    conn.close()
    if not row:
        raise RuntimeError("No store_snapshot found in thermo_rs.db")
    return json.loads(row[0])

def build_datasets(store):
    now_dt = datetime.now()
    rework_job_ids = {inc.get("job_id") for inc in store.get("incidents", [])} | {
        j["id"] for j in store.get("jobs", []) if j.get("status") == "rework_required"
    }

    last_run_ms = {}
    for l in store.get("run_logs", []):
        jid = l.get("job_id")
        ts = int(l.get("timestamp_ms", 0))
        if jid and ts > last_run_ms.get(jid, 0):
            last_run_ms[jid] = ts

    piece_rows = []
    lead_rows = []

    for j in store.get("jobs", []):
        jid = j["id"]
        has_issue = 1 if jid in rework_job_ids else 0
        pcs = j.get("pieces", [])
        rec_dt = parse_date(j.get("thermofoil_ready_date", ""))
        inst_dt = parse_date(j.get("installation_date", ""))
        turnaround = float((inst_dt - rec_dt).days) if (rec_dt and inst_dt) else -1.0
        ref_dt = inst_dt or rec_dt
        age_days = max(0.0, float((now_dt - ref_dt).days)) if ref_dt else 30.0
        recency_weight = math.exp(-age_days / 180.0)

        job_total_pcs = sum(int(p.get("quantity", 1)) for p in pcs)
        job_total_sqft = sum(((float(p.get("width", 0)) * float(p.get("height", 0))) / 144.0) * int(p.get("quantity", 1)) for p in pcs)
        distinct_colors = len({str(p.get("color", "White")).strip().lower() for p in pcs})
        has_grain = int(any(bool(p.get("wood_grain", False)) for p in pcs))
        has_slab = int(any(bool(p.get("is_slab", False)) for p in pcs))

        if j.get("status") == "completed" and rec_dt and jid in last_run_ms and job_total_sqft > 0:
            comp_dt = datetime.fromtimestamp(last_run_ms[jid] / 1000.0)
            actual_days = max(0.5, (comp_dt - rec_dt).total_seconds() / 86400.0)
            if actual_days <= 90.0:
                lead_rows.append({
                    "job_total_sqft": job_total_sqft,
                    "job_total_pcs": job_total_pcs,
                    "distinct_colors": distinct_colors,
                    "has_grain": has_grain,
                    "has_slab": has_slab,
                    "actual_days": actual_days,
                })

        for p in pcs:
            w, h = float(p.get("width", 0)), float(p.get("height", 0))
            area = (w * h) / 144.0
            piece_rows.append({
                "width": w, "height": h, "area_sqft": area,
                "perimeter_in": 2.0 * (w + h),
                "aspect_ratio": max(w, h) / max(1.0, min(w, h)),
                "quantity": int(p.get("quantity", 1)),
                "color": str(p.get("color", "White")).strip(),
                "part_type": str(p.get("part_type", "Door")).strip(),
                "wood_grain": int(bool(p.get("wood_grain", False))),
                "is_slab": int(bool(p.get("is_slab", False))),
                "is_hamper": int(bool(p.get("is_hamper", False))),
                "turnaround_days": turnaround,
                "job_total_pcs": job_total_pcs,
                "job_total_sqft": job_total_sqft,
                "distinct_colors": distinct_colors,
                "rework_risk": has_issue,
                "sample_weight": recency_weight,
            })

    return pd.DataFrame(piece_rows), pd.DataFrame(lead_rows)

if __name__ == "__main__":
    store = load_shop_data()
    df, lead_df = build_datasets(store)
    n_jobs = len(store.get("jobs", []))
    print(f"Loaded {len(df)} piece records across {n_jobs} jobs ({len(lead_df)} completed lead-time records).")

    lead_model = None
    avg_days_per_sqft = 0.12
    base_shop_days = 2.0
    if len(lead_df) >= 4:
        lead_cols = ["job_total_sqft", "job_total_pcs", "distinct_colors", "has_grain", "has_slab"]
        reg = GradientBoostingRegressor(n_estimators=80, max_depth=2, learning_rate=0.08, random_state=42)
        reg.fit(lead_df[lead_cols], lead_df["actual_days"])
        lead_model = reg
        avg_days_per_sqft = float((lead_df["actual_days"] / lead_df["job_total_sqft"].clip(lower=1.0)).median())
        base_shop_days = float(lead_df["actual_days"].median())

    shop_stats = {
        "base_rework_rate": float(df["rework_risk"].mean()) if len(df) > 0 else 0.08,
        "p90_area_sqft": float(np.percentile(df["area_sqft"], 90)) if len(df) >= 5 else 6.5,
        "color_rates": df.groupby("color")["rework_risk"].agg(["count", "mean"]).to_dict("index") if len(df) > 0 else {},
        "avg_days_per_sqft": round(avg_days_per_sqft, 4),
        "base_shop_days": round(base_shop_days, 2),
        "lead_samples": len(lead_df),
    }

    clf, cv_acc, importances = None, None, []
    if len(df) >= 10 and df["rework_risk"].nunique() > 1:
        num_cols = [
            "width", "height", "area_sqft", "perimeter_in", "aspect_ratio",
            "quantity", "wood_grain", "is_slab", "is_hamper",
            "turnaround_days", "job_total_pcs", "job_total_sqft", "distinct_colors"
        ]
        cat_cols = ["color", "part_type"]

        pre = ColumnTransformer([
            ("num", "passthrough", num_cols),
            ("cat", OneHotEncoder(handle_unknown="ignore", sparse_output=False), cat_cols),
        ])
        rf = RandomForestClassifier(n_estimators=200, min_samples_leaf=2, random_state=42)
        gb = GradientBoostingClassifier(n_estimators=100, max_depth=3, learning_rate=0.08, random_state=42)
        ensemble = VotingClassifier(estimators=[("rf", rf), ("gb", gb)], voting="soft", weights=[0.6, 0.4])
        clf = Pipeline([("prep", pre), ("ens", ensemble)])

        X, y, w = df[num_cols + cat_cols], df["rework_risk"], df["sample_weight"].values
        clf.fit(X, y, ens__sample_weight=w)

        min_class = int(y.value_counts().min())
        if min_class >= 3:
            cv = StratifiedKFold(n_splits=min(5, min_class), shuffle=True, random_state=42)
            cv_acc = round(float(np.mean(cross_val_score(clf, X, y, cv=cv, scoring="roc_auc"))) * 100.0, 1)

        feat_names = clf.named_steps["prep"].get_feature_names_out()
        fitted_rf = clf.named_steps["ens"].named_estimators_["rf"]
        importances = sorted(
            [(fn.replace("num__", "").replace("cat__", ""), round(float(imp) * 100.0, 1))
             for fn, imp in zip(feat_names, fitted_rf.feature_importances_)],
            key=lambda x: x[1], reverse=True
        )[:5]

    bundle = {
        "pipeline": clf,
        "lead_model": lead_model,
        "n_samples": len(df),
        "n_jobs": n_jobs,
        "cv_auc": cv_acc,
        "top_drivers": importances,
        "shop_stats": shop_stats,
    }
    joblib.dump(bundle, MODEL_OUT)
    print(f"Saved Ensemble + Lead-Time model ({len(df)} pcs / {n_jobs} jobs) to {MODEL_OUT}")

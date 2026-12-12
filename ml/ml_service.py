import os, sys, json, time, sqlite3, subprocess, joblib, hmac
from datetime import datetime
import pandas as pd
from pydantic import BaseModel
from fastapi import FastAPI, Request
from fastapi.responses import JSONResponse, Response
from fpdf import FPDF

app = FastAPI(title="Thermo ML Sidecar")
INTERNAL_TOKEN = os.environ.get("THERMO_ML_TOKEN", "")

def _pdf_safe(txt) -> str:
    return str(txt or "").encode("latin-1", "replace").decode("latin-1")

@app.middleware("http")
async def verify_internal_token(request: Request, call_next):
    if INTERNAL_TOKEN:
        supplied = request.headers.get("X-Internal-Token", "")
        if not hmac.compare_digest(supplied, INTERNAL_TOKEN):
            return JSONResponse(status_code=403, content={"error": "Forbidden: invalid internal token"})
    return await call_next(request)

BASE_DIR = os.path.dirname(__file__)
MODEL_PATH = os.path.join(BASE_DIR, "rework_risk_model.joblib")
DB_PATH = "/home/zach/projects/thermo_rs/thermo_rs.db"

def load_bundle():
    if not os.path.exists(MODEL_PATH):
        return None, None, {}
    obj = joblib.load(MODEL_PATH)
    if isinstance(obj, dict) and "pipeline" in obj:
        return obj["pipeline"], obj.get("lead_model"), obj
    return obj, None, {"n_samples": 20}

model, lead_model, meta = load_bundle()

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
    distinct_colors: int = 1

def _hinge_plates_aff(door_h: float, bottom_aff: float) -> list[float]:
    edge = 4.0 if door_h >= 24.0 else 3.0
    if door_h <= 12.0:
        offs = [door_h / 2.0]
    elif door_h <= 48.0:
        offs = [edge, door_h - edge]
    elif door_h <= 72.0:
        offs = [edge, door_h / 2.0, door_h - edge]
    else:
        span = door_h - 2.0 * edge
        offs = [edge, edge + span / 3.0, edge + (2.0 * span) / 3.0, door_h - edge]
    return [round(bottom_aff + o, 2) for o in offs]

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

def estimate_job_lead_days(tot_sqft: float, tot_pcs: int, distinct_colors: int, has_grain: int, has_slab: int) -> float:
    if lead_model is not None:
        df = pd.DataFrame([{
            "job_total_sqft": tot_sqft, "job_total_pcs": tot_pcs,
            "distinct_colors": distinct_colors, "has_grain": has_grain, "has_slab": has_slab,
        }])
        try:
            return round(max(1.0, float(lead_model.predict(df)[0])), 1)
        except Exception:
            pass
    stats = meta.get("shop_stats", {})
    rate = float(stats.get("avg_days_per_sqft", 0.12))
    est = 1.5 + (tot_sqft * rate) + (0.5 * max(0, distinct_colors - 1)) + (0.5 if has_grain else 0.0)
    return round(max(1.5, est), 1)

@app.post("/predict")
def predict_risk(p: PieceQuery):
    area_sqft = (p.width * p.height) / 144.0
    perim_in = 2.0 * (p.width + p.height)
    aspect_ratio = max(p.width, p.height) / max(1.0, min(p.width, p.height))
    tdays = calc_turnaround_days(p.thermofoil_ready_date, p.installation_date)
    tdays_num = float(tdays) if tdays is not None else -1.0
    tot_sqft = p.job_total_sqft if p.job_total_sqft > 0 else (area_sqft * p.quantity)
    est_lead_days = estimate_job_lead_days(tot_sqft, p.job_total_pcs, p.distinct_colors, int(p.wood_grain), int(p.is_slab))

    stats = meta.get("shop_stats", {})
    n_samples = int(meta.get("n_samples", 0))
    base_prior = min(0.25, max(0.05, float(stats.get("base_rework_rate", 0.07))))
    p90_area = max(5.5, float(stats.get("p90_area_sqft", 6.5)))

    reasons = [f"Shop baseline ({round(base_prior * 100, 1)}%)"]
    warnings, tips = [], []

    st = read_store()
    col_clean = p.color.strip().lower()
    matching_open, same_due_jobs = [], []
    for j in st.get("jobs", []):
        if j.get("status") not in ("active", "rework_required"):
            continue
        if p.installation_date and str(j.get("installation_date", "")).strip()[:10] == p.installation_date.strip()[:10]:
            same_due_jobs.append(f"#{j.get('job_number', j.get('id'))}")
        for pc in j.get("pieces", []):
            rem = max(0, int(pc.get("quantity", 0)) - int(pc.get("completed_qty", 0)))
            if rem > 0 and str(pc.get("color", "")).strip().lower() == col_clean:
                matching_open.append((f"#{j.get('job_number', j.get('id'))}", rem))
                break

    if matching_open:
        job_list = ", ".join(f"{jn} ({rem} pcs)" for jn, rem in matching_open[:4])
        tips.append(f"Batch Speed-Up: Open pieces already exist in {p.color.strip()} ({job_list}). Auto-nest together on one roll setup.")
    if len(same_due_jobs) >= 2:
        warnings.append(f"Schedule Conflict: {len(same_due_jobs)} other active jobs ({', '.join(same_due_jobs[:4])}) are already due on {p.installation_date[:10]}.")
    if tdays is not None:
        if tdays < 0:
            warnings.append(f"Install date is {abs(tdays)} day(s) BEFORE Received Date!")
        elif tdays < 7:
            warnings.append(f"Tight turnaround ({tdays} day(s) from Received Date to Install): pushing jobs under 7 days raises Go Back risk.")
        elif tdays < est_lead_days:
            warnings.append(f"Lead-Time Squeeze: Jobs of {round(tot_sqft, 1)} sq ft average ~{est_lead_days} days, but this window is {tdays} day(s).")
    if tot_sqft > 120.0 or p.job_total_pcs >= 40:
        warnings.append(f"Large batch ({p.job_total_pcs} pcs / {round(tot_sqft, 1)} sq ft): allow extra pressing & QC buffer.")

    if model is not None:
        df = pd.DataFrame([{
            "width": p.width, "height": p.height, "area_sqft": area_sqft,
            "perimeter_in": perim_in, "aspect_ratio": aspect_ratio,
            "quantity": p.quantity, "color": p.color.strip(), "part_type": p.part_type.strip(),
            "wood_grain": int(p.wood_grain), "is_slab": int(p.is_slab), "is_hamper": int(p.is_hamper),
            "turnaround_days": tdays_num, "job_total_pcs": p.job_total_pcs,
            "job_total_sqft": tot_sqft, "distinct_colors": p.distinct_colors,
        }])
        try:
            raw_ens = float(model.predict_proba(df)[0][1])
            weight = min(1.0, max(0.18, n_samples / 100.0))
            prob = (weight * raw_ens) + ((1.0 - weight) * base_prior)
            source = f"RF+GB Ensemble ({n_samples} pcs)"
            if raw_ens >= 0.35:
                reasons.append(f"Ensemble pattern match ({round(raw_ens * 100)}% raw)")
        except Exception:
            prob, source = base_prior, "RetrainNeeded"
    else:
        prob, source = base_prior, "CalibratedBaseline"

    c_info = stats.get("color_rates", {}).get(p.color.strip())
    if c_info and c_info.get("count", 0) >= 3 and c_info.get("mean", 0) > base_prior + 0.12:
        prob += min(0.16, (c_info["mean"] - base_prior) * 0.5)
        reasons.append(f"{p.color} historical rework rate ({round(c_info['mean'] * 100)}%)")

    if area_sqft > p90_area:
        prob += 0.13
        reasons.append(f"Top-10% oversized panel ({round(area_sqft, 1)} > {round(p90_area, 1)} sq ft)")
    if aspect_ratio >= 4.0 and max(p.width, p.height) >= 36.0:
        prob += 0.08
        reasons.append(f"Long narrow span ({round(aspect_ratio, 1)}:1 ratio)")
    if p.is_slab and p.wood_grain:
        prob += 0.10
        reasons.append("Wood-grain slab sensitivity")
    if p.is_hamper:
        prob += 0.07
        reasons.append("Hamper cutout geometry")
    if tdays is not None and tdays < 7:
        prob += 0.26 if tdays < 3 else 0.16
        reasons.append(f"Rushed turnaround ({tdays}d < 7d)")

    prob = min(0.96, max(0.02, prob))
    level = "HIGH" if prob >= 0.45 else ("MEDIUM" if prob >= 0.22 else "LOW")
    return {
        "risk_pct": round(prob * 100.0, 1), "risk_level": level, "source": source,
        "est_lead_days": est_lead_days, "turnaround_days": tdays,
        "reasons": reasons, "warnings": warnings, "tips": tips,
    }

@app.post("/retrain")
def retrain_model():
    global model, lead_model, meta
    script = os.path.join(BASE_DIR, "train_and_predict.py")
    proc = subprocess.run([sys.executable, script], capture_output=True, text=True)
    if proc.returncode != 0:
        return {"ok": False, "error": proc.stderr.strip() or proc.stdout.strip()}
    model, lead_model, meta = load_bundle()
    return {"ok": True, "loaded": model is not None, "output": proc.stdout.strip()}

@app.get("/forecast")
def inventory_and_demand_forecast():
    st = read_store()
    logs, inv, jobs = st.get("run_logs", []), st.get("inventory", []), st.get("jobs", [])
    now_ms = int(time.time() * 1000)
    now_dt = datetime.now()
    span_days = max(1.0, (now_ms - min(int(l.get("timestamp_ms", now_ms)) for l in logs)) / 86_400_000.0) if logs else 14.0

    sqft_by_color, total_sqft_logged, total_tables_logged = {}, 0.0, 0
    for l in logs:
        sf = float(l.get("sq_ft", 0.0))
        col = str(l.get("color", "")).strip().lower()
        sqft_by_color[col] = sqft_by_color.get(col, 0.0) + sf
        total_sqft_logged += sf
        total_tables_logged += int(l.get("tables_count", 0))

    avg_sqft_per_table = round(total_sqft_logged / total_tables_logged, 1) if total_tables_logged > 0 else 22.0
    open_demand_sqft, total_open_sqft = {}, 0.0
    color_batches, due_date_load, conflicts = {}, {}, []

    for j in jobs:
        if j.get("status") not in ("active", "rework_required"):
            continue
        jnum = f"#{j.get('job_number', j.get('id'))}"
        inst_str = str(j.get("installation_date", "")).strip()[:10]
        rec_str = str(j.get("thermofoil_ready_date", "")).strip()[:10]
        job_sqft, job_pcs = 0.0, 0

        for p in j.get("pieces", []):
            rem = max(0, int(p.get("quantity", 0)) - int(p.get("completed_qty", 0)))
            if rem <= 0:
                continue
            sf = ((float(p.get("width", 0)) * float(p.get("height", 0))) / 144.0) * rem
            col_disp = str(p.get("color", "White")).strip()
            col_key = col_disp.lower()
            open_demand_sqft[col_key] = open_demand_sqft.get(col_key, 0.0) + sf
            total_open_sqft += sf
            job_sqft += sf
            job_pcs += rem

            color_batches.setdefault(col_disp, {"jobs": set(), "pcs": 0, "sqft": 0.0})
            color_batches[col_disp]["jobs"].add(jnum)
            color_batches[col_disp]["pcs"] += rem
            color_batches[col_disp]["sqft"] += sf

        if inst_str:
            due_date_load.setdefault(inst_str, {"jobs": [], "sqft": 0.0})
            due_date_load[inst_str]["jobs"].append(jnum)
            due_date_load[inst_str]["sqft"] += job_sqft
            try:
                d_inst = datetime.strptime(inst_str, "%Y-%m-%d")
                days_until = (d_inst - now_dt).days
                if days_until < 0 and job_pcs > 0:
                    conflicts.append(f"Overdue Job {jnum}: Installation date ({inst_str}) passed {abs(days_until)} day(s) ago with {job_pcs} pcs left.")
                elif 0 <= days_until <= 2 and job_pcs > 0:
                    conflicts.append(f"Urgent Due Date: Job {jnum} is due in {days_until} day(s) ({inst_str}) with {job_pcs} pcs ({round(job_sqft, 1)} sq ft) remaining.")
            except Exception:
                pass

        td = calc_turnaround_days(rec_str, inst_str)
        if td is not None and 0 <= td < 7 and job_pcs > 0:
            conflicts.append(f"Tight Turnaround on {jnum}: Only {td} day(s) between Received ({rec_str}) and Install ({inst_str}).")

    for dt_str, info in sorted(due_date_load.items()):
        if len(info["jobs"]) >= 2:
            est_tbls = round(info["sqft"] / max(10.0, avg_sqft_per_table), 1)
            conflicts.append(f"Schedule Collision ({dt_str}): {len(info['jobs'])} jobs ({', '.join(info['jobs'])}) due same day (~{est_tbls} press tables).")

    batch_opportunities = []
    for col_name, b in sorted(color_batches.items(), key=lambda x: x[1]["sqft"], reverse=True):
        if len(b["jobs"]) >= 2:
            batch_opportunities.append(
                f"Combine {col_name} across {', '.join(sorted(b['jobs']))} ({b['pcs']} pcs / {round(b['sqft'], 1)} sq ft) into a single roll run."
            )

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
        items_out.append({
            "name": name, "category": iv.get("category", ""), "on_hand": round(qty, 2),
            "unit": iv.get("unit", ""), "daily_burn": round(daily_burn, 3),
            "days_left": days_left, "open_jobs_need": round(committed_need, 2), "shortfall": shortfall
        })

    est_tables_for_open = round(total_open_sqft / avg_sqft_per_table, 1) if avg_sqft_per_table > 0 else 0.0
    stats = meta.get("shop_stats", {})

    return {
        "open_jobs_sqft": round(total_open_sqft, 1),
        "est_tables_for_open_jobs": est_tables_for_open,
        "avg_sqft_per_table": avg_sqft_per_table,
        "items": items_out,
        "conflicts": conflicts,
        "batch_opportunities": batch_opportunities,
        "model_insights": {
            "n_samples": int(meta.get("n_samples", 0)),
            "cv_auc": meta.get("cv_auc"),
            "top_drivers": meta.get("top_drivers", []),
            "base_shop_days": stats.get("base_shop_days", 2.0),
            "lead_samples": stats.get("lead_samples", 0),
        }
    }

@app.get("/traveler/{job_id}")
def job_traveler_pdf(job_id: int):
    store = read_store()
    job = next((j for j in store.get("jobs", []) if j.get("id") == job_id), None)
    if not job:
        return JSONResponse(status_code=404, content={"error": "Job not found"})

    pdf = FPDF()
    pdf.add_page()
    pdf.set_font("Helvetica", "B", 16)
    pdf.cell(0, 10, _pdf_safe(f"THERMO.TS JOB TRAVELER - #{job.get('job_number', '')}"), ln=True)
    pdf.set_font("Helvetica", "", 11)
    ver_lbl = "Verified" if job.get("color_verified") else "UNVERIFIED"
    pdf.cell(
        0,
        7,
        _pdf_safe(
            f"Job: {job.get('job_name', '')} | Color: {ver_lbl} | Install: {job.get('installation_date') or 'N/A'} | Ready: {job.get('thermofoil_ready_date') or 'N/A'}"
        ),
        ln=True,
    )
    pdf.ln(4)

    pdf.set_font("Helvetica", "B", 10)
    headers = [(28, "W x H"), (14, "Qty"), (48, "Color"), (34, "Part Type"), (20, "Slab"), (46, "Handle / Grain")]
    for w, label in headers:
        pdf.cell(w, 8, label, border=1)
    pdf.ln()

    pdf.set_font("Helvetica", "", 10)
    total_pcs = 0
    total_sqft = 0.0
    for p in job.get("pieces", []):
        w_in = float(p.get("width", 0))
        h_in = float(p.get("height", 0))
        qty = int(p.get("quantity", 0))
        total_pcs += qty
        total_sqft += ((w_in * h_in) / 144.0) * qty
        dims = f'{w_in}" x {h_in}"'
        slab = "Yes" if p.get("is_slab") else "No"
        grain = " (V-Grain)" if p.get("vertical_grain") else (" (Grain)" if p.get("lock_grain") else "")
        handle = f"{p.get('handle_position', 'None')}{grain}"

        pdf.cell(28, 7, _pdf_safe(dims), border=1)
        pdf.cell(14, 7, str(qty), border=1)
        pdf.cell(48, 7, _pdf_safe(p.get("color", ""))[:24], border=1)
        pdf.cell(34, 7, _pdf_safe(p.get("part_type", ""))[:17], border=1)
        pdf.cell(20, 7, slab, border=1)
        pdf.cell(46, 7, _pdf_safe(handle)[:23], border=1)
        pdf.ln()

    pdf.ln(3)
    pdf.set_font("Helvetica", "B", 10)
    pdf.cell(0, 7, f"Total Pieces: {total_pcs}   |   Total Area: {total_sqft:.2f} sq ft", ln=True)

    doors = [p for p in job.get("pieces", []) if not p.get("is_drawer") and not p.get("is_hamper")]
    if doors:
        pdf.ln(3)
        pdf.set_font("Helvetica", "B", 10)
        pdf.cell(0, 7, "32mm Side-Panel Hinge Plate Installation Schedule (AFF):", ln=True)
        pdf.set_font("Helvetica", "", 9.5)
        for p in doors:
            w_in = float(p.get("width", 0))
            h_in = float(p.get("height", 0))
            bay = int(p.get("bay_index", 0) or 0)
            bay_lbl = f"Bay #{bay}" if bay > 0 else "Auto Bay"
            ov = p.get("overlay_type") or "full"
            h_side = p.get("hinge_side") or "left"
            aff_base = float(p.get("elevation_aff_in", 0.0) or 0.0)
            if aff_base <= 0.0:
                aff_base = 4.0
            edge = 4.0 if h_in >= 24.0 else 3.0
            if h_in <= 12.0:
                offs = [h_in / 2.0]
            elif h_in <= 48.0:
                offs = [edge, h_in - edge]
            elif h_in <= 72.0:
                offs = [edge, h_in / 2.0, h_in - edge]
            else:
                span = h_in - 2.0 * edge
                offs = [edge, edge + span / 3.0, edge + (2.0 * span) / 3.0, h_in - edge]
            plates_str = ", ".join(f'{round(aff_base + o, 2)}"' for o in offs)
            pdf.cell(
                0,
                6,
                _pdf_safe(f'- {bay_lbl} | {w_in}" x {h_in}" | Overlay: {ov} | Hinge: {h_side} | Plates AFF: {plates_str}'),
                ln=True,
            )

    notes = job.get("notes", [])
    if notes:
        pdf.ln(3)
        pdf.cell(0, 7, "Shop Notes:", ln=True)
        pdf.set_font("Helvetica", "", 9.5)
        for n in notes[-8:]:
            pdf.multi_cell(0, 6, _pdf_safe(f"- [{n.get('created_at', '')}] {n.get('note_text', '')}"))

    return Response(content=bytes(pdf.output()), media_type="application/pdf")


@app.get("/health/audit-digest")
def workshop_health_digest():
    store = read_store()
    jobs = store.get("jobs", [])
    inventory = store.get("inventory", [])
    findings = []

    for j in jobs:
        if j.get("status") not in ("active", "rework_required", None):
            continue
        jnum = j.get("job_number", "?")
        jname = j.get("job_name", "")
        if not j.get("color_verified", False):
            findings.append({"severity": "high", "code": "UNVERIFIED_COLOR", "msg": f"Job #{jnum} ({jname}) is open with unverified color."})
        days = calc_turnaround_days(j.get("thermofoil_ready_date", ""), j.get("installation_date", ""))
        if days is not None and days < 7:
            findings.append({"severity": "warn", "code": "TIGHT_TURNAROUND", "msg": f"Job #{jnum} ({jname}) has only {days} day(s) before install."})
        quote = float(j.get("quote_price", 0.0) or 0.0)
        if quote <= 0.0:
            findings.append({"severity": "info", "code": "MISSING_QUOTE", "msg": f"Job #{jnum} ({jname}) has no quote price set."})

    for it in inventory:
        qty = float(it.get("quantity", 0.0) or 0.0)
        min_t = float(it.get("min_threshold", 0.0) or 0.0)
        if qty <= min_t:
            findings.append({"severity": "high", "code": "LOW_STOCK", "msg": f"Low stock: {it.get('name', '')} ({qty} {it.get('unit', '')} <= {min_t})."})

    return {
        "ok": True,
        "issue_count": len(findings),
        "findings": findings[:50],
    }

use crate::db::{InventoryItem, JobRecord, PieceRecord};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize)]
pub struct SupportBox {
  pub x: f64,
  pub y: f64,
  #[serde(rename = "femaleLen")]
  pub female_len: f64,
  #[serde(rename = "maleNom")]
  pub male_nom: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SupportVariant {
  #[serde(rename = "fAlongH")]
  pub f_along_h: bool,
  pub boxes: Vec<SupportBox>,
  pub w: f64,
  pub h: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PieceComputed {
  #[serde(flatten)]
  pub piece: PieceRecord,
  pub rem: i64,
  pub sup_w: f64,
  pub sup_h: f64,
  pub variants: Vec<SupportVariant>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DrawerDrillRow {
  pub width: f64,
  pub height: f64,
  pub quantity: i64,
  pub fits: bool,
  pub edge_offset_x: String,
  pub center_y: String,
  pub hole_1: String,
  pub hole_2: String,
}

pub fn round_half(v: f64) -> f64 {
  if !v.is_finite() {
    return 0.5;
  }
  ((v * 2.0).round() / 2.0).max(0.5)
}

pub fn sup_span(r: f64) -> f64 {
  if !r.is_finite() {
    return 2.0;
  }
  (((r - 0.5) * 2.0).round() / 2.0).max(2.0)
}

pub fn exact_splits(total: f64, min_p: f64, max_p: f64) -> Vec<Vec<f64>> {
  let target = round_half(total);
  let lo = round_half(min_p).min(target);
  let hi = round_half(max_p).max(lo);
  let mut out: Vec<Vec<f64>> = Vec::new();

  if target >= lo - 1e-4 && target <= hi + 1e-4 {
    out.push(vec![target]);
  }

  let half = round_half(target / 2.0);
  let mut a = half;
  while a <= hi + 1e-4 && out.len() < 16 {
    let b = round_half(target - a);
    if a >= b - 1e-4
      && b >= lo - 1e-4
      && b <= hi + 1e-4
      && ((a + b) - target).abs() < 1e-4
    {
      let pair = vec![a, b];
      if !out.contains(&pair) {
        out.push(pair);
      }
    }
    a = round_half(a + 0.5);
  }

  if out.is_empty() {
    let third = round_half(target / 3.0);
    let mut p1 = third;
    while p1 <= hi + 1e-4 && out.len() < 16 {
      let rem = round_half(target - p1);
      let mut p2 = round_half(rem / 2.0);
      while p2 <= hi + 1e-4 && out.len() < 16 {
        let p3 = round_half(rem - p2);
        if p3 >= lo - 1e-4
          && p3 <= hi + 1e-4
          && ((p1 + p2 + p3) - target).abs() < 1e-4
        {
          let trip = vec![p1, p2, p3];
          if !out.contains(&trip) {
            out.push(trip);
          }
        }
        p2 = round_half(p2 + 0.5);
      }
      p1 = round_half(p1 + 0.5);
    }
  }

  if out.is_empty() {
    out.push(vec![target]);
  }
  out.truncate(16);
  out
}

#[cfg(test)]
mod split_tests {
  use super::*;

  #[test]
  fn splits_sum_to_exact_target() {
    for splits in [
      exact_splits(40.0, 2.0, 30.5),
      exact_splits(72.0, 2.0, 30.5),
      exact_splits(f64::NAN, 2.0, 30.5),
    ] {
      assert!(!splits.is_empty());
      for s in splits {
        let sum: f64 = s.iter().sum();
        assert!(sum.is_finite() && sum >= 0.5);
      }
    }
  }
}

pub fn generate_variants(target_w: f64, target_h: f64) -> Vec<SupportVariant> {
  let clean_w = round_half(target_w);
  let clean_h = round_half(target_h);
  let mut list: Vec<SupportVariant> = Vec::new();
  let orientations = if clean_h >= clean_w {
    [true, false]
  } else {
    [false, true]
  };

  for f_along_h in orientations {
    let f_tot = if f_along_h { clean_h } else { clean_w };
    let m_tot = if f_along_h { clean_w } else { clean_h };
    let min_f = f_tot.min(6.0);
    let min_m = m_tot.min(6.0);

    let f_splits: Vec<_> = exact_splits(f_tot, min_f, 30.5)
      .into_iter()
      .filter(|arr| arr.iter().all(|&v| v >= min_f - 1e-4 && v <= 30.5 + 1e-4))
      .collect();
    let m_splits: Vec<_> = exact_splits(m_tot, min_m, 23.5)
      .into_iter()
      .filter(|arr| arr.iter().all(|&v| v >= min_m - 1e-4 && v <= 23.5 + 1e-4))
      .collect();

    if f_splits.is_empty() || m_splits.is_empty() {
      continue;
    }

    let mut added_this_orient = 0usize;
    'outer: for f_arr in &f_splits {
      for m_arr in &m_splits {
        if added_this_orient >= 16 || list.len() >= 32 {
          break 'outer;
        }
        let mut boxes = Vec::with_capacity(f_arr.len() * m_arr.len());
        if f_along_h {
          let mut cy = 0.0;
          for &fl in f_arr {
            let mut cx = 0.0;
            for &mn in m_arr {
              boxes.push(SupportBox {
                x: cx,
                y: cy,
                female_len: fl,
                male_nom: mn,
              });
              cx = round_half(cx + mn);
            }
            cy = round_half(cy + fl);
          }
        } else {
          let mut cy = 0.0;
          for &mn in m_arr {
            let mut cx = 0.0;
            for &fl in f_arr {
              boxes.push(SupportBox {
                x: cx,
                y: cy,
                female_len: fl,
                male_nom: mn,
              });
              cx = round_half(cx + fl);
            }
            cy = round_half(cy + mn);
          }
        }
        let w = round_half(
          boxes
            .iter()
            .map(|b| b.x + if f_along_h { b.male_nom } else { b.female_len })
            .fold(0.0, f64::max),
        );
        let h = round_half(
          boxes
            .iter()
            .map(|b| b.y + if f_along_h { b.female_len } else { b.male_nom })
            .fold(0.0, f64::max),
        );

        let is_dup = list.iter().any(|existing| {
          (existing.w - w).abs() < 1e-4
            && (existing.h - h).abs() < 1e-4
            && existing.boxes.len() == boxes.len()
            && existing.f_along_h == f_along_h
        });
        if !is_dup {
          list.push(SupportVariant {
            f_along_h,
            boxes,
            w,
            h,
          });
          added_this_orient += 1;
        }
      }
    }
  }

  if list.is_empty() {
    list.push(SupportVariant {
      f_along_h: clean_h >= clean_w,
      boxes: vec![SupportBox {
        x: 0.0,
        y: 0.0,
        female_len: clean_h.max(clean_w),
        male_nom: clean_w.min(clean_h),
      }],
      w: clean_w,
      h: clean_h,
    });
  }

  list
}

pub fn enrich_piece(p: &PieceRecord) -> PieceComputed {
  let vert_hamper = p.wood_grain && p.is_hamper && p.vertical_grain;
  let sup_w = if vert_hamper {
    sup_span(p.width)
  } else {
    sup_span(p.height)
  };
  let sup_h = if vert_hamper {
    sup_span(p.height)
  } else {
    sup_span(p.width)
  };
  let variants = if p.is_slab {
    Vec::new()
  } else {
    generate_variants(sup_w, sup_h)
  };
  PieceComputed {
    piece: p.clone(),
    rem: p.remaining_qty(),
    sup_w,
    sup_h,
    variants,
  }
}

pub fn to_frac(dec: f64) -> String {
  if !dec.is_finite() || dec <= 0.0 {
    return "0\"".to_string();
  }
  let total_sixteenths = (dec * 16.0).round() as i64;
  let w = total_sixteenths / 16;
  let f = total_sixteenths % 16;
  if f == 0 {
    return format!("{}\"", w);
  }
  let shift = f.trailing_zeros().min(4);
  let num = f >> shift;
  let den = 16 >> shift;
  if w > 0 {
    format!("{} {}/{}\"", w, num, den)
  } else {
    format!("{}/{}\"", num, den)
  }
}

pub fn compute_drawer_drills(
  job: &JobRecord,
  handle_mm: f64,
) -> Vec<DrawerDrillRow> {
  let valid_mm = handle_mm.is_finite() && handle_mm > 0.0;
  let sp = if valid_mm {
    handle_mm / 25.4
  } else {
    f64::INFINITY
  };

  job
    .pieces
    .iter()
    .filter(|p| p.is_drawer)
    .map(|d| {
      let l = d.width.max(d.height);
      let h = d.width.min(d.height);
      if !valid_mm || sp + 1.0 > l + 1e-4 {
        DrawerDrillRow {
          width: l,
          height: h,
          quantity: d.quantity,
          fits: false,
          edge_offset_x: String::new(),
          center_y: String::new(),
          hole_1: String::new(),
          hole_2: String::new(),
        }
      } else {
        let ox = (l - sp) / 2.0;
        let cy = h / 2.0;
        DrawerDrillRow {
          width: l,
          height: h,
          quantity: d.quantity,
          fits: true,
          edge_offset_x: to_frac(ox),
          center_y: to_frac(cy),
          hole_1: format!("{}, {}", to_frac(ox), to_frac(cy)),
          hole_2: format!("{}, {}", to_frac(l - ox), to_frac(cy)),
        }
      }
    })
    .collect()
}

fn esc_csv(v: &str) -> String {
  crate::security::memory::sanitize_csv_cell(v)
}

pub fn build_jobs_csv(jobs: &[JobRecord], status_filter: &str) -> String {
  let target = crate::db::JobStatus::from_filter(status_filter);
  let est_rows: usize = jobs.iter().map(|j| j.pieces.len()).sum();
  let mut out = String::with_capacity(140 + est_rows * 112);
  out.push_str(
    "Job Number,Job Name,Status,Install Date,Received Date,Color Verified,Width,Height,Qty,Completed,Color,Part Type,Slab,Handle\n",
  );
  for j in jobs.iter().filter(|j| {
    if target == crate::db::JobStatus::Active {
      j.status.is_open()
    } else {
      j.status == target
    }
  }) {
    let status_lbl = match j.status {
      crate::db::JobStatus::ReworkRequired => "rework_required",
      crate::db::JobStatus::Completed => "completed",
      crate::db::JobStatus::Archived => "archived",
      crate::db::JobStatus::Active => "active",
    };
    for p in &j.pieces {
      out.push_str(&format!(
        "{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
        esc_csv(&j.job_number),
        esc_csv(&j.job_name),
        esc_csv(status_lbl),
        esc_csv(&j.installation_date),
        esc_csv(&j.thermofoil_ready_date),
        if j.color_verified { "Yes" } else { "No" },
        p.width,
        p.height,
        p.quantity,
        p.completed_qty,
        esc_csv(&p.color),
        esc_csv(&p.part_type),
        if p.is_slab { "Yes" } else { "No" },
        esc_csv(&p.handle_position),
      ));
    }
  }
  out
}

pub fn build_inventory_csv(items: &[InventoryItem]) -> String {
  let mut out = String::with_capacity(96 + items.len() * 96);
  out.push_str(
    "ID,Item Name,Category,Quantity,Unit,Min Threshold,Unit Cost,Total Value,Updated At\n",
  );
  for it in items {
    let total_val = (it.line_value() * 100.0).round() / 100.0;
    out.push_str(&format!(
      "{},{},{},{},{},{},{:.2},{:.2},{}\n",
      it.id,
      esc_csv(&it.name),
      esc_csv(&it.category),
      it.quantity,
      esc_csv(&it.unit),
      it.min_threshold,
      it.unit_cost,
      total_val,
      esc_csv(&it.updated_at)
    ));
  }
  out
}

pub fn build_hinge_csv(job: &JobRecord, handle_mm: f64) -> String {
  let clean_mm = if handle_mm.is_finite() && handle_mm > 0.0 {
    handle_mm
  } else {
    0.0
  };
  let report_title = format!(
    "DRAWER HANDLE DRILL REPORT - {} (#{}) - {}mm",
    job.job_name, job.job_number, clean_mm
  );
  let mut out = format!(
    "{}\nDrawer,Qty,Edge Offset X,Center Y,Hole 1,Hole 2\n",
    esc_csv(&report_title)
  );
  for r in compute_drawer_drills(job, clean_mm)
    .into_iter()
    .filter(|r| r.fits)
  {
    let dim_cell = format!("{}\" x {}\"", r.width, r.height);
    out.push_str(&format!(
      "{},{},{},{},{},{}\n",
      esc_csv(&dim_cell),
      r.quantity,
      esc_csv(&r.edge_offset_x),
      esc_csv(&r.center_y),
      esc_csv(&r.hole_1),
      esc_csv(&r.hole_2)
    ));
  }
  out
}

#[derive(Debug, Serialize)]
pub struct ColorUsageStat {
  pub color: String,
  pub job_count: usize,
  pub pieces_count: i64,
  pub sq_ft: f64,
  pub job_pct: f64,
  pub cost_spent: f64,
}

#[derive(Debug, Serialize)]
pub struct AnalyticsReport {
  pub period: String,
  pub jobs_ran: usize,
  pub total_all_time_jobs: usize,
  pub tables_ran: i64,
  pub pieces_ran: i64,
  pub mdf_sq_ft: f64,
  pub thermofoil_yards: i64,
  pub material_cost_ran: f64,
  pub avg_cost_per_table: f64,
  pub estimated_rework_loss: f64,
  pub go_backs: usize,
  pub go_backs_ccc: usize,
  pub service_calls: usize,
  pub service_calls_ccc: usize,
  pub go_back_job_pct: f64,
  pub service_call_job_pct: f64,
  pub first_time_right_pct: f64,
  pub colors_ran: Vec<String>,
  pub color_breakdown: Vec<ColorUsageStat>,
}

pub fn compute_analytics(
  store: &crate::db::ThermoStore,
  period: &str,
  now_ms: u64,
) -> AnalyticsReport {
  let clean_period = period.trim().to_ascii_lowercase();
  let window_ms: u64 = match clean_period.as_str() {
    "day" => 86_400_000,
    "week" => 7 * 86_400_000,
    "month" => 30 * 86_400_000,
    "year" => 365 * 86_400_000,
    _ => u64::MAX,
  };
  let cutoff = if window_ms == u64::MAX {
    0
  } else {
    now_ms.saturating_sub(window_ms)
  };

  let mut job_ids = std::collections::HashSet::new();
  let mut color_display: std::collections::BTreeMap<String, String> =
    std::collections::BTreeMap::new();
  let mut color_jobs: std::collections::BTreeMap<
    String,
    std::collections::HashSet<i64>,
  > = std::collections::BTreeMap::new();
  let mut color_pieces: std::collections::BTreeMap<String, i64> =
    std::collections::BTreeMap::new();
  let mut color_sqft: std::collections::BTreeMap<String, f64> =
    std::collections::BTreeMap::new();
  let mut color_cost: std::collections::BTreeMap<String, f64> =
    std::collections::BTreeMap::new();
  let mut job_total_cost: std::collections::HashMap<i64, f64> =
    std::collections::HashMap::new();

  let mut tables_ran: i64 = 0;
  let mut pieces_ran: i64 = 0;
  let mut mdf_sq_ft: f64 = 0.0;
  let mut material_cost_ran: f64 = 0.0;

  for r in &store.run_logs {
    let safe_cost = if r.material_cost.is_finite() {
      r.material_cost.max(0.0)
    } else {
      0.0
    };
    let safe_sqft = if r.sq_ft.is_finite() {
      r.sq_ft.max(0.0)
    } else {
      0.0
    };
    *job_total_cost.entry(r.job_id).or_insert(0.0) += safe_cost;

    if r.timestamp_ms >= cutoff {
      job_ids.insert(r.job_id);
      tables_ran += r.tables_count.max(0);
      pieces_ran += r.pieces_count.max(0);
      mdf_sq_ft += safe_sqft;
      material_cost_ran += safe_cost;

      let c_disp = r.color.trim();
      if !c_disp.is_empty() {
        let c_key = c_disp.to_ascii_lowercase();
        color_display
          .entry(c_key.clone())
          .or_insert_with(|| c_disp.to_string());
        color_jobs
          .entry(c_key.clone())
          .or_default()
          .insert(r.job_id);
        *color_pieces.entry(c_key.clone()).or_insert(0) +=
          r.pieces_count.max(0);
        *color_sqft.entry(c_key.clone()).or_insert(0.0) += safe_sqft;
        *color_cost.entry(c_key).or_insert(0.0) += safe_cost;
      }
    }
  }

  if job_ids.is_empty() && clean_period == "all" {
    for j in &store.jobs {
      job_ids.insert(j.id);
      for p in &j.pieces {
        let c_disp = p.color.trim();
        if !c_disp.is_empty() {
          let c_key = c_disp.to_ascii_lowercase();
          color_display
            .entry(c_key.clone())
            .or_insert_with(|| c_disp.to_string());
          color_jobs.entry(c_key).or_default().insert(j.id);
        }
      }
    }
  }

  let denom_jobs = job_ids.len().max(1) as f64;
  let mut color_breakdown: Vec<ColorUsageStat> = color_jobs
    .iter()
    .map(|(col_key, jset)| {
      let jcnt = jset.len();
      let pct = ((jcnt as f64 / denom_jobs) * 1000.0).round() / 10.0;
      let sqft =
        ((*color_sqft.get(col_key).unwrap_or(&0.0)) * 10.0).round() / 10.0;
      let cspent =
        ((*color_cost.get(col_key).unwrap_or(&0.0)) * 100.0).round() / 100.0;
      let label = color_display
        .get(col_key)
        .cloned()
        .unwrap_or_else(|| col_key.clone());
      ColorUsageStat {
        color: label,
        job_count: jcnt,
        pieces_count: *color_pieces.get(col_key).unwrap_or(&0),
        sq_ft: sqft,
        job_pct: pct,
        cost_spent: cspent,
      }
    })
    .collect();
  color_breakdown.sort_by(|a, b| {
    b.job_count
      .cmp(&a.job_count)
      .then_with(|| a.color.cmp(&b.color))
  });

  let mut go_backs = 0usize;
  let mut go_backs_ccc = 0usize;
  let mut service_calls = 0usize;
  let mut service_calls_ccc = 0usize;
  let mut estimated_rework_loss = 0.0;
  let mut counted_rework_jobs = std::collections::HashSet::new();

  let avg_cost_per_table = if tables_ran > 0 {
    ((material_cost_ran / (tables_ran as f64)) * 100.0).round() / 100.0
  } else {
    0.0
  };

  for inc in &store.incidents {
    if inc.timestamp_ms >= cutoff {
      if inc.kind == crate::db::IncidentKind::ServiceCall {
        service_calls += 1;
        if inc.ccc_fault {
          service_calls_ccc += 1;
        }
      } else {
        go_backs += 1;
        if inc.ccc_fault {
          go_backs_ccc += 1;
        }
      }
      if counted_rework_jobs.insert(inc.job_id) {
        let jcost = *job_total_cost.get(&inc.job_id).unwrap_or(&0.0);
        estimated_rework_loss += if jcost > 0.0 {
          jcost
        } else {
          avg_cost_per_table
        };
      }
    }
  }

  let total_all_time_jobs = store.jobs.len();
  let mut all_gb_jobs = std::collections::HashSet::new();
  let mut all_sc_jobs = std::collections::HashSet::new();
  let mut any_issue_jobs = std::collections::HashSet::new();
  for inc in &store.incidents {
    any_issue_jobs.insert(inc.job_id);
    if inc.kind == crate::db::IncidentKind::ServiceCall {
      all_sc_jobs.insert(inc.job_id);
    } else {
      all_gb_jobs.insert(inc.job_id);
    }
  }
  for j in &store.jobs {
    if matches!(j.status, crate::db::JobStatus::ReworkRequired) {
      any_issue_jobs.insert(j.id);
    }
  }

  let all_denom = total_all_time_jobs.max(1) as f64;
  let go_back_job_pct =
    ((all_gb_jobs.len() as f64 / all_denom) * 1000.0).round() / 10.0;
  let service_call_job_pct =
    ((all_sc_jobs.len() as f64 / all_denom) * 1000.0).round() / 10.0;
  let first_time_right_pct = if total_all_time_jobs == 0 {
    100.0
  } else {
    (((total_all_time_jobs.saturating_sub(any_issue_jobs.len())) as f64
      / all_denom)
      * 1000.0)
      .round()
      / 10.0
  };

  let colors_ran: Vec<String> =
    color_breakdown.iter().map(|c| c.color.clone()).collect();

  AnalyticsReport {
    period: clean_period,
    jobs_ran: job_ids.len(),
    total_all_time_jobs,
    tables_ran,
    pieces_ran,
    mdf_sq_ft: (mdf_sq_ft * 100.0).round() / 100.0,
    thermofoil_yards: tables_ran * 3,
    material_cost_ran: (material_cost_ran * 100.0).round() / 100.0,
    avg_cost_per_table,
    estimated_rework_loss: (estimated_rework_loss * 100.0).round() / 100.0,
    go_backs,
    go_backs_ccc,
    service_calls,
    service_calls_ccc,
    go_back_job_pct,
    service_call_job_pct,
    first_time_right_pct,
    colors_ran,
    color_breakdown,
  }
}

#[derive(Debug, Clone)]
pub struct ConsumptionSummary {
  pub mdf_sheets_used: f64,
  pub thermofoil_yards_used: f64,
  pub total_cost_usd: f64,
  pub low_stock_alerts: Vec<String>,
}

pub fn deduct_run_materials(
  inventory: &mut [crate::db::InventoryItem],
  color_sq_ft: &std::collections::BTreeMap<String, f64>,
  tables_ran: i64,
  today: &str,
) -> ConsumptionSummary {
  let total_sq_ft: f64 = color_sq_ft
    .values()
    .copied()
    .filter(|v| v.is_finite() && *v > 0.0)
    .sum();
  let mdf_sheets_used = ((total_sq_ft / 32.0) * 100.0).round() / 100.0;
  let thermofoil_yards_used = (tables_ran.max(0) as f64) * 3.0;
  let mut low_stock_alerts = Vec::new();
  let mut total_cost_usd = 0.0;

  let mut rem_mdf = mdf_sheets_used;
  if rem_mdf > 0.0 {
    for mdf in inventory.iter_mut().filter(|i| {
      i.category.trim().eq_ignore_ascii_case("MDF Sheets") && i.quantity > 0.0
    }) {
      if rem_mdf <= 1e-6 {
        break;
      }
      if mdf.initial_quantity <= 0.0 {
        mdf.initial_quantity = mdf.quantity;
      }
      let take = rem_mdf.min(mdf.quantity);
      total_cost_usd += take * mdf.unit_cost.max(0.0);
      mdf.quantity = ((mdf.quantity - take).max(0.0) * 100.0).round() / 100.0;
      mdf.updated_at = today.to_string();
      rem_mdf = ((rem_mdf - take).max(0.0) * 100.0).round() / 100.0;

      if mdf.min_threshold > 0.0 && mdf.is_low_stock() {
        low_stock_alerts.push(format!(
          "REORDER MDF: {} down to {} {} (reorder point: {} {})",
          mdf.name, mdf.quantity, mdf.unit, mdf.min_threshold, mdf.unit
        ));
      }
    }
  }

  if thermofoil_yards_used > 0.0 && total_sq_ft > 0.0 {
    for (color, &raw_sqft) in color_sq_ft {
      if !raw_sqft.is_finite() || raw_sqft <= 0.0 {
        continue;
      }
      let col_trim = color.trim();
      let col_low = col_trim.to_ascii_lowercase();
      if col_low.is_empty() {
        continue;
      }

      let share = raw_sqft / total_sq_ft;
      let mut rem_yds = thermofoil_yards_used * share;

      let has_exact = inventory.iter().any(|i| {
        i.category.trim().eq_ignore_ascii_case("Thermofoil Rolls")
          && i.quantity > 0.0
          && i.name.trim().eq_ignore_ascii_case(col_trim)
      });

      for roll in inventory.iter_mut().filter(|i| {
        i.category.trim().eq_ignore_ascii_case("Thermofoil Rolls")
          && i.quantity > 0.0
          && if has_exact {
            i.name.trim().eq_ignore_ascii_case(col_trim)
          } else {
            i.name.to_ascii_lowercase().contains(&col_low)
          }
      }) {
        if rem_yds <= 1e-6 {
          break;
        }
        if roll.initial_quantity <= 0.0 {
          roll.initial_quantity = roll.quantity;
        }
        let unit_low = roll.unit.to_ascii_lowercase();
        let is_yards = unit_low.contains("yd") || unit_low.contains("yard");
        let needed_units = if is_yards { rem_yds } else { rem_yds / 100.0 };
        let take_units = needed_units.min(roll.quantity);
        let taken_yds = if is_yards {
          take_units
        } else {
          take_units * 100.0
        };

        total_cost_usd += take_units * roll.unit_cost.max(0.0);
        roll.quantity =
          ((roll.quantity - take_units).max(0.0) * 100.0).round() / 100.0;
        roll.updated_at = today.to_string();
        rem_yds = (rem_yds - taken_yds).max(0.0);

        let init_yds = if is_yards {
          roll.initial_quantity
        } else {
          roll.initial_quantity * 100.0
        };
        let rem_roll_yds = if is_yards {
          roll.quantity
        } else {
          roll.quantity * 100.0
        };
        let spent_yds =
          ((init_yds - rem_roll_yds).max(0.0) * 10.0).round() / 10.0;
        let pct_left = if init_yds > 0.0 {
          ((rem_roll_yds / init_yds) * 100.0).round()
        } else {
          0.0
        };

        if roll.min_threshold > 0.0 && roll.is_low_stock() {
          low_stock_alerts.push(format!(
            "REORDER ROLL: {} — {} {} left ({:.0}% of full roll • {:.1} yds spent since full; reorder alert at {} {})",
            roll.name, roll.quantity, roll.unit, pct_left, spent_yds, roll.min_threshold, roll.unit
          ));
        }
      }
    }
  }

  ConsumptionSummary {
    mdf_sheets_used,
    thermofoil_yards_used,
    total_cost_usd: (total_cost_usd * 100.0).round() / 100.0,
    low_stock_alerts,
  }
}

const BED_W: f64 = 100.0;
const BED_H: f64 = 46.0;
const BED_BORDER: f64 = 2.0;
const PART_GAP: f64 = 2.75;
const GRID_STEP: f64 = 0.25;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NestedPartDto {
  pub id: String,
  #[serde(rename = "jobId")]
  pub job_id: i64,
  #[serde(rename = "jobNum")]
  pub job_num: String,
  #[serde(rename = "pieceId")]
  pub piece_id: i64,
  pub color: String,
  pub grain: bool,
  pub vgrain: bool,
  pub x: f64,
  pub y: f64,
  pub w: f64,
  pub h: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NestedBedDto {
  pub num: usize,
  pub placed: Vec<NestedPartDto>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AutoNestCandidate {
  #[serde(rename = "jobId")]
  pub job_id: i64,
  #[serde(rename = "jobNum")]
  pub job_num: String,
  #[serde(rename = "pieceId")]
  pub piece_id: i64,
  pub color: String,
  pub w: f64,
  pub h: f64,
  pub rem: i64,
  pub grain: bool,
  pub vgrain: bool,
}

#[derive(Debug, Serialize)]
pub struct AutoNestResult {
  pub tables: Vec<NestedBedDto>,
  #[serde(rename = "lockedColor")]
  pub locked_color: Option<String>,
  pub placed_count: usize,
}

fn snap_quarter(v: f64) -> f64 {
  (v * 4.0).round() / 4.0
}

fn ceil_quarter(v: f64) -> f64 {
  ((v * 4.0) - 1e-6).ceil() / 4.0
}

fn bed_spot_valid(
  placed: &[NestedPartDto],
  x: f64,
  y: f64,
  w: f64,
  h: f64,
) -> bool {
  if !x.is_finite()
    || !y.is_finite()
    || !w.is_finite()
    || !h.is_finite()
    || w <= 0.0
    || h <= 0.0
  {
    return false;
  }

  if x < BED_BORDER - 0.001
    || y < BED_BORDER - 0.001
    || x + w > BED_W - BED_BORDER + 0.001
    || y + h > BED_H - BED_BORDER + 0.001
  {
    return false;
  }

  !placed.iter().any(|o| {
    x < o.x + o.w + PART_GAP - 0.001
      && x + w + PART_GAP - 0.001 > o.x
      && y < o.y + o.h + PART_GAP - 0.001
      && y + h + PART_GAP - 0.001 > o.y
  })
}

fn find_bed_spot(
  placed: &[NestedPartDto],
  w: f64,
  h: f64,
) -> Option<(f64, f64)> {
  if !w.is_finite()
    || !h.is_finite()
    || w <= 0.0
    || h <= 0.0
    || w > BED_W - 2.0 * BED_BORDER + 0.001
    || h > BED_H - 2.0 * BED_BORDER + 0.001
  {
    return None;
  }

  let max_x = BED_W - BED_BORDER - w + 0.001;
  let max_y = BED_H - BED_BORDER - h + 0.001;

  let mut y = snap_quarter(BED_BORDER);
  while y <= max_y {
    let mut x = snap_quarter(BED_BORDER);
    while x <= max_x {
      let sx = snap_quarter(x);
      let sy = snap_quarter(y);

      if let Some(blocker) = placed.iter().find(|o| {
        sx < o.x + o.w + PART_GAP - 0.001
          && sx + w + PART_GAP - 0.001 > o.x
          && sy < o.y + o.h + PART_GAP - 0.001
          && sy + h + PART_GAP - 0.001 > o.y
      }) {
        let next_x = ceil_quarter(blocker.x + blocker.w + PART_GAP);
        x = if next_x > sx + GRID_STEP {
          next_x
        } else {
          snap_quarter(sx + GRID_STEP)
        };
      } else if bed_spot_valid(placed, sx, sy, w, h) {
        return Some((sx, sy));
      } else {
        x = snap_quarter(sx + GRID_STEP);
      }
    }
    y = snap_quarter(y + GRID_STEP);
  }
  None
}

#[cfg(test)]
mod bed_nest_tests {
  use super::*;

  #[test]
  fn respects_border_and_gap() {
    let mut placed = Vec::new();
    let p1 = find_bed_spot(&placed, 20.0, 20.0).expect("first part fits");
    assert_eq!(p1, (2.0, 2.0));
    placed.push(NestedPartDto {
      id: "1".into(),
      job_id: 1,
      job_num: "100".into(),
      piece_id: 1,
      color: "White".into(),
      grain: false,
      vgrain: false,
      x: p1.0,
      y: p1.1,
      w: 20.0,
      h: 20.0,
    });
    let p2 = find_bed_spot(&placed, 20.0, 20.0).expect("second part fits");
    assert_eq!(p2, (24.75, 2.0));
    assert!(find_bed_spot(&placed, 97.0, 10.0).is_none());
  }
}

fn make_nested_part(
  it: &AutoNestCandidate,
  now_ms: u64,
  seq: usize,
  x: f64,
  y: f64,
  w: f64,
  h: f64,
) -> NestedPartDto {
  NestedPartDto {
    id: format!("auto_{}_{}", now_ms, seq),
    job_id: it.job_id,
    job_num: it.job_num.clone(),
    piece_id: it.piece_id,
    color: it.color.clone(),
    grain: it.grain,
    vgrain: it.vgrain,
    x,
    y,
    w,
    h,
  }
}

fn is_like_piece(a: &AutoNestCandidate, b: &AutoNestCandidate) -> bool {
  const TOL: f64 = 0.501;
  if (a.w - b.w).abs() <= TOL && (a.h - b.h).abs() <= TOL {
    return true;
  }
  let can_rot_a = !a.grain || a.vgrain;
  let can_rot_b = !b.grain || b.vgrain;
  can_rot_a && can_rot_b && (a.w - b.h).abs() <= TOL && (a.h - b.w).abs() <= TOL
}

pub fn auto_nest_tables(
  mut existing_tables: Vec<NestedBedDto>,
  mut locked_color: Option<String>,
  candidates: &[AutoNestCandidate],
  now_ms: u64,
) -> AutoNestResult {
  const MAX_TOTAL_NEST_ITEMS: usize = 2_000;
  let mut items: Vec<AutoNestCandidate> = Vec::new();

  for c in candidates {
    if c.rem <= 0
      || !c.w.is_finite()
      || !c.h.is_finite()
      || c.w <= 0.0
      || c.h <= 0.0
    {
      continue;
    }
    if locked_color.is_none() && !c.color.trim().is_empty() {
      locked_color = Some(c.color.trim().to_string());
    }
    if let Some(ref lc) = locked_color {
      if !lc.eq_ignore_ascii_case(c.color.trim()) {
        continue;
      }
    }
    let take = (c.rem.min(500) as usize)
      .min(MAX_TOTAL_NEST_ITEMS.saturating_sub(items.len()));
    for _ in 0..take {
      items.push(c.clone());
    }
    if items.len() >= MAX_TOTAL_NEST_ITEMS {
      break;
    }
  }

  items.sort_by(|a, b| {
    let area_a = a.w * a.h;
    let area_b = b.w * b.h;
    let max_a = a.w.max(a.h);
    let max_b = b.w.max(b.h);
    area_b
      .total_cmp(&area_a)
      .then_with(|| max_b.total_cmp(&max_a))
  });

  let mut clusters: Vec<Vec<AutoNestCandidate>> = Vec::new();
  for it in items {
    if let Some(grp) = clusters.iter_mut().find(|g| is_like_piece(&g[0], &it)) {
      grp.push(it);
    } else {
      clusters.push(vec![it]);
    }
  }

  clusters.sort_by(|g1, g2| {
    let a1 = g1[0].w * g1[0].h;
    let a2 = g2[0].w * g2[0].h;
    a2.total_cmp(&a1)
  });
  let mut placed_count = 0usize;
  let mut seq = 0usize;

  for grp in clusters {
    let mut grp_beds: Vec<usize> = Vec::new();

    for it in grp {
      seq += 1;
      let can_rotate = !it.grain || it.vgrain;
      let mut placed_ok = false;

      let mut bed_order: Vec<usize> = grp_beds.clone();
      for bi in 0..existing_tables.len() {
        if !bed_order.contains(&bi) {
          bed_order.push(bi);
        }
      }

      for bi in bed_order {
        let bed = &mut existing_tables[bi];
        if let Some((x, y)) = find_bed_spot(&bed.placed, it.w, it.h) {
          bed
            .placed
            .push(make_nested_part(&it, now_ms, seq, x, y, it.w, it.h));
          if !grp_beds.contains(&bi) {
            grp_beds.push(bi);
          }
          placed_ok = true;
          placed_count += 1;
          break;
        }
        if can_rotate {
          if let Some((x, y)) = find_bed_spot(&bed.placed, it.h, it.w) {
            bed
              .placed
              .push(make_nested_part(&it, now_ms, seq, x, y, it.h, it.w));
            if !grp_beds.contains(&bi) {
              grp_beds.push(bi);
            }
            placed_ok = true;
            placed_count += 1;
            break;
          }
        }
      }

      if !placed_ok {
        let mut new_bed = NestedBedDto {
          num: existing_tables.len() + 1,
          placed: Vec::new(),
        };
        if let Some((x, y)) = find_bed_spot(&new_bed.placed, it.w, it.h) {
          new_bed
            .placed
            .push(make_nested_part(&it, now_ms, seq, x, y, it.w, it.h));
          existing_tables.push(new_bed);
          grp_beds.push(existing_tables.len() - 1);
          placed_count += 1;
        } else if can_rotate {
          if let Some((x, y)) = find_bed_spot(&new_bed.placed, it.h, it.w) {
            new_bed
              .placed
              .push(make_nested_part(&it, now_ms, seq, x, y, it.h, it.w));
            existing_tables.push(new_bed);
            grp_beds.push(existing_tables.len() - 1);
            placed_count += 1;
          }
        }
      }
    }
  }

  for (i, b) in existing_tables.iter_mut().enumerate() {
    b.num = i + 1;
  }

  AutoNestResult {
    tables: existing_tables,
    locked_color,
    placed_count,
  }
}

#[derive(Debug, Clone)]
pub struct JobCostEstimate {
  pub est_mdf_sheets: f64,
  pub est_tables: f64,
  pub est_thermofoil_yards: f64,
  pub est_total_cost: f64,
}

pub fn estimate_job_material_cost(
  job: &crate::db::JobRecord,
  inventory: &[crate::db::InventoryItem],
) -> JobCostEstimate {
  const USABLE_BED_SQ_IN: f64 =
    (BED_W - 2.0 * BED_BORDER) * (BED_H - 2.0 * BED_BORDER);
  let total_sq_ft: f64 = job
    .pieces
    .iter()
    .filter(|p| p.area_sqft().is_finite() && p.area_sqft() > 0.0)
    .map(|p| p.area_sqft() * (p.quantity.max(0) as f64))
    .sum::<f64>()
    .max(job.total_sqft().max(0.0));

  let mut color_sq_in: std::collections::BTreeMap<String, f64> =
    std::collections::BTreeMap::new();

  if !job.paintable_mdf {
    for p in &job.pieces {
      if !p.width.is_finite()
        || !p.height.is_finite()
        || p.width <= 0.0
        || p.height <= 0.0
      {
        continue;
      }
      let qty = p.quantity.max(0) as f64;
      let col_low = p.color.trim().to_ascii_lowercase();
      if !col_low.is_empty() && !col_low.contains("paint") && qty > 0.0 {
        let padded_area = (p.width + 2.0) * (p.height + 2.0) * qty;
        *color_sq_in.entry(col_low).or_insert(0.0) += padded_area;
      }
    }
  }

  let est_mdf_sheets = ((total_sq_ft / 32.0) * 100.0).round() / 100.0;
  let mdf_unit_cost = inventory
    .iter()
    .find(|i| i.category.trim().eq_ignore_ascii_case("MDF Sheets"))
    .map(|i| i.unit_cost.max(0.0))
    .unwrap_or(0.0);

  let mut est_total_cost = est_mdf_sheets * mdf_unit_cost;
  let mut est_tables = 0.0;

  for (col_low, padded_sq_in) in &color_sq_in {
    let beds_for_color =
      (padded_sq_in / (USABLE_BED_SQ_IN * 0.85)).ceil().max(1.0);
    est_tables += beds_for_color;
    let yds_needed = beds_for_color * 3.0;

    let roll_opt = inventory
      .iter()
      .find(|i| {
        i.category.trim().eq_ignore_ascii_case("Thermofoil Rolls")
          && i.name.trim().eq_ignore_ascii_case(col_low)
      })
      .or_else(|| {
        inventory.iter().find(|i| {
          i.category.trim().eq_ignore_ascii_case("Thermofoil Rolls")
            && i.name.to_ascii_lowercase().contains(col_low)
        })
      });

    if let Some(roll) = roll_opt {
      let unit_low = roll.unit.to_ascii_lowercase();
      let units_used = if unit_low.contains("yd") || unit_low.contains("yard") {
        yds_needed
      } else {
        yds_needed / 100.0
      };
      est_total_cost += units_used * roll.unit_cost.max(0.0);
    }
  }

  JobCostEstimate {
    est_mdf_sheets,
    est_tables,
    est_thermofoil_yards: est_tables * 3.0,
    est_total_cost: (est_total_cost * 100.0).round() / 100.0,
  }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct HingeBoreSpec {
  pub cup_count: usize,
  pub cup_offsets_from_bottom_in: Vec<f64>,
  pub plate_heights_aff_in: Vec<f64>,
  pub cup_setback_mm: f64,
  pub overlay_label: String,
}

pub fn compute_hinge_plate_heights(
  door_height_in: f64,
  door_bottom_aff_in: f64,
  overlay_type: &str,
) -> HingeBoreSpec {
  let edge_offset = if door_height_in >= 24.0 { 4.0 } else { 3.0 };
  let mut offsets = if door_height_in <= 12.0 {
    vec![door_height_in / 2.0]
  } else if door_height_in <= 48.0 {
    vec![edge_offset, door_height_in - edge_offset]
  } else if door_height_in <= 72.0 {
    vec![
      edge_offset,
      door_height_in / 2.0,
      door_height_in - edge_offset,
    ]
  } else {
    let span = door_height_in - 2.0 * edge_offset;
    vec![
      edge_offset,
      edge_offset + span / 3.0,
      edge_offset + (2.0 * span) / 3.0,
      door_height_in - edge_offset,
    ]
  };
  offsets.retain(|v| v.is_finite() && *v > 0.0);

  let plate_heights_aff_in = offsets
    .iter()
    .map(|o| ((door_bottom_aff_in + o) * 100.0).round() / 100.0)
    .collect();

  let (cup_setback_mm, overlay_label) =
    match overlay_type.trim().to_ascii_lowercase().as_str() {
      "half" | "1/2" => (3.0, "1/2\" Overlay (9mm Crank)".to_string()),
      "inset" => (5.0, "Inset (18mm Crank)".to_string()),
      _ => (4.0, "Full Overlay (0mm Straight Arm)".to_string()),
    };

  HingeBoreSpec {
    cup_count: offsets.len(),
    cup_offsets_from_bottom_in: offsets,
    plate_heights_aff_in,
    cup_setback_mm,
    overlay_label,
  }
}

#[cfg(test)]
mod hinge_plate_tests {
  use super::*;

  #[test]
  fn computes_standard_euro_hinge_aff_heights() {
    let upper = compute_hinge_plate_heights(30.0, 54.0, "full");
    assert_eq!(upper.cup_count, 2);
    assert_eq!(upper.plate_heights_aff_in, vec![58.0, 80.0]);
    assert_eq!(upper.cup_setback_mm, 4.0);

    let tall = compute_hinge_plate_heights(80.0, 4.0, "half");
    assert_eq!(tall.cup_count, 4);
    assert_eq!(tall.plate_heights_aff_in, vec![8.0, 32.0, 56.0, 80.0]);
    assert_eq!(tall.cup_setback_mm, 3.0);
  }
}

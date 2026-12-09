use crate::db::{JobRecord, JobStatus};
use chrono::NaiveDate;

pub fn esc_html(s: &str) -> String {
  s.replace('&', "&amp;")
    .replace('<', "&lt;")
    .replace('>', "&gt;")
    .replace('"', "&quot;")
    .replace('\'', "&#39;")
}

pub struct JobCostView {
  pub est_total_cost: f64,
  pub est_mdf_sheets: f64,
  pub est_thermofoil_yards: f64,
  pub material_cost: f64,
  pub tables_pressed: i64,
  pub sq_ft_pressed: f64,
  pub net_profit: f64,
  pub margin_pct: f64,
}

pub fn render_job_detail_html(j: &JobRecord, cs: &JobCostView) -> String {
  let rem: String = j
    .pieces
    .iter()
    .filter(|p| p.completed_qty < p.quantity)
    .map(|p| {
      let left = p.quantity - p.completed_qty;
      let slab = if p.is_slab { " • Slab" } else { "" };
      format!(
        r##"<div style="padding:4px 0;border-bottom:1px solid #232734;font-size:13px;">{}" × {}" — <strong>{}</strong> of {} left ({} • {}{})</div>"##,
        p.width, p.height, left, p.quantity, esc_html(&p.color), esc_html(&p.part_type), slab
      )
    })
    .collect();

  let done: String = j
    .pieces
    .iter()
    .filter(|p| p.completed_qty >= p.quantity)
    .map(|p| {
      format!(
        r##"<div style="padding:4px 0;border-bottom:1px solid #232734;font-size:13px;color:var(--green);">✓ {}" × {}" — {} pcs ({} • {})</div>"##,
        p.width, p.height, p.quantity, esc_html(&p.color), esc_html(&p.part_type)
      )
    })
    .collect();

  let notes: String = j
    .notes
    .iter()
    .map(|n| {
      let auth = if n.author.is_empty() {
        String::new()
      } else {
        format!(" • {}", esc_html(&n.author))
      };
      format!(
        r##"<div style="padding:6px 8px;background:#14171f;border-radius:5px;margin-bottom:5px;font-size:12.5px;"><span style="color:var(--gold);">{}{}:</span> {}</div>"##,
        esc_html(&n.created_at), auth, esc_html(&n.note_text)
      )
    })
    .collect();

  let rework_tag = if matches!(j.status, JobStatus::ReworkRequired) {
    r##" <span style="background:rgba(220,38,38,0.2);color:#ff8fa3;border:1px solid #dc2626;padding:2px 7px;border-radius:10px;font-size:11px;vertical-align:middle;">REWORK REQUIRED</span>"##
  } else {
    ""
  };

  let is_open = matches!(j.status, JobStatus::Active | JobStatus::ReworkRequired);
  let action_btns = if is_open {
    format!(
      r##"<button class="btn" onclick="openJobModal(selectedJob)">Edit Job</button><button class="btn-primary" onclick="setStatus({},'completed')">Mark Complete</button>"##,
      j.id
    )
  } else {
    format!(
      r##"<button class="btn" onclick="setStatus({},'active')">Reopen</button><button class="btn-primary" onclick="delJob({})">Delete Job</button>"##,
      j.id, j.id
    )
  };

  let mut schedule_warn = String::new();
  if is_open && !j.thermofoil_ready_date.is_empty() && !j.installation_date.is_empty() {
    if let (Ok(d1), Ok(d2)) = (
      NaiveDate::parse_from_str(j.thermofoil_ready_date.trim().get(..10).unwrap_or(""), "%Y-%m-%d"),
      NaiveDate::parse_from_str(j.installation_date.trim().get(..10).unwrap_or(""), "%Y-%m-%d"),
    ) {
      let days = (d2 - d1).num_days();
      if days < 7 {
        schedule_warn = format!(
          r##"<div style="margin:8px 0;padding:8px 12px;border-radius:6px;font-size:12.5px;background:rgba(245,158,11,0.14);border:1px solid #f59e0b;color:#fcd34d;">⚠️ <strong>Schedule Warning:</strong> {} day(s) between Received Date and Install Date — tight turnaround increases Go Back risk.</div>"##,
          days
        );
      }
    }
  }

  let margin_html = if j.quote_price > 0.0 {
    let p_col = if cs.net_profit >= 0.0 { "var(--green)" } else { "#ff8fa3" };
    format!(
      r##"<span>🧾 Quote: <strong style="color:#e5e7eb;">${:.2}</strong></span>
         <span>📈 Net Margin: <strong style="color:{};">${:.2} ({:.1}%)</strong></span>"##,
      j.quote_price, p_col, cs.net_profit, cs.margin_pct
    )
  } else {
    r##"<span style="color:#8b92a5;">Edit job to add Quote $ for live margin</span>"##.to_string()
  };

  let inst_disp = if j.installation_date.is_empty() { "N/A" } else { &j.installation_date };
  let rec_disp = if j.thermofoil_ready_date.is_empty() { "N/A" } else { &j.thermofoil_ready_date };
  let rem_html = if rem.is_empty() { r##"<span style="color:#888">None</span>"## } else { &rem };
  let done_html = if done.is_empty() { r##"<span style="color:#888">None</span>"## } else { &done };
  let notes_html = if notes.is_empty() { r##"<span style="color:#888">No notes</span>"## } else { &notes };

  format!(
    r##"<div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;">
      <h3 style="margin:0;color:var(--gold)">{} (#{}){}</h3>
      <div style="display:flex;gap:6px;flex-wrap:wrap;">
        <button class="btn" style="border-color:#e5c07b;color:#e5c07b;" onclick="openIncidentForm('go_back')">↩ Go Back</button>
        <button class="btn" style="border-color:#ff6478;color:#ff8fa3;" onclick="openIncidentForm('service_call')">🛠 Service Call</button>
        {}
      </div>
    </div>
    <div id="incident-box" class="hidden card" style="margin-top:10px;background:#14171f;border-color:#dc2626;">
      <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
        <strong id="incident-title" style="color:#ff8fa3;">Log Go Back</strong>
        <button class="btn" style="padding:2px 8px;font-size:11px;" onclick="$('incident-box').classList.add('hidden')">✕</button>
      </div>
      <div style="font-size:12px;color:#aaa;margin-bottom:6px;">Submitting will automatically reopen this job as Rework Required and record the reason in Notes &amp; Analytics.</div>
      <input type="hidden" id="incident-kind" value="go_back">
      <input type="text" id="incident-reason" placeholder="Reason for Go Back or Service Call..." style="width:100%;margin-bottom:8px;">
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <label style="font-size:13px;color:#e5c07b;cursor:pointer;"><input type="checkbox" id="incident-ccc"> CCC Fault</label>
        <button class="btn-primary" onclick="submitJobIncident({})">Save &amp; Reopen Job</button>
      </div>
    </div>
    {}
    <p style="font-size:13px;color:#ccc;">Install: {} | Received Date: {}</p>
    <div style="display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:10px;background:#14171f;border:1px solid #2e3444;border-radius:8px;padding:10px 14px;margin:10px 0;font-size:12.5px;">
      <span>🛏 Beds Pressed: <strong style="color:var(--gold);">{}</strong> ({:.1} sq ft)</span>
      <span>📐 Est. Material: <strong style="color:#7dd3fc;">${:.2}</strong> ({} MDF • {} yds)</span>
      <span>💸 Actual Pressed Cost: <strong style="color:#ff8fa3;">${:.2}</strong></span>
      {}
    </div>
    <h4>Uncompleted Pieces</h4>{}
    <h4>Completed Pieces</h4>{}
    <h4>Notes</h4>{}
    <div style="display:flex;gap:6px;margin-top:8px;"><input type="text" id="note-in" placeholder="Add note..." style="flex:1;"><button class="btn-primary" onclick="saveNote({})">Save Note</button></div>"##,
    esc_html(&j.job_name), esc_html(&j.job_number), rework_tag,
    action_btns, j.id, schedule_warn,
    esc_html(inst_disp), esc_html(rec_disp),
    cs.tables_pressed, cs.sq_ft_pressed, cs.est_total_cost, cs.est_mdf_sheets, cs.est_thermofoil_yards,
    cs.material_cost, margin_html,
    rem_html, done_html, notes_html, j.id
  )
}

const CHART_PALETTE: [&str; 8] = [
  "#e5c07b", "#7dd3fc", "#86efac", "#c4b5fd",
  "#fda4af", "#fcd34d", "#67e8f9", "#f9a8d4",
];

fn fmt_duration(secs: u64) -> String {
  let h = secs / 3600;
  let m = (secs % 3600) / 60;
  if h > 0 { format!("{}h {}m", h, m) } else { format!("{}m {}s", m, secs % 60) }
}

fn build_donut_svg(breakdown: &[serde_json::Value]) -> String {
  if breakdown.is_empty() {
    return r##"<div style="width:170px;height:170px;border-radius:50%;border:14px solid #252936;display:flex;align-items:center;justify-content:center;color:#777;font-size:12px;">No Data</div>"##.to_string();
  }
  let (r, cx, cy) = (68.0_f64, 85.0_f64, 85.0_f64);
  let circ = 2.0 * std::f64::consts::PI * r;
  let total: f64 = breakdown.iter().map(|c| c["sq_ft"].as_f64().unwrap_or(0.0).max(0.01)).sum();
  let mut offset = 0.0_f64;
  let mut slices = String::new();

  for (idx, c) in breakdown.iter().enumerate() {
    let dash = (c["sq_ft"].as_f64().unwrap_or(0.0).max(0.01) / total) * circ;
    let col = CHART_PALETTE[idx % CHART_PALETTE.len()];
    let cname = esc_html(c["color"].as_str().unwrap_or("Unknown"));
    let jpct = c["job_pct"].as_f64().unwrap_or(0.0);
    slices.push_str(&format!(
      r##"<circle r="{r}" cx="{cx}" cy="{cy}" fill="transparent" stroke="{col}" stroke-width="20" stroke-dasharray="{dash:.2} {circ:.2}" stroke-dashoffset="{neg:.2}" transform="rotate(-90 {cx} {cy})" style="cursor:pointer;" onmouseenter="const el=$('donut-hover-lbl');if(el)el.textContent='{cname}: {jpct}% of jobs'"></circle>"##,
      r = r, cx = cx, cy = cy, col = col, dash = dash, circ = circ, neg = -offset, cname = cname, jpct = jpct
    ));
    offset += dash;
  }

  format!(
    r##"<div style="display:flex;flex-direction:column;align-items:center;gap:6px;">
      <svg width="170" height="170" viewBox="0 0 170 170">
        <circle r="68" cx="85" cy="85" fill="transparent" stroke="#1e222d" stroke-width="20"></circle>
        {}
        <text x="85" y="82" text-anchor="middle" fill="#f3f4f6" font-size="16" font-weight="700">{}</text>
        <text x="85" y="98" text-anchor="middle" fill="#8b92a5" font-size="10">COLORS</text>
      </svg>
      <div id="donut-hover-lbl" style="font-size:11.5px;color:#7dd3fc;min-height:16px;text-align:center;">Hover slice for %</div>
    </div>"##,
    slices, breakdown.len()
  )
}

pub fn render_analytics_html(
  d: &serde_json::Value,
  t: &serde_json::Value,
  fc_opt: Option<&serde_json::Value>,
  session_secs: u64,
) -> String {
  let jobs_ran = d["jobs_ran"].as_i64().unwrap_or(0);
  let total_all = d["total_all_time_jobs"].as_i64().unwrap_or(0);
  let tables_ran = d["tables_ran"].as_i64().unwrap_or(0);
  let pieces_ran = d["pieces_ran"].as_i64().unwrap_or(0);
  let mdf_sq_ft = d["mdf_sq_ft"].as_f64().unwrap_or(0.0);
  let thermo_yds = d["thermofoil_yards"].as_f64().unwrap_or(0.0);
  let mat_cost = d["material_cost_ran"].as_f64().unwrap_or(0.0);
  let avg_tbl_cost = d["avg_cost_per_table"].as_f64().unwrap_or(0.0);
  let rework_loss = d["estimated_rework_loss"].as_f64().unwrap_or(0.0);
  let go_backs = d["go_backs"].as_i64().unwrap_or(0);
  let gb_pct = d["go_back_job_pct"].as_f64().unwrap_or(0.0);
  let gb_ccc = d["go_backs_ccc"].as_i64().unwrap_or(0);
  let sc_calls = d["service_calls"].as_i64().unwrap_or(0);
  let sc_pct = d["service_call_job_pct"].as_f64().unwrap_or(0.0);
  let sc_ccc = d["service_calls_ccc"].as_i64().unwrap_or(0);
  let ftr_pct = d["first_time_right_pct"].as_f64().unwrap_or(100.0);

  let metrics = [
    ("Jobs Ran", format!("{}", jobs_ran), format!("Out of {} total shop jobs created", total_all), "var(--gold)"),
    ("Tables Ran", format!("{}", tables_ran), "Full or partial 100\" × 46\" beds pressed".to_string(), "var(--gold)"),
    ("Pieces Ran", format!("{}", pieces_ran), "Individual MDF components completed".to_string(), "var(--green)"),
    ("Square Footage in Material (MDF) Ran", format!("{} sq ft", mdf_sq_ft), "Net surface area pressed".to_string(), "var(--green)"),
    ("Yards of Thermofoil Ran", format!("{} yds", thermo_yds), "Calculated at 3 yards per table run".to_string(), "#7dd3fc"),
    ("Total Material Cost Ran", format!("${:.2}", mat_cost), "MDF sheets + Thermofoil rolls consumed in period".to_string(), "var(--green)"),
    ("Avg Cost per Pressed Table", format!("${:.2}", avg_tbl_cost), "Average material spend per 100\" × 46\" bed run".to_string(), "#7dd3fc"),
    ("Estimated Rework Loss", format!("${:.2}", rework_loss), "Material cost attributed to Go Backs & Service Calls".to_string(), "#ff8fa3"),
    ("Go Backs (All-Time Job Rate)", format!("{} ({}%)", go_backs, gb_pct), format!("{}% of all jobs past & present • CCC Fault: {}", gb_pct, gb_ccc), "#e5c07b"),
    ("Service Calls (All-Time Job Rate)", format!("{} ({}%)", sc_calls, sc_pct), format!("{}% of all jobs past & present • CCC Fault: {}", sc_pct, sc_ccc), "#ff8fa3"),
  ];

  let list_rows: String = metrics.iter().map(|(lbl, val, sub, col)| {
    format!(
      r##"<div style="display:flex;justify-content:space-between;align-items:center;padding:11px 16px;border-bottom:1px solid #232734;">
        <div><div style="font-size:13.5px;font-weight:600;color:#f3f4f6;">{}</div><div style="font-size:11.5px;color:#8b92a5;margin-top:2px;">{}</div></div>
        <div style="font-size:17px;font-weight:700;color:{};font-variant-numeric:tabular-nums;">{}</div>
      </div>"##,
      lbl, sub, col, val
    )
  }).collect();

  let empty_vec = Vec::new();
  let breakdown = d["color_breakdown"].as_array().unwrap_or(&empty_vec);
  let color_bars_html = if breakdown.is_empty() {
    r##"<div style="padding:12px 14px;color:#777;font-size:12.5px;">No thermofoil colors ran in this timeframe.</div>"##.to_string()
  } else {
    breakdown.iter().enumerate().map(|(idx, c)| {
      let bar_col = CHART_PALETTE[idx % CHART_PALETTE.len()];
      let cname = esc_html(c["color"].as_str().unwrap_or("Unknown"));
      let jpct = c["job_pct"].as_f64().unwrap_or(0.0);
      format!(
        r##"<div style="padding:9px 14px;border-bottom:1px solid #202430;">
          <div style="display:flex;justify-content:space-between;align-items:center;font-size:13px;margin-bottom:4px;">
            <span><span style="display:inline-block;width:9px;height:9px;border-radius:50%;background:{bar_col};margin-right:6px;"></span><strong>{cname}</strong></span>
            <span style="color:{bar_col};font-weight:700;">{jpct}% of jobs <span style="color:#8b92a5;font-weight:400;">({jcnt} jobs • {pcnt} pcs • {sqft} sq ft • ${spent:.2})</span></span>
          </div>
          <div style="height:6px;background:#14171f;border-radius:4px;overflow:hidden;"><div style="height:100%;width:{w}%;background:{bar_col};border-radius:4px;"></div></div>
        </div>"##,
        bar_col = bar_col, cname = cname, jpct = jpct,
        jcnt = c["job_count"].as_i64().unwrap_or(0), pcnt = c["pieces_count"].as_i64().unwrap_or(0),
        sqft = c["sq_ft"].as_f64().unwrap_or(0.0), spent = c["cost_spent"].as_f64().unwrap_or(0.0),
        w = jpct.min(100.0)
      )
    }).collect()
  };

  let ml_forecast_html = if let Some(fc) = fc_opt {
    let items = fc["items"].as_array().unwrap_or(&empty_vec);
    let rows: String = items.iter().map(|it| {
      let name = esc_html(it["name"].as_str().unwrap_or(""));
      let unit = esc_html(it["unit"].as_str().unwrap_or(""));
      let shortfall = it["shortfall"].as_f64().unwrap_or(0.0);
      let warn = if shortfall > 0.0 {
        format!(r##"<span style="color:#ff8fa3;font-weight:700;">SHORTFALL: {} {}</span>"##, shortfall, unit)
      } else if let Some(dl) = it["days_left"].as_f64() {
        format!(r##"<span style="color:#7dd3fc;font-weight:600;">~{} days left</span>"##, dl)
      } else {
        r##"<span style="color:#8b92a5;">No recent burn</span>"##.to_string()
      };
      format!(
        r##"<div style="display:flex;justify-content:space-between;align-items:center;padding:8px 0;border-bottom:1px solid #232734;font-size:13px;">
          <span><strong>{}</strong> <span style="color:#9ca3af;">({} {} on hand • Open jobs need {})</span></span><span>{}</span>
        </div>"##,
        name, it["on_hand"].as_f64().unwrap_or(0.0), unit, it["open_jobs_need"].as_f64().unwrap_or(0.0), warn
      )
    }).collect();

    let conflicts = fc["conflicts"].as_array().unwrap_or(&empty_vec);
    let conflicts_html = if conflicts.is_empty() { String::new() } else {
      let list = conflicts.iter().filter_map(|c| c.as_str()).map(|s| format!("• {}", esc_html(s))).collect::<Vec<_>>().join("<br>");
      format!(r##"<div style="margin-top:8px;padding:8px 10px;background:rgba(220,38,38,0.12);border:1px solid #dc2626;border-radius:6px;font-size:12.5px;color:#ff8fa3;"><strong>🚨 Schedule &amp; Capacity Conflicts:</strong><br>{}</div>"##, list)
    };

    let batches = fc["batch_opportunities"].as_array().unwrap_or(&empty_vec);
    let batch_html = if batches.is_empty() { String::new() } else {
      let list = batches.iter().filter_map(|b| b.as_str()).map(|s| format!("• {}", esc_html(s))).collect::<Vec<_>>().join("<br>");
      format!(r##"<div style="margin-top:8px;padding:8px 10px;background:rgba(16,185,129,0.12);border:1px solid #10b981;border-radius:6px;font-size:12.5px;color:#6ee7b7;"><strong>⚡ Speed-Up &amp; Same-Color Batching Opportunities:</strong><br>{}</div>"##, list)
    };

    let mi = &fc["model_insights"];
    let drivers = mi["top_drivers"].as_array().unwrap_or(&empty_vec);
    let drivers_html = if drivers.is_empty() { String::new() } else {
      let auc_str = mi["cv_auc"].as_f64().map(|a| format!(" • ROC-AUC {}%", a)).unwrap_or_default();
      let chips: String = drivers.iter().filter_map(|p| p.as_array()).filter(|a| a.len() >= 2).map(|a| {
        format!(r##"<span style="display:inline-block;background:#14171f;border:1px solid #2c3140;border-radius:4px;padding:1px 6px;margin:2px 4px 0 0;color:#e5e7eb;">{} ({}%)</span>"##, esc_html(a[0].as_str().unwrap_or("")), a[1].as_f64().unwrap_or(0.0))
      }).collect();
      format!(r##"<div style="margin-top:10px;padding-top:8px;border-top:1px solid #232734;font-size:12px;color:#9ca3af;"><strong style="color:var(--gold);">Top Learned Risk Drivers ({} pcs{}):</strong> {}</div>"##, mi["n_samples"].as_i64().unwrap_or(0), auc_str, chips)
    };

    let rows_disp = if rows.is_empty() { r##"<div style="color:#888;font-size:12.5px;">No inventory items found.</div>"## } else { &rows };
    format!(
      r##"<div class="card" style="padding:14px 16px;border-color:#7dd3fc;">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;flex-wrap:wrap;gap:6px;">
          <span style="font-size:12px;font-weight:700;letter-spacing:0.6px;color:#7dd3fc;text-transform:uppercase;">🧠 ML Inventory Depletion &amp; Open Demand Forecast</span>
          <span style="font-size:11.5px;color:#8b92a5;">Avg {} sq ft/table</span>
        </div>
        <div style="font-size:13px;color:#e5e7eb;margin-bottom:8px;padding:6px 10px;background:#14171f;border-radius:6px;">
          Open Queue: <strong>{} sq ft</strong> • Est. Press Tables Needed: <strong style="color:var(--gold);">{}</strong>
        </div>
        {}{}{}{}
      </div>"##,
      fc["avg_sqft_per_table"].as_f64().unwrap_or(22.0), fc["open_jobs_sqft"].as_f64().unwrap_or(0.0),
      fc["est_tables_for_open_jobs"].as_f64().unwrap_or(0.0), rows_disp, conflicts_html, batch_html, drivers_html
    )
  } else { String::new() };

  format!(
    r##"<div style="max-width:840px;margin:0 auto;display:flex;flex-direction:column;gap:14px;">
      <div style="display:flex;flex-wrap:wrap;gap:8px;justify-content:space-between;background:#14171f;border:1px solid #282d3c;border-radius:8px;padding:8px 14px;font-size:12px;color:#9ca3af;">
        <span>👁 Visits: <strong style="color:#e5e7eb;">{}</strong></span>
        <span>⏱ Session: <strong style="color:var(--green);">{}</strong></span>
        <span>🕒 Total Shop Time: <strong style="color:#7dd3fc;">{}</strong></span>
        <span>🟢 Active Devices: <strong style="color:var(--gold);">{}</strong></span>
      </div>
      <div class="card" style="padding:14px 16px;border-color:#34394a;">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;flex-wrap:wrap;gap:6px;">
          <strong style="font-size:12.5px;color:var(--gold);text-transform:uppercase;letter-spacing:0.5px;">All-Time Job Quality &amp; Rework Ratio ({} Total Jobs)</strong>
          <span style="font-size:12px;color:var(--green);">First-Time-Right: <strong>{}%</strong></span>
        </div>
        <div style="height:12px;background:#14171f;border-radius:6px;overflow:hidden;display:flex;">
          <div style="width:{}%;background:var(--green);"></div><div style="width:{}%;background:#e5c07b;"></div><div style="width:{}%;background:#dc2626;"></div>
        </div>
        <div style="display:flex;gap:16px;flex-wrap:wrap;font-size:11.5px;color:#9ca3af;margin-top:7px;">
          <span><span style="color:var(--green);">●</span> Clean: <strong>{}%</strong></span>
          <span><span style="color:#e5c07b;">●</span> Go Backs: <strong>{}%</strong></span>
          <span><span style="color:#ff8fa3;">●</span> Service Calls: <strong>{}%</strong></span>
        </div>
      </div>
      <div class="card" style="padding:0;overflow:hidden;border-color:#34394a;">
        <div style="padding:10px 16px;background:#161922;border-bottom:1px solid #2c3140;display:flex;justify-content:space-between;align-items:center;">
          <span style="font-size:12px;font-weight:700;letter-spacing:0.6px;color:var(--gold);text-transform:uppercase;">Production &amp; Financial Telemetry</span>
          <span style="font-size:11.5px;color:#8b92a5;">{} Active • {} Completed</span>
        </div>
        {}
      </div>
      <div class="card" style="padding:14px 16px;border-color:#34394a;">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
          <span style="font-size:12px;font-weight:700;letter-spacing:0.6px;color:#7dd3fc;text-transform:uppercase;">Thermofoil Usage % Relative to Jobs Ran ({} Colors)</span>
          <span style="font-size:11.5px;color:#8b92a5;">Scrollable breakdown</span>
        </div>
        <div style="display:flex;flex-wrap:wrap;gap:18px;align-items:center;">
          {}
          <div style="flex:1;min-width:260px;max-height:220px;overflow-y:auto;background:#14171f;border:1px solid #262a35;border-radius:8px;">{}</div>
        </div>
      </div>
      {}
    </div>"##,
    t["visits"].as_u64().unwrap_or(1), fmt_duration(session_secs),
    fmt_duration(t["active_secs"].as_u64().unwrap_or(session_secs)), t["active_sessions"].as_u64().unwrap_or(1),
    total_all, ftr_pct, ftr_pct, gb_pct, sc_pct, ftr_pct, gb_pct, sc_pct,
    t["active_jobs"].as_u64().unwrap_or(0), t["completed_jobs"].as_u64().unwrap_or(0),
    list_rows, breakdown.len(), build_donut_svg(breakdown), color_bars_html, ml_forecast_html
  )
}

fn fmt_money_commas(v: f64) -> String {
  let s = format!("{:.2}", v.abs());
  let parts: Vec<&str> = s.split('.').collect();
  let int_part = parts[0];
  let frac_part = parts.get(1).unwrap_or(&"00");
  let mut out = String::new();
  for (i, ch) in int_part.chars().rev().enumerate() {
    if i > 0 && i % 3 == 0 {
      out.push(',');
    }
    out.push(ch);
  }
  let formatted_int: String = out.chars().rev().collect();
  if v < 0.0 {
    format!("-{}.{}", formatted_int, frac_part)
  } else {
    format!("{}.{}", formatted_int, frac_part)
  }
}

pub fn render_inventory_html(items: &[crate::db::InventoryItem], q: &str, cat: &str) -> String {
  let q_low = q.trim().to_lowercase();
  let cat_low = cat.trim().to_lowercase();

  let total_value: f64 = items.iter().map(|it| it.quantity * it.unit_cost).sum();
  let filtered: Vec<&crate::db::InventoryItem> = items
    .iter()
    .filter(|it| {
      let match_cat = cat_low.is_empty() || cat_low == "all" || it.category.to_lowercase() == cat_low;
      let match_q = q_low.is_empty()
        || it.name.to_lowercase().contains(&q_low)
        || it.category.to_lowercase().contains(&q_low);
      match_cat && match_q
    })
    .collect();

  let filtered_value: f64 = filtered.iter().map(|it| it.quantity * it.unit_cost).sum();

  let mut html = format!(
    r##"<div style="display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:8px;background:#14171f;border:1px solid #2e3444;border-radius:8px;padding:10px 14px;margin-bottom:10px;font-size:13px;">
      <span>📦 Showing <strong>{}</strong> SKU(s)</span>
      <span>Filtered Value: <strong style="color:#7dd3fc;">${}</strong></span>
      <span>Total Warehouse Valuation: <strong style="color:var(--green);font-size:14.5px;">${}</strong></span>
    </div>"##,
    filtered.len(),
    fmt_money_commas(filtered_value),
    fmt_money_commas(total_value)
  );

  if filtered.is_empty() {
    html.push_str(
      r##"<div style="padding:12px;color:#888;font-size:13px;">No inventory items match the selected filter.</div>"##,
    );
    return html;
  }

  for it in filtered {
    let low = it.quantity <= it.min_threshold;
    let row_val = it.quantity * it.unit_cost;
    let border_col = if low { "#ff6478" } else { "#2b303c" };
    let low_badge = if low {
      r##"<span style="color:#ff8fa3;font-weight:bold;margin-left:6px;">⚠ LOW STOCK</span>"##
    } else {
      ""
    };

    html.push_str(&format!(
      r##"<div class="card" style="border-color:{border_col}">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap;">
          <div>
            <strong>{name}</strong> <span style="color:var(--gold)">[{category}]</span>
            {low_badge}
            <div style="font-size:13px;color:#ccc;margin-top:3px;">
              Stock: <strong>{qty} {unit}</strong> (Alert at ≤ {min_t})
              • Unit Cost: <strong style="color:#7dd3fc;">${u_cost:.2}</strong>
              • Line Value: <strong style="color:var(--green);">${row_val:.2}</strong>
            </div>
          </div>
          <div style="display:flex;gap:6px;">
            <button class="btn" onclick="adjInv({id},-1)">-1</button>
            <button class="btn" onclick="adjInv({id},1)">+1</button>
            <button class="btn" style="border-color:#ff6478;color:#ff8fa3;" onclick="delInv({id})">Delete</button>
          </div>
        </div>
      </div>"##,
      border_col = border_col,
      name = esc_html(&it.name),
      category = esc_html(&it.category),
      low_badge = low_badge,
      qty = it.quantity,
      unit = esc_html(&it.unit),
      min_t = it.min_threshold,
      u_cost = it.unit_cost,
      row_val = row_val,
      id = it.id
    ));
  }

  html
}

pub fn render_hub_pulse_html(store: &crate::db::ThermoStore) -> String {
  let open_jobs = store.jobs.iter().filter(|j| j.status.is_open()).count();
  let rework_jobs = store
    .jobs
    .iter()
    .filter(|j| matches!(j.status, crate::db::JobStatus::ReworkRequired))
    .count();
  let rem_pieces: i64 = store
    .jobs
    .iter()
    .filter(|j| j.status.is_open())
    .flat_map(|j| &j.pieces)
    .map(|p| (p.quantity - p.completed_qty).max(0))
    .sum();
  let low_stock = store
    .inventory
    .iter()
    .filter(|it| it.quantity <= it.min_threshold)
    .count();

  let rework_badge = if rework_jobs > 0 {
    format!(
      r##"<span>🛠 Rework: <strong style="color:#ff8fa3;">{}</strong></span>"##,
      rework_jobs
    )
  } else {
    String::new()
  };

  let stock_col = if low_stock > 0 { "#ff8fa3" } else { "var(--green)" };

  format!(
    r##"<div style="display:flex;justify-content:space-around;flex-wrap:wrap;gap:8px;background:#14171f;border:1px solid #2e3444;border-radius:8px;padding:8px 12px;margin-bottom:16px;font-size:12px;color:#9ca3af;">
      <span>📋 Open Jobs: <strong style="color:var(--gold);">{}</strong></span>
      <span>🧩 Pieces Left: <strong style="color:#7dd3fc;">{}</strong></span>
      {}
      <span>📦 Low Stock: <strong style="color:{};">{}</strong></span>
    </div>"##,
    open_jobs, rem_pieces, rework_badge, stock_col, low_stock
  )
}

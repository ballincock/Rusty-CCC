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
    .filter(|p| !p.is_complete())
    .map(|p| {
      let slab = if p.is_slab { " • Slab" } else { "" };
      format!(
        r##"<div style="padding:4px 0;border-bottom:1px solid #232734;font-size:13px;">{}" × {}" — <strong>{}</strong> of {} left ({} • {}{})</div>"##,
        p.width,
        p.height,
        p.remaining_qty(),
        p.quantity,
        esc_html(&p.color),
        esc_html(&p.part_type),
        slab
      )
    })
    .collect();

  let done: String = j
    .pieces
    .iter()
    .filter(|p| p.is_complete())
    .map(|p| {
      format!(
        r##"<div style="padding:4px 0;border-bottom:1px solid #232734;font-size:13px;color:var(--green);">✓ {}" × {}" — {} pcs ({} • {})</div>"##,
        p.width,
        p.height,
        p.quantity,
        esc_html(&p.color),
        esc_html(&p.part_type)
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
        esc_html(&n.created_at),
        auth,
        esc_html(&n.note_text)
      )
    })
    .collect();

  let rework_tag = if matches!(j.status, JobStatus::ReworkRequired) {
    r##" <span style="background:rgba(220,38,38,0.2);color:#ff8fa3;border:1px solid #dc2626;padding:2px 7px;border-radius:10px;font-size:11px;vertical-align:middle;">REWORK REQUIRED</span>"##
  } else {
    ""
  };

  let is_open = j.status.is_open();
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
  if is_open
    && !j.thermofoil_ready_date.is_empty()
    && !j.installation_date.is_empty()
  {
    if let (Ok(d1), Ok(d2)) = (
      NaiveDate::parse_from_str(
        j.thermofoil_ready_date.trim().get(..10).unwrap_or(""),
        "%Y-%m-%d",
      ),
      NaiveDate::parse_from_str(
        j.installation_date.trim().get(..10).unwrap_or(""),
        "%Y-%m-%d",
      ),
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
    let p_col = if cs.net_profit >= 0.0 {
      "var(--green)"
    } else {
      "#ff8fa3"
    };
    format!(
      r##"<span>🧾 Quote: <strong style="color:#e5e7eb;">${:.2}</strong></span>
         <span>📈 Net Margin: <strong style="color:{};">${:.2} ({:.1}%)</strong></span>"##,
      j.quote_price, p_col, cs.net_profit, cs.margin_pct
    )
  } else {
    r##"<span style="color:#8b92a5;">Edit job to add Quote $ for live margin</span>"##.to_string()
  };

  let inst_disp = if j.installation_date.is_empty() {
    "N/A"
  } else {
    &j.installation_date
  };
  let rec_disp = if j.thermofoil_ready_date.is_empty() {
    "N/A"
  } else {
    &j.thermofoil_ready_date
  };
  let rem_html = if rem.is_empty() {
    r##"<span style="color:#888">None</span>"##
  } else {
    &rem
  };
  let done_html = if done.is_empty() {
    r##"<span style="color:#888">None</span>"##
  } else {
    &done
  };
  let notes_html = if notes.is_empty() {
    r##"<span style="color:#888">No notes</span>"##
  } else {
    &notes
  };

  format!(
    r##"<div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;">
      <h3 style="margin:0;color:var(--gold)">{} (#{}){}</h3>
      <div style="display:flex;gap:6px;flex-wrap:wrap;">
        <button class="btn" style="border-color:#e5c07b;color:#e5c07b;" onclick="openIncidentForm('go_back')">↩ Go Back</button>
        <button class="btn" style="border-color:#ff6478;color:#ff8fa3;" onclick="openIncidentForm('service_call')">🛠 Service Call</button>
        <button class="btn" style="border-color:#7dd3fc;color:#7dd3fc;" onclick="openJobTravelerPdf({})">🖨 Print Traveler PDF</button>
        <button class="btn" style="border-color:#c084fc;color:#d8b4fe;" onclick="openCloset3D(selectedJob)">🧊 3D Closet View</button>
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
    <p style="font-size:13px;color:#ccc;">Install: {} | Received Date: {} | Total Area: <strong>{:.1} sq ft</strong> ({} pcs left)</p>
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
    esc_html(&j.job_name),
    esc_html(&j.job_number),
    rework_tag,
    j.id,
    action_btns,
    j.id,
    schedule_warn,
    esc_html(inst_disp),
    esc_html(rec_disp),
    j.total_sqft(),
    j.remaining_pieces(),
    cs.tables_pressed,
    cs.sq_ft_pressed,
    cs.est_total_cost,
    cs.est_mdf_sheets,
    cs.est_thermofoil_yards,
    cs.material_cost,
    margin_html,
    rem_html,
    done_html,
    notes_html,
    j.id
  )
}

const CHART_PALETTE: [&str; 8] = [
  "#e5c07b", "#7dd3fc", "#86efac", "#c4b5fd", "#fda4af", "#fcd34d", "#67e8f9",
  "#f9a8d4",
];

fn fmt_duration(secs: u64) -> String {
  let h = secs / 3600;
  let m = (secs % 3600) / 60;
  if h > 0 {
    format!("{}h {}m", h, m)
  } else {
    format!("{}m {}s", m, secs % 60)
  }
}

fn build_donut_svg(breakdown: &[serde_json::Value]) -> String {
  if breakdown.is_empty() {
    return r##"<div style="width:170px;height:170px;border-radius:50%;border:14px solid #252936;display:flex;align-items:center;justify-content:center;color:#777;font-size:12px;">No Data</div>"##.to_string();
  }
  let (r, cx, cy) = (68.0_f64, 85.0_f64, 85.0_f64);
  let circ = 2.0 * std::f64::consts::PI * r;
  let total: f64 = breakdown
    .iter()
    .map(|c| c["sq_ft"].as_f64().unwrap_or(0.0).max(0.01))
    .sum();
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
    slices,
    breakdown.len()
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
    (
      "Jobs Ran",
      format!("{}", jobs_ran),
      format!("Out of {} total shop jobs created", total_all),
      "var(--gold)",
    ),
    (
      "Tables Ran",
      format!("{}", tables_ran),
      "Full or partial 100\" × 46\" beds pressed".to_string(),
      "var(--gold)",
    ),
    (
      "Pieces Ran",
      format!("{}", pieces_ran),
      "Individual MDF components completed".to_string(),
      "var(--green)",
    ),
    (
      "Square Footage in Material (MDF) Ran",
      format!("{} sq ft", mdf_sq_ft),
      "Net surface area pressed".to_string(),
      "var(--green)",
    ),
    (
      "Yards of Thermofoil Ran",
      format!("{} yds", thermo_yds),
      "Calculated at 3 yards per table run".to_string(),
      "#7dd3fc",
    ),
    (
      "Total Material Cost Ran",
      format!("${:.2}", mat_cost),
      "MDF sheets + Thermofoil rolls consumed in period".to_string(),
      "var(--green)",
    ),
    (
      "Avg Cost per Pressed Table",
      format!("${:.2}", avg_tbl_cost),
      "Average material spend per 100\" × 46\" bed run".to_string(),
      "#7dd3fc",
    ),
    (
      "Estimated Rework Loss",
      format!("${:.2}", rework_loss),
      "Material cost attributed to Go Backs & Service Calls".to_string(),
      "#ff8fa3",
    ),
    (
      "Go Backs (All-Time Job Rate)",
      format!("{} ({}%)", go_backs, gb_pct),
      format!(
        "{}% of all jobs past & present • CCC Fault: {}",
        gb_pct, gb_ccc
      ),
      "#e5c07b",
    ),
    (
      "Service Calls (All-Time Job Rate)",
      format!("{} ({}%)", sc_calls, sc_pct),
      format!(
        "{}% of all jobs past & present • CCC Fault: {}",
        sc_pct, sc_ccc
      ),
      "#ff8fa3",
    ),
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
    let conflicts_html = if conflicts.is_empty() {
      String::new()
    } else {
      let list = conflicts
        .iter()
        .filter_map(|c| c.as_str())
        .map(|s| format!("• {}", esc_html(s)))
        .collect::<Vec<_>>()
        .join("<br>");
      format!(
        r##"<div style="margin-top:8px;padding:8px 10px;background:rgba(220,38,38,0.12);border:1px solid #dc2626;border-radius:6px;font-size:12.5px;color:#ff8fa3;"><strong>🚨 Schedule &amp; Capacity Conflicts:</strong><br>{}</div>"##,
        list
      )
    };

    let batches = fc["batch_opportunities"].as_array().unwrap_or(&empty_vec);
    let batch_html = if batches.is_empty() {
      String::new()
    } else {
      let list = batches
        .iter()
        .filter_map(|b| b.as_str())
        .map(|s| format!("• {}", esc_html(s)))
        .collect::<Vec<_>>()
        .join("<br>");
      format!(
        r##"<div style="margin-top:8px;padding:8px 10px;background:rgba(16,185,129,0.12);border:1px solid #10b981;border-radius:6px;font-size:12.5px;color:#6ee7b7;"><strong>⚡ Speed-Up &amp; Same-Color Batching Opportunities:</strong><br>{}</div>"##,
        list
      )
    };

    let mi = &fc["model_insights"];
    let drivers = mi["top_drivers"].as_array().unwrap_or(&empty_vec);
    let drivers_html = if drivers.is_empty() {
      String::new()
    } else {
      let auc_str = mi["cv_auc"]
        .as_f64()
        .map(|a| format!(" • ROC-AUC {}%", a))
        .unwrap_or_default();
      let chips: String = drivers.iter().filter_map(|p| p.as_array()).filter(|a| a.len() >= 2).map(|a| {
        format!(r##"<span style="display:inline-block;background:#14171f;border:1px solid #2c3140;border-radius:4px;padding:1px 6px;margin:2px 4px 0 0;color:#e5e7eb;">{} ({}%)</span>"##, esc_html(a[0].as_str().unwrap_or("")), a[1].as_f64().unwrap_or(0.0))
      }).collect();
      format!(
        r##"<div style="margin-top:10px;padding-top:8px;border-top:1px solid #232734;font-size:12px;color:#9ca3af;"><strong style="color:var(--gold);">Top Learned Risk Drivers ({} pcs{}):</strong> {}</div>"##,
        mi["n_samples"].as_i64().unwrap_or(0),
        auc_str,
        chips
      )
    };

    let rows_disp = if rows.is_empty() {
      r##"<div style="color:#888;font-size:12.5px;">No inventory items found.</div>"##
    } else {
      &rows
    };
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
      fc["avg_sqft_per_table"].as_f64().unwrap_or(22.0),
      fc["open_jobs_sqft"].as_f64().unwrap_or(0.0),
      fc["est_tables_for_open_jobs"].as_f64().unwrap_or(0.0),
      rows_disp,
      conflicts_html,
      batch_html,
      drivers_html
    )
  } else {
    String::new()
  };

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
    t["visits"].as_u64().unwrap_or(1),
    fmt_duration(session_secs),
    fmt_duration(t["active_secs"].as_u64().unwrap_or(session_secs)),
    t["active_sessions"].as_u64().unwrap_or(1),
    total_all,
    ftr_pct,
    ftr_pct,
    gb_pct,
    sc_pct,
    ftr_pct,
    gb_pct,
    sc_pct,
    t["active_jobs"].as_u64().unwrap_or(0),
    t["completed_jobs"].as_u64().unwrap_or(0),
    list_rows,
    breakdown.len(),
    build_donut_svg(breakdown),
    color_bars_html,
    ml_forecast_html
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

pub fn render_inventory_html(
  items: &[crate::db::InventoryItem],
  q: &str,
  cat: &str,
) -> String {
  let q_low = q.trim().to_lowercase();
  let cat_low = cat.trim().to_lowercase();

  let total_value: f64 = items.iter().map(|it| it.line_value()).sum();
  let filtered: Vec<&crate::db::InventoryItem> = items
    .iter()
    .filter(|it| {
      let match_cat = cat_low.is_empty()
        || cat_low == "all"
        || it.category.to_lowercase() == cat_low;
      let match_q = q_low.is_empty()
        || it.name.to_lowercase().contains(&q_low)
        || it.category.to_lowercase().contains(&q_low);
      match_cat && match_q
    })
    .collect();

  let filtered_value: f64 = filtered.iter().map(|it| it.line_value()).sum();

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
    let low = it.is_low_stock();
    let row_val = it.line_value();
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
    .map(|j| j.remaining_pieces())
    .sum();
  let low_stock = store
    .inventory
    .iter()
    .filter(|it| it.is_low_stock())
    .count();

  let rework_badge = if rework_jobs > 0 {
    format!(
      r##"<span>🛠 Rework: <strong style="color:#ff8fa3;">{}</strong></span>"##,
      rework_jobs
    )
  } else {
    String::new()
  };

  let stock_col = if low_stock > 0 {
    "#ff8fa3"
  } else {
    "var(--green)"
  };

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

pub fn render_jobs_list_html(
  jobs: &[crate::db::JobRecord],
  tab: &str,
  q: &str,
  selected_id: Option<i64>,
) -> String {
  let q_low = q.trim().to_lowercase();
  let want_open = tab != "completed";

  let filtered: Vec<&crate::db::JobRecord> = jobs
    .iter()
    .filter(|j| {
      let match_tab = if want_open {
        j.status.is_open()
      } else {
        !j.status.is_open()
      };
      let match_q = q_low.is_empty()
        || j.job_name.to_lowercase().contains(&q_low)
        || j.job_number.to_lowercase().contains(&q_low);
      match_tab && match_q
    })
    .collect();

  if filtered.is_empty() {
    return r##"<div style="padding:12px;color:#888;font-size:13px;">No jobs match this view.</div>"##.to_string();
  }

  filtered
    .iter()
    .map(|j| {
      let border_col = if selected_id == Some(j.id) { "var(--gold)" } else { "#2b303c" };
      let rework_badge = if matches!(j.status, crate::db::JobStatus::ReworkRequired) {
        r##" <span style="color:#ff8fa3;font-size:11px;">[REWORK]</span>"##
      } else {
        ""
      };
      let tot_pcs: i64 = j.pieces.iter().map(|p| p.quantity).sum();
      let done_pcs: i64 = j.pieces.iter().map(|p| p.completed_qty.min(p.quantity)).sum();
      let inst = if j.installation_date.is_empty() { "N/A" } else { &j.installation_date };

      format!(
        r##"<div class="card" style="cursor:pointer;border-color:{border_col}" onclick="loadJobDetail({id})">
          <strong>{name} <span style="color:var(--gold)">#{num}</span></strong>{rework_badge}
          <div style="font-size:12px;color:#aaa;">Install: {inst} • {done_pcs}/{tot_pcs} pcs</div>
        </div>"##,
        border_col = border_col,
        id = j.id,
        name = esc_html(&j.job_name),
        num = esc_html(&j.job_number),
        rework_badge = rework_badge,
        inst = esc_html(inst),
        done_pcs = done_pcs,
        tot_pcs = tot_pcs
      )
    })
    .collect()
}

pub fn render_hinge_jobs_html(
  jobs: &[crate::db::JobRecord],
  selected_id: Option<i64>,
) -> String {
  let open_jobs: Vec<&crate::db::JobRecord> =
    jobs.iter().filter(|j| j.status.is_open()).collect();
  if open_jobs.is_empty() {
    return r##"<div style="padding:12px;color:#888;font-size:13px;">No active jobs available.</div>"##.to_string();
  }
  open_jobs
    .iter()
    .map(|j| {
      let border_col = if selected_id == Some(j.id) { "var(--gold)" } else { "#2b303c" };
      let rework_badge = if matches!(j.status, crate::db::JobStatus::ReworkRequired) {
        r##" <span style="color:#ff8fa3;font-size:11px;">[REWORK]</span>"##
      } else {
        ""
      };
      format!(
        r##"<div class="card" style="cursor:pointer;border-color:{border_col}" data-job-num="{num}" onclick="selectHingeJob({id},this.dataset.jobNum)">          
        <strong>{name}</strong>{rework_badge}<br><small style="color:var(--gold)">#{num}</small>
        </div>"##,
        border_col = border_col,
        id = j.id,
        name = esc_html(&j.job_name),
        num = esc_html(&j.job_number),
        rework_badge = rework_badge
      )
    })
    .collect()
}

pub fn render_hinge_calc_html(
  j: &crate::db::JobRecord,
  drills: &[serde_json::Value],
  handle_mm: f64,
  is_custom_mm: bool,
  selected_idx: usize,
) -> String {
  let sel_idx = if drills.is_empty() || selected_idx >= drills.len() {
    0
  } else {
    selected_idx
  };

  let presets: String = [96.0, 128.0, 160.0, 192.0, 224.0, 256.0]
    .iter()
    .map(|&mm| {
      let cls = if !is_custom_mm && (handle_mm - mm).abs() < 0.01 { "btn-primary" } else { "btn" };
      format!(
        r##"<button class="{}" onclick="isCustomMM=false;handleMM={};renderHingeCalc();">{}mm</button>"##,
        cls, mm as i64, mm as i64
      )
    })
    .collect();

  let rows: String = drills
    .iter()
    .enumerate()
    .map(|(i, r)| {
      let bg = if i == sel_idx { "background:rgba(229,192,123,0.14);" } else { "" };
      let w = r["width"].as_f64().unwrap_or(0.0);
      let h = r["height"].as_f64().unwrap_or(0.0);
      let qty = r["quantity"].as_i64().unwrap_or(0);
      let fits = r["fits"].as_bool().unwrap_or(false);
      if !fits {
        return format!(
          r##"<tr style="cursor:pointer;{}" onclick="selectedDrillIdx={};renderHingeCalc();"><td>{}" × {}"</td><td>{}</td><td colspan="4" style="color:#ff8fa3;">Handle wider than drawer</td></tr>"##,
          bg, i, w, h, qty
        );
      }
      format!(
        r##"<tr style="cursor:pointer;border-bottom:1px solid #262a35;{}" onclick="selectedDrillIdx={};renderHingeCalc();">
          <td style="padding:6px 4px;"><strong>{}" × {}"</strong></td>
          <td>{}</td>
          <td>{}</td>
          <td>{}</td>
          <td style="color:var(--green);">{}</td>
          <td style="color:var(--green);">{}</td>
        </tr>"##,
        bg,
        i,
        w,
        h,
        qty,
        esc_html(r["edge_offset_x"].as_str().unwrap_or("")),
        esc_html(r["center_y"].as_str().unwrap_or("")),
        esc_html(r["hole_1"].as_str().unwrap_or("")),
        esc_html(r["hole_2"].as_str().unwrap_or(""))
      )
    })
    .collect();

  let svg_html = if let Some(sel) = drills.get(sel_idx) {
    let l = sel["width"].as_f64().unwrap_or(12.0).max(1.0);
    let h = sel["height"].as_f64().unwrap_or(6.0).max(1.0);
    let sp = handle_mm / 25.4;
    let ox = ((l - sp) / 2.0).max(0.0);
    let (svg_w, svg_h, pad) = (540.0_f64, 240.0_f64, 42.0_f64);
    let scale = ((svg_w - pad * 2.0) / l).min((svg_h - pad * 2.0) / h);
    let (dw, dh) = (l * scale, h * scale);
    let (x0, y0) = ((svg_w - dw) / 2.0, (svg_h - dh) / 2.0);
    let (h1x, h2x, hy) =
      (x0 + ox * scale, x0 + (l - ox) * scale, y0 + dh / 2.0);
    let fits = sel["fits"].as_bool().unwrap_or(false);

    let inner_svg = if fits {
      let edge_x = esc_html(sel["edge_offset_x"].as_str().unwrap_or(""));
      let cent_y = esc_html(sel["center_y"].as_str().unwrap_or(""));
      format!(
        r##"<line x1="{h1x:.1}" y1="{hy:.1}" x2="{h2x:.1}" y2="{hy:.1}" stroke="#4ade80" stroke-width="3" />
        <line x1="{x0:.1}" y1="{hy:.1}" x2="{h1x:.1}" y2="{hy:.1}" stroke="#e5c07b" stroke-width="2" />
        <text x="{m1:.1}" y="{ty:.1}" fill="#e5c07b" font-size="11" text-anchor="middle">{edge_x}</text>
        <line x1="{h2x:.1}" y1="{hy:.1}" x2="{xr:.1}" y2="{hy:.1}" stroke="#e5c07b" stroke-width="2" />
        <text x="{m2:.1}" y="{ty:.1}" fill="#e5c07b" font-size="11" text-anchor="middle">{edge_x}</text>
        <circle cx="{h1x:.1}" cy="{hy:.1}" r="5.5" fill="#4ade80" stroke="#111" stroke-width="1.5" />
        <circle cx="{h2x:.1}" cy="{hy:.1}" r="5.5" fill="#4ade80" stroke="#111" stroke-width="1.5" />
        <text x="{cx:.1}" y="{by:.1}" fill="#4ade80" font-size="11" text-anchor="middle">Center Y: {cent_y} • Span: {mm}mm</text>"##,
        h1x = h1x,
        h2x = h2x,
        hy = hy,
        x0 = x0,
        xr = x0 + dw,
        m1 = (x0 + h1x) / 2.0,
        m2 = (h2x + x0 + dw) / 2.0,
        ty = hy - 8.0,
        edge_x = edge_x,
        cx = svg_w / 2.0,
        by = hy + 22.0,
        cent_y = cent_y,
        mm = handle_mm
      )
    } else {
      format!(
        r##"<text x="{:.1}" y="{:.1}" fill="#ff8fa3" font-size="12" text-anchor="middle">Handle ({}mm) is wider than {}" drawer</text>"##,
        svg_w / 2.0,
        hy + 4.0,
        handle_mm,
        l
      )
    };

    format!(
      r##"<div class="card" style="margin-top:14px;background:#12151d;border-color:var(--gold);">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
          <strong style="color:var(--gold);">Drawer Front Drill Blueprint — {}" × {}" ({}mm Pull)</strong>
          <span style="font-size:12px;color:#aaa;">Click any row above to preview</span>
        </div>
        <svg viewBox="0 0 {} {}" style="width:100%;max-width:560px;height:auto;display:block;margin:0 auto;">
          <rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="#2b1920" stroke="#e5c07b" stroke-width="2" rx="3" />
          <line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="rgba(255,255,255,0.22)" stroke-dasharray="4 4" />
          {}
          <text x="{:.1}" y="{:.1}" fill="#ccc" font-size="11" text-anchor="middle">Width: {}"</text>
          <text x="{:.1}" y="{:.1}" fill="#ccc" font-size="11" text-anchor="end">{}"</text>
        </svg>
      </div>"##,
      l,
      h,
      handle_mm,
      svg_w as i64,
      svg_h as i64,
      x0,
      y0,
      dw,
      dh,
      x0,
      hy,
      x0 + dw,
      hy,
      inner_svg,
      svg_w / 2.0,
      y0 - 10.0,
      l,
      x0 - 10.0,
      hy + 4.0,
      h
    )
  } else {
    String::new()
  };

  let custom_val = if is_custom_mm {
    format!("{}", handle_mm)
  } else {
    String::new()
  };
  let rows_disp = if rows.is_empty() {
    r##"<tr><td colspan="6" style="color:#777;padding:8px 0;">No drawer pieces in this job.</td></tr>"##
  } else {
    &rows
  };

  let door_plate_rows: String = j
    .pieces
    .iter()
    .filter(|p| !p.is_drawer && !p.is_hamper)
    .map(|p| {
      let bottom_aff = if p.elevation_aff_in > 0.0 {
        p.elevation_aff_in
      } else {
        4.0
      };
      let spec = crate::calc::compute_hinge_plate_heights(
        p.height,
        bottom_aff,
        &p.overlay_type,
      );
      let plates_str = spec
        .plate_heights_aff_in
        .iter()
        .map(|h| format!("{:.2}\"", h))
        .collect::<Vec<_>>()
        .join(", ");
      let bay_lbl = if p.bay_index > 0 {
        format!("Bay #{}", p.bay_index)
      } else {
        "Auto Bay".to_string()
      };
      let h_side = if p.hinge_side.is_empty() {
        "Left"
      } else {
        &p.hinge_side
      };
      format!(
        r##"<tr style="border-bottom:1px solid #262a35;">
          <td style="padding:6px 4px;"><strong>{}" × {}"</strong> <span style="color:#8b92a5;">({})</span></td>
          <td>{}</td>
          <td>{}</td>
          <td>{} ({:.0}mm cup setback)</td>
          <td style="color:#7dd3fc;font-weight:600;">{}</td>
        </tr>"##,
        p.width,
        p.height,
        esc_html(&bay_lbl),
        p.quantity,
        esc_html(h_side),
        esc_html(&spec.overlay_label),
        spec.cup_setback_mm,
        esc_html(&plates_str)
      )
    })
    .collect();

  let door_plates_section = if door_plate_rows.is_empty() {
    String::new()
  } else {
    format!(
      r##"<div style="margin-top:16px;">
        <h4 style="margin:0 0 8px 0;color:#7dd3fc;">32mm Side-Panel Hinge Plate Installation Heights (AFF)</h4>
        <table style="width:100%;border-collapse:collapse;font-size:12.5px;">
          <thead><tr style="border-bottom:1px solid #38bdf8;text-align:left;color:#7dd3fc;"><th>Door (W × H)</th><th>Qty</th><th>Hinge Side</th><th>Overlay &amp; Crank</th><th>Mounting Plate Heights AFF</th></tr></thead>
          <tbody>{}</tbody>
        </table>
      </div>"##,
      door_plate_rows
    )
  };

  format!(
    r##"<div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
      <h3 style="margin:0;color:var(--gold);">{} (#{})</h3>
    </div>
    <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;margin-bottom:12px;">
      <span style="font-size:13px;color:#ccc;">Handle Center-to-Center:</span>
      {}
      <input type="number" placeholder="Custom mm" value="{}" style="width:95px;" onchange="const v=Number(this.value);if(v>0){{isCustomMM=true;handleMM=v;renderHingeCalc();}}">
    </div>
    <table style="width:100%;border-collapse:collapse;font-size:13px;">
      <thead><tr style="border-bottom:1px solid var(--gold);text-align:left;color:var(--gold);"><th>Drawer (L × H)</th><th>Qty</th><th>Edge Offset X</th><th>Center Y</th><th>Hole 1</th><th>Hole 2</th></tr></thead>
      <tbody>{}</tbody>
    </table>
    {}
    {}"##,
    esc_html(&j.job_name),
    esc_html(&j.job_number),
    presets,
    custom_val,
    rows_disp,
    svg_html,
    door_plates_section
  )
}

pub fn render_chat_html(
  me: &str,
  active_peer: &str,
  users: &[serde_json::Value],
  messages: &[serde_json::Value],
) -> (String, String, String, String) {
  let unread = messages
    .iter()
    .filter(|m| {
      !m["readByMe"].as_bool().unwrap_or(false)
        && m["username"].as_str() != Some(me)
    })
    .count();

  let fab_html = if unread > 0 {
    format!(
      r##"Shop Chat <span style="display:inline-block;width:8px;height:8px;border-radius:50%;background:#e5c07b;margin-left:4px;"></span> ({})"##,
      unread
    )
  } else {
    "Shop Chat".to_string()
  };

  let all_unread = messages.iter().any(|m| {
    m["recipient"].as_str() == Some("ALL")
      && !m["readByMe"].as_bool().unwrap_or(false)
      && m["username"].as_str() != Some(me)
  });
  let all_cls = if active_peer == "ALL" {
    "btn-primary"
  } else {
    "btn"
  };
  let all_dot = if all_unread {
    r##"<span style="color:#e5c07b;">●</span>"##
  } else {
    ""
  };

  let mut roster_html = format!(
    r##"<button class="{}" style="padding:3px 9px;font-size:11px;" onclick="selectChatPeer('ALL')">Shop Floor {}</button>"##,
    all_cls, all_dot
  );

  for u in users {
    let uname = u["username"].as_str().unwrap_or("");
    if uname == me || uname.is_empty() {
      continue;
    }
    let online = u["online"].as_bool().unwrap_or(false);
    let dot_col = if online { "#4ade80" } else { "#6b7280" };
    let u_unread = messages.iter().any(|m| {
      m["recipient"].as_str() == Some(me)
        && m["username"].as_str() == Some(uname)
        && !m["readByMe"].as_bool().unwrap_or(false)
    });
    let u_dot = if u_unread {
      r##" <span style="color:#e5c07b;">●</span>"##
    } else {
      ""
    };
    let cls = if active_peer == uname {
      "btn-primary"
    } else {
      "btn"
    };
    let esc_u = esc_html(uname);
    roster_html.push_str(&format!(
      r##"<button class="{}" style="padding:3px 9px;font-size:11px;" data-peer="{}" onclick="selectChatPeer(this.dataset.peer)"><span style="color:{};">●</span> {}{}</button>"##,
      cls, esc_u, dot_col, esc_u, u_dot
    ));
  }

  let title = if active_peer == "ALL" {
    "💬 Shop Floor (All)".to_string()
  } else {
    format!("💬 Direct: {}", active_peer)
  };

  let thread: Vec<&serde_json::Value> = messages
    .iter()
    .filter(|m| {
      let rec = m["recipient"].as_str().unwrap_or("");
      let snd = m["username"].as_str().unwrap_or("");
      if active_peer == "ALL" {
        rec == "ALL"
      } else {
        rec != "ALL"
          && ((snd == me && rec == active_peer)
            || (snd == active_peer && rec == me))
      }
    })
    .collect();

  let feed_html = if thread.is_empty() {
    r##"<span style="color:#777;font-size:12px;">No messages yet.</span>"##
      .to_string()
  } else {
    thread
      .iter()
      .map(|m| {
        let snd = m["username"].as_str().unwrap_or("");
        let mine = snd == me;
        let align = if mine { "right" } else { "left" };
        let name_col = if mine { "var(--gold)" } else { "var(--green)" };
        let bg = if mine { "#3a1d28" } else { "#232733" };
        let rcpt = if mine {
          let seen = m["seen"].as_bool().unwrap_or(false);
          let r_col = if seen { "#4ade80" } else { "#888" };
          let ticks = if seen { "✓✓" } else { "✓" };
          format!(r##" <span style="font-size:10px;color:{};">{}</span>"##, r_col, ticks)
        } else {
          String::new()
        };
        format!(
          r##"<div style="font-size:13px;text-align:{align};"><div><strong style="color:{name_col};">{snd}</strong> <span style="color:#777;font-size:10px;">{ts}</span>{rcpt}</div><div style="display:inline-block;background:{bg};padding:5px 9px;border-radius:8px;margin-top:2px;max-width:85%;text-align:left;word-break:break-word;">{msg}</div></div>"##,
          align = align,
          name_col = name_col,
          snd = esc_html(snd),
          ts = esc_html(m["created_at"].as_str().unwrap_or("")),
          rcpt = rcpt,
          bg = bg,
          msg = esc_html(m["message"].as_str().unwrap_or(""))
        )
      })
      .collect()
  };

  (fab_html, roster_html, title, feed_html)
}

pub fn render_tpl_jobs_html(
  jobs: &[crate::db::JobRecord],
  selected_ids: &std::collections::HashSet<i64>,
  focused_id: Option<i64>,
) -> String {
  let open_jobs: Vec<&crate::db::JobRecord> =
    jobs.iter().filter(|j| j.status.is_open()).collect();
  if open_jobs.is_empty() {
    return r##"<div style="padding:12px;color:#888;font-size:13px;">No active jobs available.</div>"##.to_string();
  }

  let all_checked = open_jobs.iter().all(|j| selected_ids.contains(&j.id));
  let toggle_lbl = if all_checked {
    "Deselect All".to_string()
  } else {
    format!("Select All ({})", open_jobs.len())
  };

  let mut html = format!(
    r##"<div style="display:flex;justify-content:space-between;align-items:center;gap:6px;margin-bottom:8px;font-size:11.5px;">
      <button class="btn" style="padding:3px 8px;font-size:11px;" onclick="toggleAllTplJobs({})">{}</button>
      <span style="color:var(--gold);">{} selected</span>
    </div>"##,
    if all_checked { "false" } else { "true" },
    toggle_lbl,
    selected_ids.len()
  );

  for j in open_jobs {
    let is_checked = selected_ids.contains(&j.id);
    let is_focused = focused_id == Some(j.id);
    let border_col = if is_focused {
      "var(--gold)"
    } else if is_checked {
      "#7dd3fc"
    } else {
      "#2b303c"
    };
    let rework_badge =
      if matches!(j.status, crate::db::JobStatus::ReworkRequired) {
        r##" <span style="color:#ff8fa3;font-size:11px;">[REWORK]</span>"##
      } else {
        ""
      };
    let checked_attr = if is_checked { "checked" } else { "" };

    html.push_str(&format!(
      r##"<div class="card" style="cursor:pointer;display:flex;align-items:flex-start;gap:8px;border-color:{border_col}" onclick="focusTplJob({id})">
        <input type="checkbox" {checked_attr} style="margin-top:3px;cursor:pointer;accent-color:var(--gold);" onclick="event.stopPropagation();toggleTplJobCheck({id},this.checked)">
        <div style="flex:1;">
          <strong>{name}</strong>{rework_badge}<br><small style="color:var(--gold)">#{num}</small>
        </div>
      </div>"##,
      border_col = border_col,
      id = j.id,
      checked_attr = checked_attr,
      name = esc_html(&j.job_name),
      rework_badge = rework_badge,
      num = esc_html(&j.job_number)
    ));
  }

  html
}

pub fn render_admin_html(
  users: &[crate::db::UserAccount],
  verify: &serde_json::Value,
  entries: &[serde_json::Value],
  digest: Option<&serde_json::Value>,
) -> String {
  let valid = verify["valid"].as_bool().unwrap_or(false);
  let total_entries = verify["total_entries"].as_i64().unwrap_or(0);
  let head_hash = verify["head_hash"].as_str().unwrap_or("");
  let short_head: String = head_hash.chars().take(24).collect();

  let chain_banner = if valid {
    format!(
      r##"<div style="padding:10px 14px;border-radius:8px;background:rgba(74,222,128,0.12);border:1px solid var(--green);color:var(--green);margin-bottom:12px;font-size:13px;">
        ✓ <strong>SHA-256 Audit Chain Verified:</strong> {} immutable entries • Head Hash: <code style="font-size:11px;color:#e5e7eb;">{}…</code>
      </div>"##,
      total_entries,
      esc_html(&short_head)
    )
  } else {
    let broken = verify["broken_at_seq"]
      .as_i64()
      .map(|n| n.to_string())
      .unwrap_or_else(|| "?".to_string());
    format!(
      r##"<div style="padding:10px 14px;border-radius:8px;background:rgba(220,38,38,0.2);border:1px solid #dc2626;color:#ff8fa3;margin-bottom:12px;font-size:13px;">
        ⚠ <strong>AUDIT CHAIN TAMPER ALERT:</strong> Verification failed at sequence #{}!
      </div>"##,
      broken
    )
  };

  let health_banner = match digest {
    Some(d) => {
      let count = d["issue_count"].as_u64().unwrap_or(0);
      if count == 0 {
        r##"<div style="padding:10px 14px;border-radius:8px;background:rgba(74,222,128,0.10);border:1px solid #22c55e;color:var(--green);margin-bottom:12px;font-size:13px;">
          ✓ <strong>Workshop Health Digest:</strong> All clear — zero unverified colors, tight turnarounds, missing quotes, or low-stock items.
        </div>"##
          .to_string()
      } else {
        let items_html: String = d["findings"]
          .as_array()
          .map(|arr| {
            arr
              .iter()
              .take(12)
              .map(|f| {
                let sev = f["severity"].as_str().unwrap_or("info");
                let code = f["code"].as_str().unwrap_or("NOTICE");
                let msg = f["msg"].as_str().unwrap_or("");
                let badge_col = match sev {
                  "high" => "#ff8fa3",
                  "warn" => "#fcd34d",
                  _ => "#7dd3fc",
                };
                format!(
                  r##"<li style="margin:3px 0;"><strong style="color:{};">[{}]</strong> {}</li>"##,
                  badge_col,
                  esc_html(code),
                  esc_html(msg)
                )
              })
              .collect()
          })
          .unwrap_or_default();

        format!(
          r##"<div style="padding:10px 14px;border-radius:8px;background:rgba(245,158,11,0.12);border:1px solid #f59e0b;color:#e5e7eb;margin-bottom:12px;font-size:12.5px;">
            <div style="color:#fcd34d;font-weight:bold;margin-bottom:4px;">🩺 Workshop Health Digest — {} Active Notice(s)</div>
            <ul style="margin:0;padding-left:18px;">{}</ul>
          </div>"##,
          count, items_html
        )
      }
    }
    None => r##"<div style="padding:8px 12px;border-radius:8px;background:#14171f;border:1px solid #2e3444;color:#9ca3af;margin-bottom:12px;font-size:12px;">
      ℹ️ Workshop Health Digest offline (Python sidecar starting or unavailable).
    </div>"##
      .to_string(),
  };

  let user_rows: String = users
    .iter()
    .map(|u| {
      let role_str = serde_json::to_value(&u.role)
        .ok()
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "operator".to_string());
      let op_sel = if role_str == "operator" { "selected" } else { "" };
      let ld_sel = if role_str == "lead" { "selected" } else { "" };
      let ad_sel = if role_str == "admin" { "selected" } else { "" };
      let esc_u = esc_html(&u.username);
      format!(
        r##"<div style="display:flex;justify-content:space-between;align-items:center;padding:8px 12px;border-bottom:1px solid #232734;font-size:13px;">
          <div><strong>{u}</strong> <span style="color:#888;font-size:11px;">(Joined {joined})</span></div>
          <select data-user="{u}" onchange="setOperatorRole(this.dataset.user, this.value)" style="background:#14161c;color:#fff;border:1px solid #4a5060;border-radius:5px;padding:4px 8px;">
            <option value="operator" {op_sel}>Operator</option>
            <option value="lead" {ld_sel}>Lead</option>
            <option value="admin" {ad_sel}>Admin</option>
          </select>
        </div>"##,
        u = esc_u,
        joined = esc_html(&u.created_at),
        op_sel = op_sel,
        ld_sel = ld_sel,
        ad_sel = ad_sel
      )
    })
    .collect();

  let audit_rows = if entries.is_empty() {
    r##"<div style="padding:12px;color:#777;font-size:12px;">No audit events recorded yet.</div>"##.to_string()
  } else {
    entries
      .iter()
      .map(|e| {
        let seq = e["seq"].as_i64().unwrap_or(0);
        let ts_ms = e["timestamp_ms"].as_i64().unwrap_or(0);
        let ts_fmt = chrono::DateTime::from_timestamp_millis(ts_ms)
          .map(|dt| dt.with_timezone(&chrono::Local).format("%Y-%m-%d %I:%M:%S %p").to_string())
          .unwrap_or_else(|| ts_ms.to_string());
        format!(
          r##"<div style="padding:8px 12px;border-bottom:1px solid #202430;font-size:12px;">
            <div style="display:flex;justify-content:space-between;color:var(--gold);">
              <span><strong>#{} {}</strong> • {}</span>
              <span style="color:#8b92a5;">{} • by <strong>{}</strong></span>
            </div>
            <div style="color:#d1d5db;margin-top:2px;">{}</div>
            <div style="color:#6b7280;font-size:10.5px;font-family:monospace;margin-top:2px;">SHA-256: {}</div>
          </div>"##,
          seq,
          esc_html(e["action"].as_str().unwrap_or("")),
          esc_html(e["target"].as_str().unwrap_or("")),
          esc_html(&ts_fmt),
          esc_html(e["actor"].as_str().unwrap_or("")),
          esc_html(e["details"].as_str().unwrap_or("")),
          esc_html(e["entry_hash"].as_str().unwrap_or(""))
        )
      })
      .collect()
  };

  format!(
    r##"{chain_banner}
    {health_banner}
    <div class="card" style="padding:0;margin-bottom:12px;overflow:hidden;">
      <div style="padding:8px 12px;background:#161922;border-bottom:1px solid #2c3140;font-size:12px;font-weight:700;color:var(--gold);text-transform:uppercase;">Operator Roles (RBAC)</div>
      {user_rows}
    </div>
    <div class="card" style="padding:0;overflow:hidden;">
      <div style="padding:8px 12px;background:#161922;border-bottom:1px solid #2c3140;font-size:12px;font-weight:700;color:#7dd3fc;text-transform:uppercase;">Recent Cryptographic Audit Log (Last 100)</div>
      <div style="max-height:280px;overflow-y:auto;">{audit_rows}</div>
    </div>"##,
    chain_banner = chain_banner,
    health_banner = health_banner,
    user_rows = user_rows,
    audit_rows = audit_rows
  )
}

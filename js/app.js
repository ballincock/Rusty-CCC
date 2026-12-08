const SCALE = 8.0,
    BED_W = 100,
    BED_H = 46,
    BORDER = 2,
    GAP = 2.75,
    SNAP = 0.25;
const snapQ = v => Math.round(v / SNAP) * SNAP;

window.evtSource = null;
let suppressSse = false,
    currentView = 'hub',
    allJobs = [],
    allInventory = [];
let jobTab = 'active',
    selectedJob = null,
    editJobId = null;
let tplJob = null,
    tplPieces = new Map(),
    tables = [],
    lockedColor = null,
    dragState = null;
let hingeJob = null,
    handleMM = 128,
    isCustomMM = false;
let chatOpen = false,
    activeChatPeer = 'ALL';

async function downloadServerCsv(path, filename) {
    const res = await apiFetch(path);
    if (!res.ok) return showToast('Export failed.');
    const blob = await res.blob();
    const a = el('a', {
        href: URL.createObjectURL(blob),
        download: filename
    });
    a.click();
}

async function toggleSessions() {
    $('sessions-box').classList.toggle('hidden');
    if (!$('sessions-box').classList.contains('hidden')) await renderSessions();
}

window.renderSessions = async function() {
    const box = $('sessions-box');
    if (!box) return;
    box.innerHTML = '<span style="color:#aaa;font-size:12px;">Loading active sessions...</span>';
    const res = await apiFetch('/api/auth/sessions', {
        cache: 'no-store'
    });
    if (!res.ok) {
        box.innerHTML = '<span style="color:#ff8fa3;font-size:12px;">Could not load sessions.</span>';
        return;
    }
    const list = await res.json();
    const hasOthers = list.some(s => !s.current);
    const rows = list.map(s => `
    <div style="display:flex;justify-content:space-between;align-items:center;padding:6px 0;border-bottom:1px solid #2b303c;font-size:12px;">
      <span>
        <strong style="color:var(--gold);">${escHtml(s.username)}</strong> — ${escHtml(s.device)} (${escHtml(s.ip)}) • ${s.minsAgo}m ago
        ${s.current ? '<span style="color:var(--green);font-weight:bold;margin-left:4px;">[This Device]</span>' : ''}
      </span>
      ${s.current ? '' : `<button class="btn" style="padding:2px 8px;font-size:11px;border-color:#ff6478;color:#ff8fa3;" onclick="revokeSess('${escHtml(s.id)}', false)">Revoke</button>`}
    </div>`).join('');

    box.innerHTML = `
    <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;padding-bottom:6px;border-bottom:1px solid var(--gold);">
      <strong style="color:var(--gold);font-size:13px;">Active Logged-In Sessions (${list.length})</strong>
      ${hasOthers ? `<button class="btn" style="padding:2px 8px;font-size:11px;border-color:#ff6478;color:#ff8fa3;" onclick="revokeSess('', true)">Revoke All Others</button>` : ''}
    </div>
    ${rows || '<span style="color:#888;font-size:12px;">No active sessions.</span>'}`;
};

async function revokeSess(id, allOthers) {
    await apiFetch('/api/auth/revoke', {
        method: 'POST',
        body: `id=${encodeURIComponent(id)}&allOthers=${allOthers ? '1' : '0'}`
    });
    await window.renderSessions();
}

function toggleChatDrawer(forceState) {
    chatOpen = typeof forceState === 'boolean' ? forceState : !chatOpen;
    $('chat-drawer')?.classList.toggle('hidden', !chatOpen);
    if (chatOpen) {
        renderChat(true);
        setTimeout(() => $('chat-input')?.focus(), 50);
    }
}

function selectChatPeer(peer) {
    activeChatPeer = peer;
    renderChat(true);
}

async function renderChat(markRead = false) {
    if (!authToken) return;
    const res = await apiFetch('/api/chat', {
        cache: 'no-store'
    });
    if (!res.ok) return;
    const {
        me = '', users = [], messages = []
    } = await res.json();
    const unread = messages.filter(m => !m.readByMe && m.username !== me).length;
    if ($('chat-fab-lbl')) $('chat-fab-lbl').innerHTML = unread > 0 ? `Shop Chat <span style="display:inline-block;width:8px;height:8px;border-radius:50%;background:#e5c07b;margin-left:4px;"></span> (${unread})` : 'Shop Chat';

    const roster = $('chat-roster'),
        feed = $('chat-feed');
    if (!roster || !feed) return;
    const allUnread = messages.some(m => m.recipient === 'ALL' && !m.readByMe && m.username !== me);
    roster.innerHTML = `<button class="${activeChatPeer === 'ALL' ? 'btn-primary' : 'btn'}" style="padding:3px 9px;font-size:11px;" onclick="selectChatPeer('ALL')">Shop Floor ${allUnread ? '<span style="color:#e5c07b;">●</span>' : ''}</button>` +
        users.filter(u => u.username !== me).map(u => {
            const dot = `<span style="color:${u.online ? '#4ade80' : '#6b7280'};">●</span>`;
            const uDot = messages.some(m => m.recipient === me && m.username === u.username && !m.readByMe) ? ' <span style="color:#e5c07b;">●</span>' : '';
            return `<button class="${activeChatPeer === u.username ? 'btn-primary' : 'btn'}" style="padding:3px 9px;font-size:11px;" onclick="selectChatPeer('${escHtml(u.username)}')">${dot} ${escHtml(u.username)}${uDot}</button>`;
        }).join('');

    if ($('chat-thread-title')) $('chat-thread-title').textContent = activeChatPeer === 'ALL' ? '💬 Shop Floor (All)' : `💬 Direct: ${activeChatPeer}`;
    const thread = messages.filter(m => activeChatPeer === 'ALL' ? m.recipient === 'ALL' : (m.recipient !== 'ALL' && ((m.username === me && m.recipient === activeChatPeer) || (m.username === activeChatPeer && m.recipient === me))));
    feed.innerHTML = thread.length ? thread.map(m => {
        const mine = m.username === me;
        const rcpt = mine ? ` <span style="font-size:10px;color:${m.seen ? '#4ade80' : '#888'};">${m.seen ? '✓✓' : '✓'}</span>` : '';
        return `<div style="font-size:13px;text-align:${mine ? 'right' : 'left'};"><div><strong style="color:${mine ? 'var(--gold)' : 'var(--green)'};">${escHtml(m.username)}</strong> <span style="color:#777;font-size:10px;">${escHtml(m.created_at)}</span>${rcpt}</div><div style="display:inline-block;background:${mine ? '#3a1d28' : '#232733'};padding:5px 9px;border-radius:8px;margin-top:2px;max-width:85%;text-align:left;word-break:break-word;">${escHtml(m.message)}</div></div>`;
    }).join('') : '<span style="color:#777;font-size:12px;">No messages yet.</span>';
    feed.scrollTop = feed.scrollHeight;
    if (chatOpen && (markRead || thread.some(m => !m.readByMe && m.username !== me))) {
        await apiFetch('/api/chat/read', {
            method: 'POST',
            body: 'peer=' + encodeURIComponent(activeChatPeer)
        });
    }
}

const isOpenStatus = st => st === 'active' || st === 'rework_required';

async function sendChat() {
    const inp = $('chat-input');
    if (!inp) return;
    const msg = inp.value.trim();
    if (!msg) return;
    inp.value = '';
    const res = await apiFetch('/api/chat', {
        method: 'POST',
        body: {
            message: msg,
            recipient: activeChatPeer
        }
    });
    if (!res.ok) {
        const d = await res.json().catch(() => ({}));
        return showToast(d.error || 'Could not send chat message.');
    }
    await renderChat(true);
}

function renderJobs() {
    const q = ($('job-search')?.value || '').trim().toLowerCase(),
        box = $('jobs-list');
    if (!box) return;
    box.innerHTML = '';
    allJobs
        .filter(j => {
            const matchTab = jobTab === 'active' ? isOpenStatus(j.status) : !isOpenStatus(j.status);
            return matchTab && (!q || j.job_name.toLowerCase().includes(q) || j.job_number.toLowerCase().includes(q));
        })
        .forEach(j => {
            const reworkBadge = j.status === 'rework_required' ? ' <span style="color:#ff8fa3;font-size:11px;">[REWORK]</span>' : '';
            box.appendChild(el('div', {
                className: 'card',
                style: `cursor:pointer;border-color:${selectedJob?.id === j.id ? 'var(--gold)' : '#2b303c'}`,
                onclick: () => loadJobDetail(j.id)
            }, `<strong>${escHtml(j.job_name)} <span style="color:var(--gold)">#${escHtml(j.job_number)}</span></strong>${reworkBadge}<div style="font-size:12px;color:#aaa;">Install: ${escHtml(j.installation_date || 'N/A')}</div>`));
        });
}

async function loadJobDetail(id) {
    const res = await apiFetch(`/api/jobs/${id}`, {
        cache: 'no-store'
    });
    if (!res.ok) return;
    selectedJob = await res.json();
    renderJobs();

    const rem = selectedJob.pieces
        .filter(p => p.completed_qty < p.quantity)
        .map(p => `<div style="padding:4px 0;border-bottom:1px solid #232734;font-size:13px;">${p.width}" × ${p.height}" — <strong>${p.quantity - p.completed_qty}</strong> of ${p.quantity} left (${escHtml(p.color)} • ${escHtml(p.part_type)}${p.is_slab ? ' • Slab' : ''})</div>`)
        .join('');

    const done = selectedJob.pieces
        .filter(p => p.completed_qty >= p.quantity)
        .map(p => `<div style="padding:4px 0;border-bottom:1px solid #232734;font-size:13px;color:var(--green);">✓ ${p.width}" × ${p.height}" — ${p.quantity} pcs (${escHtml(p.color)} • ${escHtml(p.part_type)})</div>`)
        .join('');

    const notes = (selectedJob.notes || [])
        .map(n => `<div style="padding:6px 8px;background:#14171f;border-radius:5px;margin-bottom:5px;font-size:12.5px;"><span style="color:var(--gold);">${escHtml(n.created_at)}${n.author ? ' • ' + escHtml(n.author) : ''}:</span> ${escHtml(n.note_text)}</div>`)
        .join('');

    const reworkTag = selectedJob.status === 'rework_required' ?
        ' <span style="background:rgba(220,38,38,0.2);color:#ff8fa3;border:1px solid #dc2626;padding:2px 7px;border-radius:10px;font-size:11px;vertical-align:middle;">REWORK REQUIRED</span>' :
        '';

    const cs = selectedJob.cost_summary || {};
    const qPrice = Number(selectedJob.quote_price || 0);
    const estCost = Number(cs.est_total_cost || 0);
    const matCost = Number(cs.material_cost || 0);
    const profit = Number(cs.net_profit || 0);
    const margin = Number(cs.margin_pct || 0);

    const costBannerHtml = `
    <div style="display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:10px;background:#14171f;border:1px solid #2e3444;border-radius:8px;padding:10px 14px;margin:10px 0;font-size:12.5px;">
      <span>🛏 Beds Pressed: <strong style="color:var(--gold);">${cs.tables_pressed || 0}</strong> (${Number(cs.sq_ft_pressed || 0).toFixed(1)} sq ft)</span>
      <span>📐 Est. Material: <strong style="color:#7dd3fc;">$${estCost.toFixed(2)}</strong> (${cs.est_mdf_sheets || 0} MDF • ${cs.est_thermofoil_yards || 0} yds)</span>
      <span>💸 Actual Pressed Cost: <strong style="color:#ff8fa3;">$${matCost.toFixed(2)}</strong></span>
      ${qPrice > 0
        ? `<span>🧾 Quote: <strong style="color:#e5e7eb;">$${qPrice.toFixed(2)}</strong></span>
           <span>📈 Net Margin: <strong style="color:${profit >= 0 ? 'var(--green)' : '#ff8fa3'};">$${profit.toFixed(2)} (${margin}%)</strong></span>`
        : `<span style="color:#8b92a5;">Edit job to add Quote $ for live margin</span>`}
    </div>`;

    $('job-detail').innerHTML = `
    <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;">
      <h3 style="margin:0;color:var(--gold)">${escHtml(selectedJob.job_name)} (#${escHtml(selectedJob.job_number)})${reworkTag}</h3>
      <div style="display:flex;gap:6px;flex-wrap:wrap;">
        <button class="btn" style="border-color:#e5c07b;color:#e5c07b;" onclick="openIncidentForm('go_back')">↩ Go Back</button>
        <button class="btn" style="border-color:#ff6478;color:#ff8fa3;" onclick="openIncidentForm('service_call')">🛠 Service Call</button>
        ${isOpenStatus(selectedJob.status)
          ? `<button class="btn" onclick="openJobModal(selectedJob)">Edit Job</button><button class="btn-primary" onclick="setStatus(${selectedJob.id},'completed')">Mark Complete</button>`
          : `<button class="btn" onclick="setStatus(${selectedJob.id},'active')">Reopen</button><button class="btn-primary" onclick="delJob(${selectedJob.id})">Delete Job</button>`}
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
        <button class="btn-primary" onclick="submitJobIncident(${selectedJob.id})">Save &amp; Reopen Job</button>
      </div>
    </div>

    <p style="font-size:13px;color:#ccc;">Install: ${escHtml(selectedJob.installation_date || 'N/A')} | Received Date: ${escHtml(selectedJob.thermofoil_ready_date || 'N/A')}</p>
    ${costBannerHtml}
    <h4>Uncompleted Pieces</h4>${rem || '<span style="color:#888">None</span>'}
    <h4>Completed Pieces</h4>${done || '<span style="color:#888">None</span>'}
    <h4>Notes</h4>${notes || '<span style="color:#888">No notes</span>'}
    <div style="display:flex;gap:6px;margin-top:8px;"><input type="text" id="note-in" placeholder="Add note..." style="flex:1;"><button class="btn-primary" onclick="saveNote(${selectedJob.id})">Save Note</button></div>`;
}

async function delJob(id) {
    const res = await apiFetch('/api/jobs/' + id, {
        method: 'DELETE'
    });
    if (!res.ok) {
        const d = await res.json().catch(() => ({}));
        return showToast(d.error || 'Could not delete job.');
    }
    allJobs = await (await apiFetch('/api/jobs', {
        cache: 'no-store'
    })).json();
    selectedJob = null;
    renderJobs();
    $('job-detail').innerHTML = '';
    showToast('Job deleted.');
}

async function setStatus(id, st) {
    await apiFetch(`/api/jobs/${id}/status`, {
        method: 'POST',
        body: {
            status: st
        }
    });
    allJobs = await (await apiFetch('/api/jobs')).json();
    selectedJob = null;
    renderJobs();
    $('job-detail').innerHTML = '';
}

async function saveNote(id) {
    const v = $('note-in').value.trim();
    if (!v) return;
    await apiFetch(`/api/jobs/${id}/notes`, {
        method: 'POST',
        body: {
            note_text: v
        }
    });
    loadJobDetail(id);
}

async function checkMlPieceRisk(r) {
    const w = parseFloat(r.querySelector('.rw')?.value) || 0;
    const h = parseFloat(r.querySelector('.rh')?.value) || 0;
    const qty = parseInt(r.querySelector('.rq')?.value, 10) || 1;
    const color = r.querySelector('.rc')?.value || 'White';
    const hamper = !!r.querySelector('.r-hamp')?.checked;
    const drawer = !!r.querySelector('.r-draw')?.checked;
    const slab = !!r.querySelector('.r-slab')?.checked;
    const grain = !!r.querySelector('.r-grain')?.checked;
    const ptype = hamper ? 'Hamper' : drawer ? 'Drawer' : 'Door';

    const readyDate = $('m-ready')?.value || '';
    const instDate = $('m-inst')?.value || '';

    let jobTotalPcs = 0;
    let jobTotalSqft = 0;
    document.querySelectorAll('#m-rows .m-row').forEach(row => {
        const rw = parseFloat(row.querySelector('.rw')?.value) || 0;
        const rh = parseFloat(row.querySelector('.rh')?.value) || 0;
        const rq = parseInt(row.querySelector('.rq')?.value, 10) || 1;
        jobTotalPcs += rq;
        jobTotalSqft += ((rw * rh) / 144.0) * rq;
    });

    let badge = r.querySelector('.ml-risk-badge');
    if (!badge) {
        badge = el('span', {
            className: 'ml-risk-badge',
            style: 'font-size:11px;font-weight:700;padding:2px 7px;border-radius:4px;margin-left:4px;'
        });
        r.appendChild(badge);
    }
    if (w <= 0 || h <= 0) {
        badge.textContent = '';
        return;
    }

    const res = await apiFetch('/api/ml/predict', {
        method: 'POST',
        body: {
            width: w,
            height: h,
            quantity: qty,
            color,
            part_type: ptype,
            wood_grain: grain,
            is_slab: slab,
            is_hamper: hamper,
            thermofoil_ready_date: readyDate,
            installation_date: instDate,
            job_total_pcs: jobTotalPcs,
            job_total_sqft: jobTotalSqft
        }
    });
    if (!res.ok) return;

    const d = await res.json();
    if (d.risk_pct === undefined || !d.risk_level) return;

    const col = d.risk_level === 'HIGH' ? '#ff8fa3' : d.risk_level === 'MEDIUM' ? '#fcd34d' : '#4ade80';
    badge.style.color = col;
    badge.style.border = `1px solid ${col}`;
    badge.textContent = `Risk: ${d.risk_pct}% (${d.risk_level})`;

    const rowsBox = $('m-rows');
    if (rowsBox && rowsBox.parentElement) {
        let warnBox = $('ml-schedule-warn');
        if (!warnBox) {
            warnBox = el('div', {
                id: 'ml-schedule-warn',
                style: 'margin:8px 0;padding:8px 12px;border-radius:6px;font-size:12.5px;display:none;'
            });
            rowsBox.parentElement.insertBefore(warnBox, rowsBox);
        }
        if (Array.isArray(d.warnings) && d.warnings.length > 0) {
            warnBox.style.display = 'block';
            warnBox.style.background = 'rgba(245, 158, 11, 0.14)';
            warnBox.style.border = '1px solid #f59e0b';
            warnBox.style.color = '#fcd34d';
            warnBox.innerHTML = d.warnings.map(msg => `⚠️ <strong>Schedule / Batch Warning:</strong> ${escHtml(msg)}`).join('<br>');
        } else {
            warnBox.style.display = 'none';
        }
    }
}

async function triggerMlRetrain() {
    showToast('Training ML model on latest shop history...');
    const res = await apiFetch('/api/ml/retrain', {
        method: 'POST'
    });
    if (!res.ok) return showToast('ML service offline (port 5001).');
    const d = await res.json();
    if (d.ok) showToast(d.output || 'ML model retrained and hot-reloaded!');
    else showToast(d.error || 'Retrain failed.');
}

function updateJobScheduleBanner(extraMlWarnings = []) {
    const rowsBox = $('modal-rows');
    if (!rowsBox || !rowsBox.parentElement) return;

    let warnBox = $('ml-schedule-warn');
    if (!warnBox) {
        warnBox = el('div', {
            id: 'ml-schedule-warn',
            style: 'margin:8px 0;padding:8px 12px;border-radius:6px;font-size:12.5px;display:none;'
        });
        rowsBox.parentElement.insertBefore(warnBox, rowsBox);
    }

    const warnings = [...extraMlWarnings];
    const readyVal = ($('m-therm')?.value || '').trim();
    const instVal = ($('m-inst')?.value || '').trim();

    if (readyVal && instVal) {
        const d1 = new Date(readyVal.includes('-') && readyVal.length === 10 ? readyVal + 'T00:00:00' : readyVal);
        const d2 = new Date(instVal.includes('-') && instVal.length === 10 ? instVal + 'T00:00:00' : instVal);
        if (!isNaN(d1) && !isNaN(d2)) {
            const diffDays = Math.round((d2 - d1) / 86400000);
            if (diffDays < 0 && !warnings.some(w => w.includes('BEFORE'))) {
                warnings.unshift(`Install date is ${Math.abs(diffDays)} day(s) BEFORE Received Date date!`);
            } else if (diffDays >= 0 && diffDays < 7 && !warnings.some(w => w.includes('Tight turnaround'))) {
                warnings.unshift(`Tight turnaround (${diffDays} day(s) from Received Date to Install): pushing jobs out under 7 days increases Go Back, Re-Cut & Service Call risk.`);
            }
        }
    }

    if (warnings.length > 0) {
        warnBox.style.display = 'block';
        warnBox.style.background = 'rgba(245, 158, 11, 0.14)';
        warnBox.style.border = '1px solid #f59e0b';
        warnBox.style.color = '#fcd34d';
        warnBox.innerHTML = warnings.map(msg => `⚠️ <strong>Schedule / Batch Warning:</strong> ${escHtml(msg)}`).join('<br>');
    } else {
        warnBox.style.display = 'none';
    }
}

async function openJobModal(job) {
    editJobId = job ? job.id : null;
    $('modal-title').textContent = job ? 'Edit Job #' + job.job_number : 'Create New Job';
    $('m-name').value = job?.job_name || '';
    $('m-num').value = job?.job_number || '';
    $('m-inst').value = job?.installation_date || '';
    $('m-therm').value = job?.thermofoil_ready_date || '';
    if ($('m-quote')) $('m-quote').value = job?.quote_price || '';
    $('m-paint').checked = !!job?.paintable_mdf;

    ['m-inst', 'm-therm'].forEach(id => {
        const inp = $(id);
        if (inp) {
            const refresh = () => {
                updateJobScheduleBanner();
                document.querySelectorAll('#modal-rows .m-row').forEach(checkMlPieceRisk);
            };
            inp.oninput = refresh;
            inp.onchange = refresh;
        }
    });

    const invRes = await apiFetch('/api/inventory', {
        cache: 'no-store'
    });
    if (invRes.ok) allInventory = await invRes.json();

    const oldWarn = $('ml-schedule-warn');
    if (oldWarn) oldWarn.style.display = 'none';

    $('modal-rows').innerHTML = '';
    if (job?.pieces?.length) job.pieces.forEach(p => addModalRow(p));
    else addModalRow();
    $('job-modal').classList.remove('hidden');
}

async function checkMlPieceRisk(r) {
    const w = parseFloat(r.querySelector('.rw')?.value) || 0;
    const h = parseFloat(r.querySelector('.rh')?.value) || 0;
    const qty = parseInt(r.querySelector('.rq')?.value, 10) || 1;
    const color = r.querySelector('.rc')?.value || 'White';
    const hamper = !!r.querySelector('.r-hamp')?.checked;
    const drawer = !!r.querySelector('.r-draw')?.checked;
    const slab = !!r.querySelector('.r-slab')?.checked;
    const grain = !!r.querySelector('.r-grain')?.checked;
    const ptype = hamper ? 'Hamper' : drawer ? 'Drawer' : 'Door';

    const readyDate = $('m-therm')?.value || '';
    const instDate = $('m-inst')?.value || '';

    let jobTotalPcs = 0;
    let jobTotalSqft = 0;
    document.querySelectorAll('#modal-rows .m-row').forEach(row => {
        const rw = parseFloat(row.querySelector('.rw')?.value) || 0;
        const rh = parseFloat(row.querySelector('.rh')?.value) || 0;
        const rq = parseInt(row.querySelector('.rq')?.value, 10) || 1;
        jobTotalPcs += rq;
        jobTotalSqft += ((rw * rh) / 144.0) * rq;
    });

    let badge = r.querySelector('.ml-risk-badge');
    if (!badge) {
        badge = el('span', {
            className: 'ml-risk-badge',
            style: 'font-size:11px;font-weight:700;padding:2px 7px;border-radius:4px;margin-left:4px;'
        });
        r.appendChild(badge);
    }
    if (w <= 0 || h <= 0) {
        badge.textContent = '';
        badge.title = '';
        return;
    }

    const res = await apiFetch('/api/ml/predict', {
        method: 'POST',
        body: {
            width: w,
            height: h,
            quantity: qty,
            color,
            part_type: ptype,
            wood_grain: grain,
            is_slab: slab,
            is_hamper: hamper,
            thermofoil_ready_date: readyDate,
            installation_date: instDate,
            job_total_pcs: jobTotalPcs,
            job_total_sqft: jobTotalSqft
        }
    });
    if (!res.ok) return;

    const d = await res.json();
    if (d.risk_pct === undefined || !d.risk_level) return;

    const col = d.risk_level === 'HIGH' ? '#ff8fa3' : d.risk_level === 'MEDIUM' ? '#fcd34d' : '#4ade80';
    badge.style.color = col;
    badge.style.border = `1px solid ${col}`;
    badge.textContent = `Risk: ${d.risk_pct}% (${d.risk_level})`;
    badge.title = Array.isArray(d.reasons) ? `${d.source}: ${d.reasons.join(' | ')}` : (d.source || '');

    const tips = Array.isArray(d.tips) ? d.tips.map(t => `⚡ ${t}`) : [];
    const leadNote = d.est_lead_days ? [`Est. Shop Lead Time for this batch: ~${d.est_lead_days} day(s) from Received to completion.`] : [];
    updateJobScheduleBanner([...(Array.isArray(d.warnings) ? d.warnings : []), ...tips, ...leadNote]);
}

function addModalRow(p = {}) {
    const isDrawInit = !!p.is_drawer;
    const isSlabInit = !isDrawInit && !!p.is_slab;
    const isGrainInit = !!p.wood_grain;
    const isVGrainInit = isGrainInit && !!p.vertical_grain;
    const curCol = p.color || 'White';

    const foilRolls = (allInventory || []).filter(
        it => String(it.category || '').toLowerCase() === 'thermofoil rolls'
    );
    const rollOpts = foilRolls
        .map(it => {
            const sel = curCol.toLowerCase() === String(it.name || '').toLowerCase() ? 'selected' : '';
            const costStr = Number(it.unit_cost) > 0 ? ` — $${Number(it.unit_cost).toFixed(2)}/${escHtml(it.unit)}` : '';
            return `<option style="background:#14161c;color:#f3f4f6;" value="${escHtml(it.name)}" ${sel}>${escHtml(it.name)} (${it.quantity} ${escHtml(it.unit)}${costStr})</option>`;
        })
        .join('');

    const r = el('div', {
        className: 'm-row',
        style: 'display:flex;gap:5px;align-items:center;flex-wrap:wrap;'
    }, `
    <input type="number" step="0.001" placeholder="W" class="rw" style="width:68px" value="${escHtml(p.width || '')}">
    <input type="number" step="0.001" placeholder="H" class="rh" style="width:68px" value="${escHtml(p.height || '')}">
    <input type="number" placeholder="Qty" class="rq" style="width:52px" value="${Number(p.quantity || 1)}">
    <select class="r-roll-pick" title="Optional: Pick from Shop Inventory Thermofoil Rolls" style="max-width:165px;background:#14161c;color:#7dd3fc;border:1px solid #3a4152;border-radius:5px;padding:5px 6px;font-size:12px;">
      <option style="background:#14161c;color:#f3f4f6;" value="">-- Custom / Manual Color --</option>
      ${rollOpts}
    </select>
    <input type="text" placeholder="Color" class="rc" style="width:105px" value="${escHtml(curCol)}">
    <label><input type="checkbox" class="r-hamp" ${p.is_hamper ? 'checked' : ''}> Hamper</label>
    <label><input type="checkbox" class="r-draw" ${isDrawInit ? 'checked' : ''} ${isSlabInit ? 'disabled' : ''}> Drawer</label>
    <label><input type="checkbox" class="r-slab" ${isSlabInit ? 'checked' : ''} ${isDrawInit ? 'disabled' : ''}> Slab</label>
    <label><input type="checkbox" class="r-grain" ${isGrainInit ? 'checked' : ''}> Grain</label>
    <label><input type="checkbox" class="r-vgrain" ${isVGrainInit ? 'checked' : ''} ${isGrainInit ? '' : 'disabled'}> V-Grain</label>
    <button class="btn" onclick="this.parentElement.remove()">✕</button>`);

    const rollPick = r.querySelector('.r-roll-pick');
    const colInput = r.querySelector('.rc');
    rollPick.onchange = () => {
        if (rollPick.value) colInput.value = rollPick.value;
    };

    const drawEl = r.querySelector('.r-draw');
    const slabEl = r.querySelector('.r-slab');
    const grainEl = r.querySelector('.r-grain');
    const vgrainEl = r.querySelector('.r-vgrain');

    const sync = () => {
        if (drawEl.checked) {
            slabEl.checked = false;
            slabEl.disabled = true;
        } else {
            slabEl.disabled = false;
        }
        if (slabEl.checked) {
            drawEl.checked = false;
            drawEl.disabled = true;
        } else {
            drawEl.disabled = false;
        }
        vgrainEl.disabled = !grainEl.checked;
        if (!grainEl.checked) vgrainEl.checked = false;
    };

    drawEl.onchange = sync;
    slabEl.onchange = sync;
    grainEl.onchange = sync;
    sync();
    r.addEventListener('change', () => checkMlPieceRisk(r));
    checkMlPieceRisk(r);

    $('modal-rows').appendChild(r);
}

async function submitJobModal() {
    const isPaintable = !!$('m-paint')?.checked;
    const pieces = Array.from(document.querySelectorAll('#modal-rows .m-row')).map(r => {
        const isHamp = !!r.querySelector('.r-hamp')?.checked;
        const isDraw = !!r.querySelector('.r-draw')?.checked;
        const isSlab = !isDraw && !!r.querySelector('.r-slab')?.checked;
        const isGrain = !!r.querySelector('.r-grain')?.checked;
        const isVGrain = isGrain && !!r.querySelector('.r-vgrain')?.checked;
        const partType = isHamp ? 'Hamper' : isDraw ? 'Drawer' : 'Door';
        const rawCol = r.querySelector('.rc')?.value.trim() || 'White';
        return {
            width: parseFloat(r.querySelector('.rw')?.value) || 0,
            height: parseFloat(r.querySelector('.rh')?.value) || 0,
            quantity: parseInt(r.querySelector('.rq')?.value, 10) || 1,
            color: isPaintable ? 'Paintable MDF' : rawCol,
            part_type: partType,
            is_slab: isSlab,
            handle_position: 'None',
            lock_grain: isGrain,
            vertical_grain: isVGrain
        };
    });

    const payload = {
        job_name: $('m-name').value.trim(),
        job_number: $('m-num').value.trim(),
        installation_date: $('m-inst').value.trim(),
        thermofoil_ready_date: $('m-therm').value.trim(),
        color_verified: true,
        quote_price: parseFloat($('m-quote')?.value) || 0,
        pieces
    };

    const url = editJobId ? `/api/jobs/${editJobId}` : '/api/jobs';
    const res = await apiFetch(url, {
        method: editJobId ? 'PUT' : 'POST',
        body: payload
    });
    const rawText = await res.text();
    let data = {};
    try {
        data = JSON.parse(rawText);
    } catch (_) {}
    if (!res.ok) return showToast(`(${res.status}) ${data.error || rawText || 'Could not save job.'}`);

    $('job-modal').classList.add('hidden');
    allJobs = await (await apiFetch('/api/jobs', {
        cache: 'no-store'
    })).json();
    renderJobs();
    if (editJobId && selectedJob?.id === editJobId) await loadJobDetail(editJobId);
    showToast(editJobId ? 'Job updated!' : 'Job created!');
}

function exportJobsCsv() {
    downloadServerCsv(`/api/export/jobs.csv?status=${encodeURIComponent(jobTab)}`, `thermo_jobs_${jobTab}.csv`);
}

async function loadTemplates() {
    const res = await apiFetch('/api/jobs', {
        cache: 'no-store'
    });
    if (res.ok) {
        allJobs = await res.json();
        if (tplJob) {
            tplJob = allJobs.find(j => j.id === tplJob.id && isOpenStatus(j.status)) || null;
        }
    }
    renderTplJobs();
    if (tplJob) await reloadTplJobPieces(tplJob.id);
    else renderTplPieces();
    await pullTableState();
}

const selectedTplJobs = new Set();

function renderTplJobs() {
    const box = $('tpl-jobs');
    if (!box) return;
    box.innerHTML = '';
    const openJobs = allJobs.filter(j => isOpenStatus(j.status));

    if (openJobs.length) {
        const bar = el('div', {
            style: 'display:flex;justify-content:space-between;align-items:center;gap:6px;margin-bottom:8px;font-size:11.5px;'
        });
        const allChecked = openJobs.every(j => selectedTplJobs.has(j.id));
        bar.appendChild(el('button', {
            className: 'btn',
            style: 'padding:3px 8px;font-size:11px;',
            onclick: () => {
                if (allChecked) selectedTplJobs.clear();
                else openJobs.forEach(j => selectedTplJobs.add(j.id));
                renderTplJobs();
                renderTplPieces();
            }
        }, allChecked ? 'Deselect All' : `Select All (${openJobs.length})`));

        bar.appendChild(el('span', {
            style: 'color:var(--gold);'
        }, `${selectedTplJobs.size} selected`));
        box.appendChild(bar);
    }

    openJobs.forEach(j => {
        const isChecked = selectedTplJobs.has(j.id);
        const isFocused = tplJob?.id === j.id;
        const reworkBadge = j.status === 'rework_required' ? ' <span style="color:#ff8fa3;font-size:11px;">[REWORK]</span>' : '';

        const card = el('div', {
            className: 'card',
            style: `cursor:pointer;display:flex;align-items:flex-start;gap:8px;border-color:${isFocused ? 'var(--gold)' : isChecked ? '#7dd3fc' : '#2b303c'}`,
            onclick: async () => {
                tplJob = j;
                selectedTplJobs.add(j.id);
                renderTplJobs();
                await reloadTplJobPieces(j.id);
            }
        });

        const cb = el('input', {
            type: 'checkbox',
            style: 'margin-top:3px;cursor:pointer;accent-color:var(--gold);'
        });
        cb.checked = isChecked;
        cb.onclick = ev => {
            ev.stopPropagation();
            if (cb.checked) selectedTplJobs.add(j.id);
            else selectedTplJobs.delete(j.id);
            renderTplJobs();
            renderTplPieces();
        };

        const info = el('div', {
                style: 'flex:1;'
            },
            `<strong>${escHtml(j.job_name)}</strong>${reworkBadge}<br><small style="color:var(--gold)">#${escHtml(j.job_number)}</small>`
        );

        card.appendChild(cb);
        card.appendChild(info);
        box.appendChild(card);
    });
}

async function reloadTplJobPieces(jobId) {
    const res = await apiFetch(`/api/jobs/${jobId}/support-pieces`, {
        cache: 'no-store'
    });
    if (!res.ok) return;
    const rawPieces = await res.json();

    const stagedByPiece = new Map();
    for (const bed of tables) {
        for (const placed of (bed.placed || [])) {
            if (placed.jobId === jobId) {
                stagedByPiece.set(placed.pieceId, (stagedByPiece.get(placed.pieceId) || 0) + 1);
            }
        }
    }

    for (const p of rawPieces) {
        const alreadyStaged = stagedByPiece.get(p.id) || 0;
        p.rem = Math.max(0, (Number(p.rem) || 0) - alreadyStaged);
    }

    tplPieces.set(jobId, rawPieces);
    renderTplPieces();
}

function renderTplPieces() {
    const box = $('tpl-pieces');
    if (!box) return;
    box.innerHTML = '';

    const targetCount = selectedTplJobs.size || (tplJob ? 1 : 0);
    if (targetCount > 0) {
        const btnLabel = targetCount > 1 ?
            `⚡ Auto-Nest Selected (${targetCount} Jobs)` :
            '⚡ Auto-Nest All Remaining';
        box.appendChild(el('button', {
            className: 'btn-primary',
            style: 'width:100%;margin-bottom:8px;padding:8px;',
            onclick: () => autoNestRemaining()
        }, btnLabel));
    }

    if (!tplJob) return;

    (tplPieces.get(tplJob.id) || []).forEach(p => {
        const ok = p.rem > 0 && (!lockedColor || lockedColor.toLowerCase() === String(p.color || '').toLowerCase());
        box.appendChild(el('div', {
            className: 'card',
            style: `opacity:${ok ? 1 : 0.45};cursor:${ok ? 'pointer' : 'not-allowed'}`,
            onclick: ok ? () => placeSup(p) : null
        }, `<strong>(${p.rem} left)</strong> ${p.width}" × ${p.height}" → Sup ${p.sup_w}" × ${p.sup_h}" <span style="color:var(--gold)">[${escHtml(p.color)}]</span>`));
    });
}

const validSpot = (s, x, y, w, h, ign) =>
    x >= BORDER - 0.001 && y >= BORDER - 0.001 &&
    x + w <= BED_W - BORDER + 0.001 && y + h <= BED_H - BORDER + 0.001 &&
    !s.placed.some(o =>
        o.id !== ign &&
        x < o.x + o.w + GAP - 0.001 && x + w + GAP - 0.001 > o.x &&
        y < o.y + o.h + GAP - 0.001 && y + h + GAP - 0.001 > o.y
    );

function findSpot(s, w, h) {
    for (let y = BORDER; y <= BED_H - BORDER - h + 0.001; y += SNAP) {
        for (let x = BORDER; x <= BED_W - BORDER - w + 0.001; x += SNAP) {
            if (validSpot(s, x, y, w, h, null)) return {
                x: snapQ(x),
                y: snapQ(y),
                w,
                h
            };
        }
    }
    return null;
}

async function pullTableState() {
    if (!authToken) return;
    const res = await apiFetch('/api/table-state', {
        cache: 'no-store'
    });
    if (!res.ok) return;
    const data = await res.json();
    tables = Array.isArray(data.tables) ? data.tables : [];
    lockedColor = data.lockedColor || null;
    if (currentView === 'templates') {
        const jids = new Set([...selectedTplJobs, ...(tplJob ? [tplJob.id] : [])]);
        for (const jid of jids) {
            await reloadTplJobPieces(jid);
        }
        if (!jids.size) renderTplPieces();
        renderTplBeds();
    }
}

async function pushTableState() {
    suppressSse = true;
    try {
        await apiFetch('/api/table-state', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json'
            },
            body: JSON.stringify({
                tables,
                lockedColor
            })
        });
    } finally {
        setTimeout(() => {
            suppressSse = false;
        }, 500);
    }
}

function placeSup(p) {
    if (p.rem <= 0 || (lockedColor && lockedColor.toLowerCase() !== String(p.color || '').toLowerCase())) return;
    const v0 = p.variants?.at(0) || {
        w: p.sup_w,
        h: p.sup_h
    };
    const canRotate = !p.wood_grain || !!p.vertical_grain;
    let w0 = v0.w,
        h0 = v0.h,
        target = null,
        spot = null;
    for (const s of tables) {
        spot = findSpot(s, w0, h0) || (canRotate ? findSpot(s, h0, w0) : null);
        if (spot) {
            target = s;
            w0 = spot.w;
            h0 = spot.h;
            break;
        }
    }
    if (!target) {
        target = {
            num: tables.length + 1,
            placed: []
        };
        tables.push(target);
        spot = {
            x: BORDER,
            y: BORDER,
            w: w0,
            h: h0
        };
    }
    lockedColor = p.color;
    p.rem--;
    target.placed.push({
        id: 'p_' + Date.now() + '_' + Math.random().toString(36).slice(2, 6),
        jobId: tplJob.id,
        jobNum: tplJob.job_number,
        pieceId: p.id,
        color: p.color,
        grain: !!p.wood_grain,
        vgrain: !!p.vertical_grain,
        x: spot.x,
        y: spot.y,
        w: w0,
        h: h0,
        variants: p.variants || [],
        variantIdx: 0,
        rotated: w0 !== v0.w
    });
    renderTplPieces();
    renderTplBeds();
    pushTableState();
}

window.addEventListener('pointerup', () => {
    if (dragState) {
        dragState = null;
        pushTableState();
    }
});

window.addEventListener('pointermove', e => {
    if (!dragState) return;
    const {
        sheet,
        part,
        pieceEl,
        bed,
        offX,
        offY
    } = dragState;
    const rect = bed.getBoundingClientRect();
    const nx = snapQ(Math.max(BORDER, Math.min(BED_W - BORDER - part.w, (e.clientX - rect.left) / SCALE - offX)));
    const ny = snapQ(Math.max(BORDER, Math.min(BED_H - BORDER - part.h, (e.clientY - rect.top) / SCALE - offY)));
    if (validSpot(sheet, nx, ny, part.w, part.h, part.id)) {
        part.x = nx;
        part.y = ny;
        pieceEl.style.left = (nx * SCALE) + 'px';
        pieceEl.style.top = (ny * SCALE) + 'px';
    }
});

function buildClientSplits(total, minP, maxP) {
    const target = Math.max(0.5, Math.round(total * 2) / 2);
    const lo = Math.min(target, Math.max(0.5, Math.round(minP * 2) / 2));
    const hi = Math.round(maxP * 2) / 2;
    const out = [];
    const pushUnique = arr => {
        const key = arr.join(',');
        if (!out.some(x => x.join(',') === key)) out.push(arr);
    };
    if (target >= lo - 1e-4 && target <= hi + 1e-4) pushUnique([target]);
    const half = Math.round((target / 2) * 2) / 2;
    for (let a = half; a <= hi + 1e-4; a = Math.round((a + 0.5) * 2) / 2) {
        const b = Math.round((target - a) * 2) / 2;
        if (b >= lo - 1e-4 && b <= hi + 1e-4) pushUnique([a, b]);
    }
    if (!out.length) {
        const third = Math.round((target / 3) * 2) / 2;
        for (let p1 = third; p1 <= hi + 1e-4 && out.length < 16; p1 = Math.round((p1 + 0.5) * 2) / 2) {
            const rem = Math.round((target - p1) * 2) / 2;
            for (let p2 = Math.round((rem / 2) * 2) / 2; p2 <= hi + 1e-4 && out.length < 16; p2 = Math.round((p2 + 0.5) * 2) / 2) {
                const p3 = Math.round((rem - p2) * 2) / 2;
                if (p3 >= lo - 1e-4 && p3 <= hi + 1e-4) pushUnique([p1, p2, p3]);
            }
        }
    }
    return out.length ? out.slice(0, 16) : [
        [target]
    ];
}

function getOrBuildVariants(p, srcPiece) {
    if (srcPiece?.variants && srcPiece.variants.length) return srcPiece.variants;
    if (p.variants && p.variants.length) return p.variants;
    const tw = Number(p.w) || 0;
    const th = Number(p.h) || 0;
    if (!tw || !th) return [];
    const list = [];
    const dirs = th >= tw ? [true, false] : [false, true];
    for (const fAlongH of dirs) {
        const fTot = fAlongH ? th : tw;
        const mTot = fAlongH ? tw : th;
        const minF = Math.min(fTot, 6.0);
        const minM = Math.min(mTot, 6.0);
        const fSplits = buildClientSplits(fTot, minF, 30.5).filter(a => a.every(v => v >= minF - 1e-4 && v <= 30.5 + 1e-4));
        const mSplits = buildClientSplits(mTot, minM, 23.5).filter(a => a.every(v => v >= minM - 1e-4 && v <= 23.5 + 1e-4));
        if (!fSplits.length || !mSplits.length) continue;
        for (const fArr of fSplits) {
            for (const mArr of mSplits) {
                if (list.length >= 32) break;
                const boxes = [];
                if (fAlongH) {
                    let cy = 0;
                    for (const fl of fArr) {
                        let cx = 0;
                        for (const mn of mArr) {
                            boxes.push({
                                x: cx,
                                y: cy,
                                femaleLen: fl,
                                maleNom: mn
                            });
                            cx = Math.round((cx + mn) * 2) / 2;
                        }
                        cy = Math.round((cy + fl) * 2) / 2;
                    }
                } else {
                    let cy = 0;
                    for (const mn of mArr) {
                        let cx = 0;
                        for (const fl of fArr) {
                            boxes.push({
                                x: cx,
                                y: cy,
                                femaleLen: fl,
                                maleNom: mn
                            });
                            cx = Math.round((cx + fl) * 2) / 2;
                        }
                        cy = Math.round((cy + mn) * 2) / 2;
                    }
                }
                list.push({
                    fAlongH,
                    boxes,
                    w: tw,
                    h: th
                });
            }
        }
    }
    return list;
}

function formatMfSummary(v) {
    if (!v || !Array.isArray(v.boxes) || !v.boxes.length) return 'Standard Solid Support';
    const mCounts = new Map();
    const fCounts = new Map();
    v.boxes.forEach(b => {
        mCounts.set(b.maleNom, (mCounts.get(b.maleNom) || 0) + 2);
        fCounts.set(b.femaleLen, (fCounts.get(b.femaleLen) || 0) + 2);
    });
    const mStr = [...mCounts.entries()].map(([len, cnt]) => `${len}" (×${cnt})`).join(' + ');
    const fStr = [...fCounts.entries()].map(([len, cnt]) => `${len}" (×${cnt})`).join(' + ');
    return `M: ${mStr}  |  F: ${fStr}  (${v.boxes.length} box${v.boxes.length === 1 ? '' : 'es'})`;
}


function renderTplBeds() {
    const wrap = $('tpl-beds');
    if (!wrap) return;
    wrap.innerHTML = '';

    const totalUsableArea = (BED_W - BORDER * 2) * (BED_H - BORDER * 2);
    if ($('tpl-lock-banner')) {
        $('tpl-lock-banner').textContent = lockedColor ?
            `Active Roll Lock: ${lockedColor} (${tables.length} table${tables.length === 1 ? '' : 's'} active)` :
            'Roll Lock: Unlocked (Any Color)';
    }

    tables.forEach((s, idx) => {
        const usedArea = s.placed.reduce((acc, p) => acc + p.w * p.h, 0);
        const freeArea = Math.max(0, totalUsableArea - usedArea);
        const pct = Math.min(100, Math.round((usedArea / totalUsableArea) * 100));

        const card = el('div', {
            className: 'card',
            style: 'margin-bottom:16px;'
        });
        const hdr = el('div', {
            style: 'display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:8px;margin-bottom:10px;'
        }, `
      <div>
        <strong style="font-size:15px;">Table #${s.num || idx + 1}</strong>
        <span style="color:#aaa;font-size:12px;margin-left:8px;">${s.placed.length} piece${s.placed.length === 1 ? '' : 's'}</span>
      </div>
      <div style="display:flex;align-items:center;gap:12px;font-size:12px;">
        <span style="color:var(--gold);">Used: <strong>${usedArea.toFixed(1)} sq in</strong> (${pct}%)</span>
        <span style="color:var(--green);">Space Remaining: <strong>${freeArea.toFixed(1)} sq in</strong></span>
      </div>
    `);
        hdr.appendChild(el('button', {
            className: 'btn-primary',
            onclick: () => runTables([s])
        }, 'Run This Table'));
        const tNum = s.num || idx + 1;
        const bt = bedTimers.get(tNum);
        if (bt) {
            const mins = String(Math.floor(bt.remSec / 60)).padStart(2, '0');
            const secs = String(bt.remSec % 60).padStart(2, '0');
            const isDone = bt.remSec === 0;
            hdr.appendChild(el('div', {
                style: `display:flex;align-items:center;gap:6px;padding:4px 9px;border-radius:6px;background:${isDone ? 'rgba(74,222,128,0.2)' : '#1a1e29'};border:1px solid ${isDone ? 'var(--green)' : '#7dd3fc'};font-size:12px;`
            }, `
        <span style="color:${isDone ? 'var(--green)' : '#7dd3fc'};font-weight:700;">${escHtml(bt.label)}: ${mins}:${secs}</span>
        <button class="btn" style="padding:1px 6px;font-size:10px;" onclick="stopBedTimer(${tNum})">Reset</button>
      `));
        } else {
            hdr.appendChild(el('div', {
                style: 'display:flex;gap:5px;'
            }, `
        <button class="btn" style="padding:4px 8px;font-size:11.5px;border-color:#7dd3fc;color:#7dd3fc;" onclick="startBedTimer(${tNum},'glue',900,'Glue Flash')">🧪 Glue Flash (15m)</button>
        <button class="btn" style="padding:4px 8px;font-size:11.5px;border-color:#f59e0b;color:#fcd34d;" onclick="startBedTimer(${tNum},'press',150,'Membrane Press')">🔥 Press (2:30)</button>
      `));
        }

        card.appendChild(hdr);

        const gridPx = SCALE;
        const bed = el('div', {
            style: `position:relative;width:${BED_W * SCALE}px;height:${BED_H * SCALE}px;` +
                `background-color:#12151d;` +
                `background-image:linear-gradient(to right, rgba(255,255,255,0.06) 1px, transparent 1px),` +
                `linear-gradient(to bottom, rgba(255,255,255,0.06) 1px, transparent 1px);` +
                `background-size:${gridPx}px ${gridPx}px;` +
                `border:2px solid var(--gold);overflow:visible;box-shadow:inset 0 0 0 ${BORDER * SCALE}px rgba(229,192,123,0.08);`
        });

        bed.appendChild(el('div', {
            style: `position:absolute;left:${BORDER * SCALE}px;top:${BORDER * SCALE}px;` +
                `width:${(BED_W - BORDER * 2) * SCALE}px;height:${(BED_H - BORDER * 2) * SCALE}px;` +
                `border:1px dashed rgba(229,192,123,0.35);pointer-events:none;box-sizing:border-box;`
        }));

        bed.appendChild(el('div', {
            style: 'position:absolute;right:6px;bottom:4px;font-size:10px;color:rgba(255,255,255,0.45);pointer-events:none;'
        }, `100" × 46" Bed • 2" Border • 1" Grid`));
        s.placed.forEach(p => {
            const canRotate = !p.grain || !!p.vgrain;
            const grainBadge = p.grain ? (p.vgrain ? ' [V-Grain]' : ' [Grain 🔒]') : '';

            const srcPiece = tplPieces.get(p.jobId)?.find(x => x.id === p.pieceId);
            const variants = getOrBuildVariants(p, srcPiece);
            const vIdx = (p.variantIdx || 0) % (variants.length || 1);
            const activeVar = variants[vIdx] || null;
            const isRot = activeVar ?
                (Math.abs(p.w - activeVar.h) < 0.01 && Math.abs(p.h - activeVar.w) < 0.01 && activeVar.w !== activeVar.h) :
                !!p.rotated;

            const pieceEl = el('div', {
                style: `position:absolute;left:${p.x * SCALE}px;top:${p.y * SCALE}px;width:${p.w * SCALE}px;height:${p.h * SCALE}px;` +
                    `background:rgba(24,28,38,0.92);border:1.5px solid var(--gold);color:#fff;font-size:11px;` +
                    `cursor:grab;user-select:none;box-sizing:border-box;`
            });

            const hoverTip = el('div', {
                style: 'display:none;position:absolute;left:0;bottom:calc(100% + 6px);z-index:50;min-width:220px;' +
                    'background:#0f1219;border:1px solid var(--gold);border-radius:6px;padding:7px 10px;' +
                    'box-shadow:0 6px 18px rgba(0,0,0,0.75);pointer-events:none;font-size:11.5px;line-height:1.45;color:#f3f4f6;'
            }, `
        <div style="font-weight:700;color:var(--gold);margin-bottom:2px;">#${escHtml(p.jobNum)} • Support ${p.w}" × ${p.h}"</div>
        <div style="color:#7dd3fc;">${escHtml(formatMfSummary(activeVar))}</div>
        <div style="color:#9ca3af;font-size:10.5px;">Color: ${escHtml(p.color)}${grainBadge}</div>
      `);
            pieceEl.appendChild(hoverTip);
            pieceEl.onmouseenter = () => {
                hoverTip.style.display = 'block';
                pieceEl.style.zIndex = '20';
            };
            pieceEl.onmouseleave = () => {
                hoverTip.style.display = 'none';
                pieceEl.style.zIndex = '1';
            };

            if (activeVar && Array.isArray(activeVar.boxes)) {
                const mfLayer = el('div', {
                    style: 'position:absolute;inset:0;pointer-events:none;overflow:hidden;'
                });
                const railPx = 2.75 * SCALE;
                activeVar.boxes.forEach(b => {
                    const bw = activeVar.fAlongH ? b.maleNom : b.femaleLen;
                    const bh = activeVar.fAlongH ? b.femaleLen : b.maleNom;
                    const rx = isRot ? b.y : b.x;
                    const ry = isRot ? b.x : b.y;
                    const rw = isRot ? bh : bw;
                    const rh = isRot ? bw : bh;
                    const fVertical = isRot ? !activeVar.fAlongH : activeVar.fAlongH;
                    const mCut = Math.max(0.5, b.maleNom - 5.5);

                    mfLayer.appendChild(el('div', {
                        style: `position:absolute;left:${rx * SCALE}px;top:${ry * SCALE}px;width:${rw * SCALE}px;height:${rh * SCALE}px;` +
                            `border:1px solid rgba(255,255,255,0.18);box-sizing:border-box;`
                    }));

                    if (fVertical) {
                        [rx, rx + rw - 2.75].forEach(fx => {
                            mfLayer.appendChild(el('div', {
                                style: `position:absolute;left:${fx * SCALE}px;top:${ry * SCALE}px;width:${railPx}px;height:${rh * SCALE}px;` +
                                    `background:rgba(56,189,248,0.34);border:1px solid #38bdf8;box-sizing:border-box;` +
                                    `display:flex;align-items:center;justify-content:center;font-size:8.5px;font-weight:700;color:#e0f2fe;writing-mode:vertical-rl;`
                            }, rh * SCALE >= 36 ? `F${b.femaleLen}` : ''));
                        });
                        [ry, ry + rh - 2.75].forEach(my => {
                            mfLayer.appendChild(el('div', {
                                style: `position:absolute;left:${(rx + 2.75) * SCALE}px;top:${my * SCALE}px;width:${Math.max(0, rw - 5.5) * SCALE}px;height:${railPx}px;` +
                                    `background:rgba(245,158,11,0.34);border:1px solid #fbbf24;box-sizing:border-box;` +
                                    `display:flex;align-items:center;justify-content:center;font-size:8.5px;font-weight:700;color:#fef3c7;`
                            }, (rw - 5.5) * SCALE >= 30 ? `M${b.maleNom} (${mCut})` : ''));
                        });
                    } else {
                        [ry, ry + rh - 2.75].forEach(fy => {
                            mfLayer.appendChild(el('div', {
                                style: `position:absolute;left:${rx * SCALE}px;top:${fy * SCALE}px;width:${rw * SCALE}px;height:${railPx}px;` +
                                    `background:rgba(56,189,248,0.34);border:1px solid #38bdf8;box-sizing:border-box;` +
                                    `display:flex;align-items:center;justify-content:center;font-size:8.5px;font-weight:700;color:#e0f2fe;`
                            }, rw * SCALE >= 36 ? `F${b.femaleLen}` : ''));
                        });
                        [rx, rx + rw - 2.75].forEach(mx => {
                            mfLayer.appendChild(el('div', {
                                style: `position:absolute;left:${mx * SCALE}px;top:${(ry + 2.75) * SCALE}px;width:${railPx}px;height:${Math.max(0, rh - 5.5) * SCALE}px;` +
                                    `background:rgba(245,158,11,0.34);border:1px solid #fbbf24;box-sizing:border-box;` +
                                    `display:flex;align-items:center;justify-content:center;font-size:8.5px;font-weight:700;color:#fef3c7;writing-mode:vertical-rl;`
                            }, (rh - 5.5) * SCALE >= 30 ? `M${b.maleNom} (${mCut})` : ''));
                        });
                    }
                });
                pieceEl.appendChild(mfLayer);
            }
            const overlay = el('div', {
                style: 'position:relative;z-index:2;height:100%;padding:6px;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;box-sizing:border-box;'
            }, `
        <div style="background:rgba(15,18,25,0.78);padding:2px 6px;border-radius:4px;line-height:1.25;">
          <strong>#${escHtml(p.jobNum)}</strong> • ${p.w}" × ${p.h}"
          <div style="font-size:9.5px;color:#e5c07b;">${escHtml(p.color)}${grainBadge}</div>
        </div>
      `);

            const ctrl = el('div', {
                style: 'display:flex;gap:3px;margin-top:4px;'
            });
            if (variants.length > 1) {
                ctrl.appendChild(el('button', {
                    className: 'btn',
                    style: 'padding:1px 6px;font-size:10px;background:#181c26;',
                    title: `Cycle M/F Split (${vIdx + 1}/${variants.length})`,
                    onclick: ev => {
                        ev.stopPropagation();
                        const nextIdx = (vIdx + 1) % variants.length;
                        const nv = variants[nextIdx];
                        const nw = isRot ? nv.h : nv.w;
                        const nh = isRot ? nv.w : nv.h;
                        if (validSpot(s, p.x, p.y, nw, nh, p.id)) {
                            p.variants = variants;
                            p.variantIdx = nextIdx;
                            p.w = nw;
                            p.h = nh;
                            renderTplBeds();
                            pushTableState();
                        } else {
                            showToast('Not enough room for next M/F layout here.');
                        }
                    }
                }, `⇄ ${vIdx + 1}/${variants.length}`));
            }
            if (canRotate) {
                ctrl.appendChild(el('button', {
                    className: 'btn',
                    style: 'padding:1px 6px;font-size:10px;background:#181c26;',
                    title: 'Rotate 90°',
                    onclick: ev => {
                        ev.stopPropagation();
                        if (validSpot(s, p.x, p.y, p.h, p.w, p.id)) {
                            [p.w, p.h] = [p.h, p.w];
                            p.rotated = !isRot;
                            renderTplBeds();
                            pushTableState();
                        } else {
                            showToast('Not enough room to rotate piece here.');
                        }
                    }
                }, '↻'));
            }
            ctrl.appendChild(el('button', {
                className: 'btn',
                style: 'padding:1px 6px;font-size:10px;background:#181c26;',
                title: 'Remove from table',
                onclick: ev => {
                    ev.stopPropagation();
                    s.placed = s.placed.filter(x => x.id !== p.id);
                    const orig = tplPieces.get(p.jobId)?.find(x => x.id === p.pieceId);
                    if (orig) orig.rem++;
                    tables = tables.filter(t => t.placed.length > 0);
                    if (!tables.length) lockedColor = null;
                    renderTplPieces();
                    renderTplBeds();
                    pushTableState();
                }
            }, '✕'));

            overlay.appendChild(ctrl);
            pieceEl.appendChild(overlay);

            pieceEl.onpointerdown = e => {
                if (e.target.closest('button')) return;
                e.preventDefault();
                const r = bed.getBoundingClientRect();
                dragState = {
                    sheet: s,
                    part: p,
                    pieceEl,
                    bed,
                    offX: (e.clientX - r.left) / SCALE - p.x,
                    offY: (e.clientY - r.top) / SCALE - p.y
                };
            };
            bed.appendChild(pieceEl);
        });

        card.appendChild(bed);
        wrap.appendChild(card);
    });
}

async function clearTables() {
    tables = [];
    lockedColor = null;
    const jids = new Set([...selectedTplJobs, ...(tplJob ? [tplJob.id] : [])]);
    for (const jid of jids) {
        await reloadTplJobPieces(jid);
    }
    if (!jids.size) renderTplPieces();
    renderTplBeds();
    await pushTableState();
}

function repackTables() {
    const all = tables.flatMap(s => s.placed);
    tables = [];
    all.forEach(p => {
        let ok = false;
        for (const s of tables) {
            const sp = findSpot(s, p.w, p.h);
            if (sp) {
                p.x = sp.x;
                p.y = sp.y;
                s.placed.push(p);
                ok = true;
                break;
            }
        }
        if (!ok) {
            p.x = BORDER;
            p.y = BORDER;
            tables.push({
                num: tables.length + 1,
                placed: [p]
            });
        }
    });
    renderTplBeds();
    pushTableState();
}

async function runTables(list) {
    if (!list?.length) return;
    const byJob = new Map();
    list.flatMap(s => s.placed).forEach(p => {
        if (!byJob.has(p.jobId)) byJob.set(p.jobId, {});
        byJob.get(p.jobId)[p.pieceId] = (byJob.get(p.jobId)[p.pieceId] || 0) + 1;
    });
    let first = true;
    for (const [jid, piece_runs] of byJob.entries()) {
        const tablesCount = first ? list.length : 0;
        first = false;
        await apiFetch(`/api/jobs/${jid}/runs`, {
            method: 'POST',
            body: {
                tables: tablesCount,
                piece_runs
            }
        });
    }
    const ran = new Set(list);
    tables = tables.filter(s => !ran.has(s));
    if (!tables.length) lockedColor = null;
    if (tplJob) await reloadTplJobPieces(tplJob.id);
    renderTplBeds();
    await pushTableState();
    showToast('Table run recorded!');
}

function exportSupportCsv() {
    if (!tables.length) return showToast('No support pieces on table to export.');
    let txt = 'Table,Job #,Piece W,Piece H,Color,X,Y\n';
    tables.forEach((s, i) => s.placed.forEach(p => {
        txt += `${i + 1},"${p.jobNum}",${p.w},${p.h},"${p.color}",${p.x},${p.y}\n`;
    }));
    const a = el('a', {
        href: URL.createObjectURL(new Blob([txt], {
            type: 'text/csv'
        })),
        download: 'base_support_cutlist.csv'
    });
    a.click();
}

function renderHingeJobs() {
    const box = $('hinge-jobs');
    if (!box) return;
    box.innerHTML = '';
    allJobs.filter(j => isOpenStatus(j.status)).forEach(j => {
        const reworkBadge = j.status === 'rework_required' ? ' <span style="color:#ff8fa3;font-size:11px;">[REWORK]</span>' : '';
        box.appendChild(el('div', {
            className: 'card',
            style: `cursor:pointer;border-color:${hingeJob?.id === j.id ? 'var(--gold)' : '#2b303c'}`,
            onclick: async () => {
                hingeJob = j;
                renderHingeJobs();
                await renderHingeCalc();
            }
        }, `<strong>${escHtml(j.job_name)}</strong>${reworkBadge}<br><small style="color:var(--gold)">#${escHtml(j.job_number)}</small>`));
    });
}

let selectedDrillIdx = 0;

async function renderHingeCalc() {
    const pane = $('hinge-detail');
    if (!pane) return;
    if (!hingeJob) {
        pane.innerHTML = '<span style="color:#aaa;">Select an active job on the left.</span>';
        return;
    }

    const drills = await (await apiFetch(`/api/jobs/${hingeJob.id}/drills?mm=${handleMM}`)).json();
    if (selectedDrillIdx >= drills.length) selectedDrillIdx = 0;

    const presets = new Array(96, 128, 160, 192, 224, 256).map(mm =>
        `<button class="${!isCustomMM && handleMM === mm ? 'btn-primary' : 'btn'}" onclick="isCustomMM=false;handleMM=${mm};renderHingeCalc();">${mm}mm</button>`
    ).join('');

    const rows = drills.map((r, i) => {
        const active = i === selectedDrillIdx;
        const bg = active ? 'background:rgba(229,192,123,0.14);' : '';
        if (!r.fits) {
            return `<tr style="cursor:pointer;${bg}" onclick="selectedDrillIdx=${i};renderHingeCalc();"><td>${r.width}" × ${r.height}"</td><td>${r.quantity}</td><td colspan="4" style="color:#ff8fa3;">Handle wider than drawer</td></tr>`;
        }
        return `<tr style="cursor:pointer;border-bottom:1px solid #262a35;${bg}" onclick="selectedDrillIdx=${i};renderHingeCalc();">
      <td style="padding:6px 4px;"><strong>${r.width}" × ${r.height}"</strong></td>
      <td>${r.quantity}</td>
      <td>${escHtml(r.edge_offset_x)}</td>
      <td>${escHtml(r.center_y)}</td>
      <td style="color:var(--green);">${escHtml(r.hole_1)}</td>
      <td style="color:var(--green);">${escHtml(r.hole_2)}</td>
    </tr>`;
    }).join('');

    let svgHtml = '';
    const sel = drills[selectedDrillIdx];
    if (sel) {
        const L = sel.width,
            H = sel.height,
            sp = handleMM / 25.4;
        const ox = Math.max(0, (L - sp) / 2);
        const svgW = 540,
            svgH = 240,
            pad = 42;
        const scale = Math.min((svgW - pad * 2) / L, (svgH - pad * 2) / H);
        const dw = L * scale,
            dh = H * scale;
        const x0 = (svgW - dw) / 2,
            y0 = (svgH - dh) / 2;
        const h1x = x0 + ox * scale,
            h2x = x0 + (L - ox) * scale,
            hy = y0 + dh / 2;

        svgHtml = `
      <div class="card" style="margin-top:14px;background:#12151d;border-color:var(--gold);">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
          <strong style="color:var(--gold);">Drawer Front Drill Blueprint — ${L}" × ${H}" (${handleMM}mm Pull)</strong>
          <span style="font-size:12px;color:#aaa;">Click any row above to preview</span>
        </div>
        <svg viewBox="0 0 ${svgW} ${svgH}" style="width:100%;max-width:560px;height:auto;display:block;margin:0 auto;">
          <rect x="${x0}" y="${y0}" width="${dw}" height="${dh}" fill="#2b1920" stroke="#e5c07b" stroke-width="2" rx="3" />
          <line x1="${x0}" y1="${hy}" x2="${x0 + dw}" y2="${hy}" stroke="rgba(255,255,255,0.22)" stroke-dasharray="4 4" />
          ${sel.fits ? `
            <line x1="${h1x}" y1="${hy}" x2="${h2x}" y2="${hy}" stroke="#4ade80" stroke-width="3" />
            <line x1="${x0}" y1="${hy}" x2="${h1x}" y2="${hy}" stroke="#e5c07b" stroke-width="2" />
            <text x="${(x0 + h1x) / 2}" y="${hy - 8}" fill="#e5c07b" font-size="11" text-anchor="middle">${escHtml(sel.edge_offset_x)}</text>
            <line x1="${h2x}" y1="${hy}" x2="${x0 + dw}" y2="${hy}" stroke="#e5c07b" stroke-width="2" />
            <text x="${(h2x + x0 + dw) / 2}" y="${hy - 8}" fill="#e5c07b" font-size="11" text-anchor="middle">${escHtml(sel.edge_offset_x)}</text>
            <circle cx="${h1x}" cy="${hy}" r="5.5" fill="#4ade80" stroke="#111" stroke-width="1.5" />
            <circle cx="${h2x}" cy="${hy}" r="5.5" fill="#4ade80" stroke="#111" stroke-width="1.5" />
            <text x="${svgW / 2}" y="${hy + 22}" fill="#4ade80" font-size="11" text-anchor="middle">Center Y: ${escHtml(sel.center_y)} • Span: ${handleMM}mm</text>
          ` : `<text x="${svgW / 2}" y="${hy + 4}" fill="#ff8fa3" font-size="12" text-anchor="middle">Handle (${handleMM}mm) is wider than ${L}" drawer</text>`}
          <text x="${svgW / 2}" y="${y0 - 10}" fill="#ccc" font-size="11" text-anchor="middle">Width: ${L}"</text>
          <text x="${x0 - 10}" y="${hy + 4}" fill="#ccc" font-size="11" text-anchor="end">${H}"</text>
        </svg>
      </div>`;
    }

    pane.innerHTML = `
    <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
      <h3 style="margin:0;color:var(--gold);">${escHtml(hingeJob.job_name)} (#${escHtml(hingeJob.job_number)})</h3>
    </div>
    <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;margin-bottom:12px;">
      <span style="font-size:13px;color:#ccc;">Handle Center-to-Center:</span>
      ${presets}
      <input type="number" placeholder="Custom mm" value="${isCustomMM ? handleMM : ''}" style="width:95px;" onchange="const v=Number(this.value);if(v>0){isCustomMM=true;handleMM=v;renderHingeCalc();}">
    </div>
    <table style="width:100%;border-collapse:collapse;font-size:13px;">
      <thead><tr style="border-bottom:1px solid var(--gold);text-align:left;color:var(--gold);"><th>Drawer (L × H)</th><th>Qty</th><th>Edge Offset X</th><th>Center Y</th><th>Hole 1</th><th>Hole 2</th></tr></thead>
      <tbody>${rows || '<tr><td colspan="6" style="color:#777;padding:8px 0;">No drawer pieces in this job.</td></tr>'}</tbody>
    </table>
    ${svgHtml}`;
}

function exportHingeCsv() {
    if (!hingeJob) return showToast('Select an active job first.');
    downloadServerCsv(`/api/export/hinge/${hingeJob.id}.csv?mm=${handleMM}`, `drawer_drills_${hingeJob.job_number}.csv`);
}

async function renderInventory() {
    const res = await apiFetch('/api/inventory', {
        cache: 'no-store'
    });
    if (!res.ok) return;
    allInventory = await res.json();
    const box = $('inv-list');
    if (!box) return;
    const q = ($('inv-search')?.value || '').trim().toLowerCase();
    const cat = $('inv-cat')?.value || 'All';
    box.innerHTML = '';

    const totalValue = allInventory.reduce((sum, it) => sum + (Number(it.quantity) || 0) * (Number(it.unit_cost) || 0), 0);
    const filtered = allInventory.filter(it => {
        const matchCat = cat === 'All' || String(it.category || '').toLowerCase() === cat.toLowerCase();
        const matchQ = !q || it.name.toLowerCase().includes(q) || it.category.toLowerCase().includes(q);
        return matchCat && matchQ;
    });
    const filteredValue = filtered.reduce((sum, it) => sum + (Number(it.quantity) || 0) * (Number(it.unit_cost) || 0), 0);

    box.appendChild(el('div', {
        style: 'display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:8px;background:#14171f;border:1px solid #2e3444;border-radius:8px;padding:10px 14px;margin-bottom:10px;font-size:13px;'
    }, `
    <span>📦 Showing <strong>${filtered.length}</strong> SKU(s)</span>
    <span>Filtered Value: <strong style="color:#7dd3fc;">$${filteredValue.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}</strong></span>
    <span>Total Warehouse Valuation: <strong style="color:var(--green);font-size:14.5px;">$${totalValue.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}</strong></span>
  `));

    if (!filtered.length) {
        box.appendChild(el('div', {
            style: 'padding:12px;color:#888;font-size:13px;'
        }, 'No inventory items match the selected filter.'));
        return;
    }

    filtered.forEach(it => {
        const low = Number(it.quantity) <= Number(it.min_threshold);
        const uCost = Number(it.unit_cost) || 0;
        const rowVal = (Number(it.quantity) || 0) * uCost;
        box.appendChild(el('div', {
            className: 'card',
            style: `border-color:${low ? '#ff6478' : '#2b303c'}`
        }, `
      <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap;">
        <div>
          <strong>${escHtml(it.name)}</strong> <span style="color:var(--gold)">[${escHtml(it.category)}]</span>
          ${low ? '<span style="color:#ff8fa3;font-weight:bold;margin-left:6px;">⚠ LOW STOCK</span>' : ''}
          <div style="font-size:13px;color:#ccc;margin-top:3px;">
            Stock: <strong>${it.quantity} ${escHtml(it.unit)}</strong> (Alert at ≤ ${it.min_threshold})
            • Unit Cost: <strong style="color:#7dd3fc;">$${uCost.toFixed(2)}</strong>
            • Line Value: <strong style="color:var(--green);">$${rowVal.toFixed(2)}</strong>
          </div>
        </div>
        <div style="display:flex;gap:6px;">
          <button class="btn" onclick="adjInv(${it.id},-1)">-1</button>
          <button class="btn" onclick="adjInv(${it.id},1)">+1</button>
          <button class="btn" style="border-color:#ff6478;color:#ff8fa3;" onclick="delInv(${it.id})">Delete</button>
        </div>
      </div>`));
    });
}

async function saveInvItem() {
    const payload = {
        id: parseInt($('inv-id').value, 10) || null,
        name: $('inv-name').value.trim(),
        category: $('inv-fcat').value,
        quantity: parseFloat($('inv-qty').value) || 0,
        unit: $('inv-unit').value.trim() || 'rolls',
        min_threshold: parseFloat($('inv-min').value) || 0,
        unit_cost: parseFloat($('inv-cost')?.value) || 0
    };
    const res = await apiFetch('/api/inventory', {
        method: 'POST',
        body: payload
    });
    if (!res.ok) return showToast('Could not save inventory item.');
    $('inv-id').value = '';
    $('inv-name').value = '';
    if ($('inv-cost')) $('inv-cost').value = '';
    $('inv-form')?.classList.add('hidden');
    await renderInventory();
}

function openInvForm() {
    $('inv-form')?.classList.toggle('hidden');
}

async function adjInv(id, delta) {
    await apiFetch(`/api/inventory/${id}/adjust`, {
        method: 'POST',
        body: {
            delta
        }
    });
    await renderInventory();
}

async function delInv(id) {
    const res = await apiFetch('/api/inventory/' + id, {
        method: 'DELETE'
    });
    if (!res.ok) {
        const d = await res.json().catch(() => ({}));
        return showToast(d.error || 'Could not delete inventory item.');
    }
    await renderInventory();
    showToast('Inventory item deleted.');
}

function exportInventoryCsv() {
    downloadServerCsv('/api/export/inventory.csv', 'thermo_shop_inventory.csv');
}

function connectSse() {
    if (!authToken) return;
    if (window.evtSource) window.evtSource.close();
    const base = (typeof API_BASE !== 'undefined' && API_BASE) ? API_BASE : '';
    window.evtSource = new EventSource(`${base}/api/events?token=${encodeURIComponent(authToken)}`);
    window.evtSource.onmessage = async e => {
        if (suppressSse) return;
        const msg = JSON.parse(e.data || '{}');
        if (msg.alert) showToast(msg.alert);
        if (msg.type === 'jobs') {
            allJobs = await (await apiFetch('/api/jobs', {
                cache: 'no-store'
            })).json();
            if (currentView === 'jobs') renderJobs();
            if (currentView === 'templates') await loadTemplates();
            if (currentView === 'hinge') renderHingeJobs();
        }
        if (msg.type === 'table' && currentView === 'templates') await pullTableState();
        if (msg.type === 'inventory' && currentView === 'inventory') await renderInventory();
        if (msg.type === 'chat') await renderChat(false);
        if (msg.type === 'presence') await verifyAuthBoot();
    };
    window.evtSource.onerror = () => {
        if (window.evtSource) window.evtSource.close();
        setTimeout(connectSse, 2000);
    };
}

async function nav(v) {
    currentView = v;
    ['hub', 'jobs', 'templates', 'hinge', 'inventory', 'analytics'].forEach(id => {
        const el = $('view-' + id);
        if (el) el.classList.toggle('hidden', id !== v);
    });
    if (v === 'jobs') {
        allJobs = await (await apiFetch('/api/jobs', {
            cache: 'no-store'
        })).json();
        renderJobs();
    }
    if (v === 'templates') return loadTemplates();
    if (v === 'hinge') {
        allJobs = await (await apiFetch('/api/jobs', {
            cache: 'no-store'
        })).json();
        renderHingeJobs();
    }
    if (v === 'inventory') return renderInventory();
    if (v === 'analytics') return loadAnalytics();
}

function openIncidentForm(kind) {
    const box = $('incident-box');
    if (!box) return;
    $('incident-kind').value = kind;
    $('incident-title').textContent = kind === 'service_call' ? '🛠 Log Service Call' : '↩ Log Go Back';
    $('incident-reason').value = '';
    $('incident-ccc').checked = false;
    box.classList.remove('hidden');
    $('incident-reason').focus();
}

async function submitJobIncident(id) {
    const kind = $('incident-kind').value;
    const reason = $('incident-reason').value.trim();
    const ccc_fault = $('incident-ccc').checked;
    if (!reason) return showToast('Please enter a reason for the Go Back or Service Call.');
    const res = await apiFetch(`/api/jobs/${id}/incident`, {
        method: 'POST',
        body: {
            kind,
            reason,
            ccc_fault
        }
    });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) return showToast(data.error || 'Could not save record.');
    allJobs = await (await apiFetch('/api/jobs')).json();
    jobTab = 'active';
    await loadJobDetail(id);
    showToast(kind === 'service_call' ? 'Service Call logged & job reopened.' : 'Go Back logged & job reopened.');
}

let currentAnalyticsPeriod = 'week';

let sessionStartMs = Date.now();

setInterval(() => {
    if (authToken && !document.hidden) {
        apiFetch('/api/telemetry/ping', {
            method: 'POST'
        }).catch(() => {});
    }
}, 15000);

function fmtDuration(secs) {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return h > 0 ? `${h}h ${m}m` : `${m}m ${secs % 60}s`;
}

const CHART_PALETTE = ['#e5c07b', '#7dd3fc', '#86efac', '#c4b5fd', '#fda4af', '#fcd34d', '#67e8f9', '#f9a8d4'];

function buildDonutSvg(breakdown) {
    if (!breakdown.length) {
        return `<div style="width:170px;height:170px;border-radius:50%;border:14px solid #252936;display:flex;align-items:center;justify-content:center;color:#777;font-size:12px;">No Data</div>`;
    }
    const totalJobsSum = breakdown.reduce((acc, c) => acc + c.job_count, 0) || 1;
    const r = 64,
        cx = 85,
        cy = 85,
        circ = 2 * Math.PI * r;
    let offset = 0;

    const slices = breakdown.map((item, idx) => {
        const frac = item.job_count / totalJobsSum;
        const dash = frac * circ;
        const col = CHART_PALETTE[idx % CHART_PALETTE.length];
        const seg = `<circle r="${r}" cx="${cx}" cy="${cy}" fill="transparent" stroke="${col}" stroke-width="20"
      stroke-dasharray="${dash.toFixed(2)} ${(circ - dash).toFixed(2)}"
      stroke-dashoffset="${(-offset).toFixed(2)}"
      transform="rotate(-90 ${cx} ${cy})"
      style="cursor:pointer;transition:opacity 0.15s;"
      onmouseenter="$('donut-hover-lbl').textContent='${escHtml(item.color)}: ${item.job_pct}% of jobs (${item.job_count})'"
      onmouseleave="$('donut-hover-lbl').textContent='Hover slice for %'">
      <title>${escHtml(item.color)} — ${item.job_pct}% of jobs (${item.job_count} jobs, ${item.pieces_count} pcs)</title>
    </circle>`;
        offset += dash;
        return seg;
    }).join('');

    return `
    <div style="display:flex;flex-direction:column;align-items:center;gap:6px;">
      <svg width="170" height="170" viewBox="0 0 170 170">
        <circle r="${r}" cx="${cx}" cy="${cy}" fill="transparent" stroke="#1e222d" stroke-width="20"></circle>
        ${slices}
        <text x="${cx}" y="${cy - 3}" text-anchor="middle" fill="#f3f4f6" font-size="16" font-weight="700">${breakdown.length}</text>
        <text x="${cx}" y="${cy + 13}" text-anchor="middle" fill="#8b92a5" font-size="10">COLORS</text>
      </svg>
      <div id="donut-hover-lbl" style="font-size:11.5px;color:#7dd3fc;min-height:16px;text-align:center;">Hover slice for %</div>
    </div>`;
}

async function loadAnalytics(period = currentAnalyticsPeriod) {
    currentAnalyticsPeriod = period;
    document.querySelectorAll('#analytics-tabs button').forEach(b => {
        b.className = b.getAttribute('data-period') === period ? 'btn-primary' : 'btn';
    });
    const box = $('analytics-body');
    if (!box) return;

    const res = await apiFetch(`/api/analytics?period=${encodeURIComponent(period)}`, {
        cache: 'no-store'
    });
    if (!res.ok) {
        box.innerHTML = '<span style="color:#ff8fa3;">Failed to load analytics.</span>';
        return;
    }
    const payload = await res.json();
    const d = payload.report || payload;
    const t = payload.telemetry || {};
    const thisSessionSecs = Math.floor((Date.now() - sessionStartMs) / 1000);
    const breakdown = Array.isArray(d.color_breakdown) ? d.color_breakdown : [];

    const metrics = [{
            label: 'Jobs Ran',
            val: d.jobs_ran,
            sub: `Out of ${d.total_all_time_jobs ?? 0} total shop jobs created`,
            color: 'var(--gold)'
        },
        {
            label: 'Tables Ran',
            val: d.tables_ran,
            sub: 'Full or partial 100" × 46" beds pressed',
            color: 'var(--gold)'
        },
        {
            label: 'Pieces Ran',
            val: d.pieces_ran,
            sub: 'Individual MDF components completed',
            color: 'var(--green)'
        },
        {
            label: 'Square Footage in Material (MDF) Ran',
            val: `${d.mdf_sq_ft} sq ft`,
            sub: 'Net surface area pressed',
            color: 'var(--green)'
        },
        {
            label: 'Yards of Thermofoil Ran',
            val: `${d.thermofoil_yards} yds`,
            sub: 'Calculated at 3 yards per table run',
            color: '#7dd3fc'
        },
        {
            label: 'Total Material Cost Ran',
            val: `$${Number(d.material_cost_ran || 0).toFixed(2)}`,
            sub: 'MDF sheets + Thermofoil rolls consumed in period',
            color: 'var(--green)'
        },
        {
            label: 'Avg Cost per Pressed Table',
            val: `$${Number(d.avg_cost_per_table || 0).toFixed(2)}`,
            sub: 'Average material spend per 100" × 46" bed run',
            color: '#7dd3fc'
        },
        {
            label: 'Estimated Rework Loss',
            val: `$${Number(d.estimated_rework_loss || 0).toFixed(2)}`,
            sub: 'Material cost attributed to Go Backs & Service Calls',
            color: '#ff8fa3'
        },
        {
            label: 'Go Backs (All-Time Job Rate)',
            val: `${d.go_backs} (${d.go_back_job_pct ?? 0}%)`,
            sub: `${d.go_back_job_pct ?? 0}% of all jobs past & present • CCC Fault: ${d.go_backs_ccc}`,
            color: '#e5c07b'
        },
        {
            label: 'Service Calls (All-Time Job Rate)',
            val: `${d.service_calls} (${d.service_call_job_pct ?? 0}%)`,
            sub: `${d.service_call_job_pct ?? 0}% of all jobs past & present • CCC Fault: ${d.service_calls_ccc}`,
            color: '#ff8fa3'
        }
    ];

    const listRows = metrics.map(m => `
    <div style="display:flex;justify-content:space-between;align-items:center;padding:11px 16px;border-bottom:1px solid #232734;">
      <div>
        <div style="font-size:13.5px;font-weight:600;color:#f3f4f6;">${m.label}</div>
        <div style="font-size:11.5px;color:#8b92a5;margin-top:2px;">${m.sub}</div>
      </div>
      <div style="font-size:17px;font-weight:700;color:${m.color};font-variant-numeric:tabular-nums;">${m.val}</div>
    </div>`).join('');

    const colorBarsHtml = breakdown.length ?
        breakdown.map((c, idx) => {
            const barCol = CHART_PALETTE[idx % CHART_PALETTE.length];
            return `
          <div style="padding:9px 14px;border-bottom:1px solid #202430;">
            <div style="display:flex;justify-content:space-between;align-items:center;font-size:13px;margin-bottom:4px;">
              <span><span style="display:inline-block;width:9px;height:9px;border-radius:50%;background:${barCol};margin-right:6px;"></span><strong>${escHtml(c.color)}</strong></span>
              <span style="color:${barCol};font-weight:700;">${c.job_pct}% of jobs <span style="color:#8b92a5;font-weight:400;">(${c.job_count} jobs • ${c.pieces_count} pcs • ${c.sq_ft} sq ft • $${Number(c.cost_spent || 0).toFixed(2)})</span></span>
            </div>
            <div style="height:6px;background:#14171f;border-radius:4px;overflow:hidden;">
              <div style="height:100%;width:${Math.min(100, c.job_pct)}%;background:${barCol};border-radius:4px;"></div>
            </div>
          </div>`;
        }).join('') :
        '<div style="padding:12px 14px;color:#777;font-size:12.5px;">No thermofoil colors ran in this timeframe.</div>';

    const ftrPct = d.first_time_right_pct ?? 100;
    const gbPct = d.go_back_job_pct ?? 0;
    const scPct = d.service_call_job_pct ?? 0;
    let mlForecastHtml = '';
    const fcRes = await apiFetch('/api/ml/forecast', {
        cache: 'no-store'
    });
    if (fcRes.ok) {
        const fc = await fcRes.json();
        const rows = (fc.items || []).map(it => {
            const warn = it.shortfall > 0 ?
                `<span style="color:#ff8fa3;font-weight:700;">SHORTFALL: ${it.shortfall} ${escHtml(it.unit)}</span>` :
                it.days_left !== null ?
                `<span style="color:#7dd3fc;font-weight:600;">~${it.days_left} days left</span>` :
                '<span style="color:#8b92a5;">No recent burn</span>';
            return `<div style="display:flex;justify-content:space-between;align-items:center;padding:8px 0;border-bottom:1px solid #232734;font-size:13px;">
				<span><strong>${escHtml(it.name)}</strong> <span style="color:#9ca3af;">(${it.on_hand} ${escHtml(it.unit)} on hand • Open jobs need ${it.open_jobs_need})</span></span>
				<span>${warn}</span>
			</div>`;
        }).join('');

        const mi = fc.model_insights || {};
        const conflictsHtml = Array.isArray(fc.conflicts) && fc.conflicts.length ?
            `<div style="margin-top:8px;padding:8px 10px;background:rgba(220,38,38,0.12);border:1px solid #dc2626;border-radius:6px;font-size:12.5px;color:#ff8fa3;">
				<strong>🚨 Schedule &amp; Capacity Conflicts:</strong><br>${fc.conflicts.map(c => `• ${escHtml(c)}`).join('<br>')}
			</div>` : '';
        const batchHtml = Array.isArray(fc.batch_opportunities) && fc.batch_opportunities.length ?
            `<div style="margin-top:8px;padding:8px 10px;background:rgba(16,185,129,0.12);border:1px solid #10b981;border-radius:6px;font-size:12.5px;color:#6ee7b7;">
				<strong>⚡ Speed-Up &amp; Same-Color Batching Opportunities:</strong><br>${fc.batch_opportunities.map(b => `• ${escHtml(b)}`).join('<br>')}
			</div>` : '';
        const driversHtml = Array.isArray(mi.top_drivers) && mi.top_drivers.length ?
            `<div style="margin-top:10px;padding-top:8px;border-top:1px solid #232734;font-size:12px;color:#9ca3af;">
				<strong style="color:var(--gold);">Top Learned Risk Drivers (${mi.n_samples || 0} pcs${mi.cv_auc ? ` • ROC-AUC ${mi.cv_auc}%` : ''}):</strong>
				${mi.top_drivers.map(([k, v]) => `<span style="display:inline-block;background:#14171f;border:1px solid #2c3140;border-radius:4px;padding:1px 6px;margin:2px 4px 0 0;color:#e5e7eb;">${escHtml(k)} (${v}%)</span>`).join('')}
			</div>` :
            '';

        mlForecastHtml = `
      <div class="card" style="padding:14px 16px;border-color:#7dd3fc;">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;flex-wrap:wrap;gap:6px;">
          <span style="font-size:12px;font-weight:700;letter-spacing:0.6px;color:#7dd3fc;text-transform:uppercase;">🧠 ML Inventory Depletion &amp; Open Demand Forecast</span>
          <span style="font-size:11.5px;color:#8b92a5;">Avg ${fc.avg_sqft_per_table} sq ft/table</span>
        </div>
        <div style="font-size:13px;color:#e5e7eb;margin-bottom:8px;padding:6px 10px;background:#14171f;border-radius:6px;">
          Open Queue: <strong>${fc.open_jobs_sqft} sq ft</strong> • Est. Press Tables Needed: <strong style="color:var(--gold);">${fc.est_tables_for_open_jobs}</strong>
        </div>
        ${rows || '<div style="color:#888;font-size:12.5px;">No inventory items found.</div>'}
        ${driversHtml}
      </div>`;
    }

    box.innerHTML = `
    <div style="max-width:840px;margin:0 auto;display:flex;flex-direction:column;gap:14px;">
      <div style="display:flex;flex-wrap:wrap;gap:8px;justify-content:space-between;background:#14171f;border:1px solid #282d3c;border-radius:8px;padding:8px 14px;font-size:12px;color:#9ca3af;">
        <span>👁 Visits: <strong style="color:#e5e7eb;">${t.visits ?? 1}</strong></span>
        <span>⏱ Session: <strong style="color:var(--green);">${fmtDuration(thisSessionSecs)}</strong></span>
        <span>🕒 Total Shop Time: <strong style="color:#7dd3fc;">${fmtDuration(t.active_secs ?? thisSessionSecs)}</strong></span>
        <span>🟢 Active Devices: <strong style="color:var(--gold);">${t.active_sessions ?? 1}</strong></span>
      </div>

      <div class="card" style="padding:14px 16px;border-color:#34394a;">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;flex-wrap:wrap;gap:6px;">
          <strong style="font-size:12.5px;color:var(--gold);text-transform:uppercase;letter-spacing:0.5px;">All-Time Job Quality &amp; Rework Ratio (${d.total_all_time_jobs ?? 0} Total Jobs)</strong>
          <span style="font-size:12px;color:var(--green);">First-Time-Right: <strong>${ftrPct}%</strong></span>
        </div>
        <div style="height:12px;background:#14171f;border-radius:6px;overflow:hidden;display:flex;" title="First-Time-Right ${ftrPct}% | Go Backs ${gbPct}% | Service Calls ${scPct}%">
          <div style="width:${ftrPct}%;background:var(--green);" title="Clean Jobs: ${ftrPct}%"></div>
          <div style="width:${gbPct}%;background:#e5c07b;" title="Go Backs: ${gbPct}%"></div>
          <div style="width:${scPct}%;background:#dc2626;" title="Service Calls: ${scPct}%"></div>
        </div>
        <div style="display:flex;gap:16px;flex-wrap:wrap;font-size:11.5px;color:#9ca3af;margin-top:7px;">
          <span><span style="color:var(--green);">●</span> Clean / No Issues: <strong>${ftrPct}%</strong></span>
          <span><span style="color:#e5c07b;">●</span> Go Backs: <strong>${gbPct}%</strong></span>
          <span><span style="color:#ff8fa3;">●</span> Service Calls: <strong>${scPct}%</strong></span>
        </div>
      </div>

      <div class="card" style="padding:0;overflow:hidden;border-color:#34394a;">
        <div style="padding:10px 16px;background:#161922;border-bottom:1px solid #2c3140;display:flex;justify-content:space-between;align-items:center;">
          <span style="font-size:12px;font-weight:700;letter-spacing:0.6px;color:var(--gold);text-transform:uppercase;">Production &amp; Financial Telemetry</span>
          <span style="font-size:11.5px;color:#8b92a5;">${t.active_jobs ?? 0} Active • ${t.completed_jobs ?? 0} Completed</span>
        </div>
        ${listRows}
      </div>

      <div class="card" style="padding:14px 16px;border-color:#34394a;">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
          <span style="font-size:12px;font-weight:700;letter-spacing:0.6px;color:#7dd3fc;text-transform:uppercase;">Thermofoil Usage % Relative to Jobs Ran (${breakdown.length} Colors)</span>
          <span style="font-size:11.5px;color:#8b92a5;">Scrollable breakdown</span>
        </div>
        <div style="display:flex;flex-wrap:wrap;gap:18px;align-items:center;">
          ${buildDonutSvg(breakdown)}
          <div style="flex:1;min-width:260px;max-height:220px;overflow-y:auto;background:#14171f;border:1px solid #262a35;border-radius:8px;">
            ${colorBarsHtml}
          </div>
        </div>
      </div>

      ${mlForecastHtml}
    </div>`;
};

const bedTimers = new Map();

function playTimerChime() {
    try {
        const ctx = new(window.AudioContext || window.webkitAudioContext)();
        [880, 1174.66].forEach((freq, i) => {
            const osc = ctx.createOscillator();
            const gain = ctx.createGain();
            osc.frequency.value = freq;
            gain.gain.setValueAtTime(0.15, ctx.currentTime + i * 0.18);
            gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + i * 0.18 + 0.4);
            osc.connect(gain);
            gain.connect(ctx.destination);
            osc.start(ctx.currentTime + i * 0.18);
            osc.stop(ctx.currentTime + i * 0.18 + 0.42);
        });
    } catch (_) {}
}

function startBedTimer(tableNum, mode, defaultSec, label) {
    bedTimers.set(tableNum, {
        mode,
        remSec: defaultSec,
        running: true,
        label
    });
    renderTplBeds();
}

function stopBedTimer(tableNum) {
    bedTimers.delete(tableNum);
    renderTplBeds();
}

setInterval(() => {
    let dirty = false;
    for (const [tNum, t] of bedTimers.entries()) {
        if (!t.running) continue;
        t.remSec = Math.max(0, t.remSec - 1);
        dirty = true;
        if (t.remSec === 0) {
            t.running = false;
            playTimerChime();
            showToast(`⏰ Table #${tNum}: ${t.label} complete!`);
        }
    }
    if (dirty && currentView === 'templates') renderTplBeds();
}, 1000);

async function autoNestRemaining() {
    const jobIds = selectedTplJobs.size ?
        [...selectedTplJobs] :
        (tplJob ? [tplJob.id] : []);
    if (!jobIds.length) return showToast('Select one or more active jobs on the left first.');

    const candidates = [];
    for (const jid of jobIds) {
        const jobObj = allJobs.find(j => j.id === jid);
        if (!jobObj || !isOpenStatus(jobObj.status)) continue;
        if (!tplPieces.has(jid)) {
            await reloadTplJobPieces(jid);
        }
        const list = tplPieces.get(jid) || [];
        for (const p of list) {
            if (p.rem <= 0) continue;
            const v0 = p.variants?.at(0) || {
                w: p.sup_w,
                h: p.sup_h
            };
            candidates.push({
                jobId: jobObj.id,
                jobNum: jobObj.job_number,
                pieceId: p.id,
                color: p.color,
                w: v0.w,
                h: v0.h,
                rem: p.rem,
                grain: !!p.wood_grain,
                vgrain: !!p.vertical_grain
            });
        }
    }

    if (!candidates.length) return showToast('No remaining pieces to auto-nest across the selected job(s).');

    const res = await apiFetch('/api/nest/auto', {
        method: 'POST',
        body: {
            tables,
            lockedColor,
            candidates
        }
    });
    if (!res.ok) return showToast('Auto-nest failed.');
    const data = await res.json();
    tables = data.tables || [];
    lockedColor = data.lockedColor || null;
    for (const jid of jobIds) {
        await reloadTplJobPieces(jid);
    }
    renderTplBeds();
    showToast(`Auto-nested ${data.placed_count} piece(s) from ${jobIds.length} job(s) across ${tables.length} press bed(s).`);
}

async function openAdminConsole() {
    const modal = $('admin-modal');
    const body = $('admin-console-body');
    if (!modal || !body) return;
    modal.classList.remove('hidden');
    body.innerHTML = '<div style="padding:16px;color:#aaa;">Verifying SHA-256 audit hash chain...</div>';

    const [auditRes, usersRes] = await Promise.all([
        apiFetch('/api/audit', {
            cache: 'no-store'
        }),
        apiFetch('/api/admin/users', {
            cache: 'no-store'
        })
    ]);

    if (!auditRes.ok || !usersRes.ok) {
        body.innerHTML = '<div style="padding:16px;color:#ff8fa3;">Admin access required to view the Security &amp; Audit Console.</div>';
        return;
    }

    const auditData = await auditRes.json();
    const users = await usersRes.json();
    const v = auditData.verify || {};
    const entries = Array.isArray(auditData.entries) ? auditData.entries : [];

    const chainBanner = v.valid ?
        `<div style="padding:10px 14px;border-radius:8px;background:rgba(74,222,128,0.12);border:1px solid var(--green);color:var(--green);margin-bottom:12px;font-size:13px;">
         ✓ <strong>SHA-256 Audit Chain Verified:</strong> ${v.total_entries} immutable entries • Head Hash: <code style="font-size:11px;color:#e5e7eb;">${escHtml(String(v.head_hash || '').slice(0, 24))}…</code>
       </div>` :
        `<div style="padding:10px 14px;border-radius:8px;background:rgba(220,38,38,0.2);border:1px solid #dc2626;color:#ff8fa3;margin-bottom:12px;font-size:13px;">
         ⚠ <strong>AUDIT CHAIN TAMPER ALERT:</strong> Verification failed at sequence #${v.broken_at_seq ?? '?'}!
       </div>`;

    const userRows = users.map(u => `
    <div style="display:flex;justify-content:space-between;align-items:center;padding:8px 12px;border-bottom:1px solid #232734;font-size:13px;">
      <div><strong>${escHtml(u.username)}</strong> <span style="color:#888;font-size:11px;">(Joined ${escHtml(u.created_at)})</span></div>
      <select onchange="setOperatorRole('${escHtml(u.username)}', this.value)" style="background:#14161c;color:#fff;border:1px solid #4a5060;border-radius:5px;padding:4px 8px;">
        <option value="operator" ${u.role === 'operator' ? 'selected' : ''}>Operator</option>
        <option value="lead" ${u.role === 'lead' ? 'selected' : ''}>Lead</option>
        <option value="admin" ${u.role === 'admin' ? 'selected' : ''}>Admin</option>
      </select>
    </div>`).join('');

    const auditRows = entries.length ?
        entries.map(e => `
        <div style="padding:8px 12px;border-bottom:1px solid #202430;font-size:12px;">
          <div style="display:flex;justify-content:space-between;color:var(--gold);">
            <span><strong>#${e.seq} ${escHtml(e.action)}</strong> • ${escHtml(e.target)}</span>
            <span style="color:#8b92a5;">${new Date(e.timestamp_ms).toLocaleString()} • by <strong>${escHtml(e.actor)}</strong></span>
          </div>
          <div style="color:#d1d5db;margin-top:2px;">${escHtml(e.details)}</div>
          <div style="color:#6b7280;font-size:10.5px;font-family:monospace;margin-top:2px;">SHA-256: ${escHtml(e.entry_hash)}</div>
        </div>`).join('') :
        '<div style="padding:12px;color:#777;font-size:12px;">No audit events recorded yet.</div>';

    body.innerHTML = `
    ${chainBanner}
    <div class="card" style="padding:0;margin-bottom:12px;overflow:hidden;">
      <div style="padding:8px 12px;background:#161922;border-bottom:1px solid #2c3140;font-size:12px;font-weight:700;color:var(--gold);text-transform:uppercase;">Operator Roles (RBAC)</div>
      ${userRows}
    </div>
    <div class="card" style="padding:0;overflow:hidden;">
      <div style="padding:8px 12px;background:#161922;border-bottom:1px solid #2c3140;font-size:12px;font-weight:700;color:#7dd3fc;text-transform:uppercase;">Recent Cryptographic Audit Log (Last 100)</div>
      <div style="max-height:280px;overflow-y:auto;">${auditRows}</div>
    </div>`;
}

async function setOperatorRole(username, role) {
    const res = await apiFetch('/api/admin/users/role', {
        method: 'POST',
        body: {
            username,
            role
        }
    });
    const d = await res.json().catch(() => ({}));
    if (!res.ok) {
        showToast(d.error || 'Could not update role.');
        return openAdminConsole();
    }
    showToast(`Updated ${username} to ${role.toUpperCase()}.`);
    await openAdminConsole();
}

async function triggerHotBackup() {
    const res = await apiFetch('/api/backup', {
        method: 'POST'
    });
    const d = await res.json().catch(() => ({}));
    if (!res.ok) return showToast(d.error || 'Backup failed.');
    showToast(`SQLite Hot Backup saved: ${d.path}`);
    await openAdminConsole();
}

async function refreshReorderBell() {
    if (!authToken) return;
    const res = await apiFetch('/api/reorder-alerts', {
        cache: 'no-store'
    });
    if (!res.ok) return;
    const list = await res.json();
    const unread = list.filter(a => !a.acknowledged).length;
    const btn = $('reorder-bell-btn');
    if (btn) {
        btn.innerHTML = unread > 0 ?
            `🔔 <span style="color:#ff8fa3;font-weight:700;">Reorder Alerts (${unread})</span>` :
            '🔔 Alerts (0)';
        btn.style.borderColor = unread > 0 ? '#dc2626' : '#f59e0b';
    }
    const box = $('reorder-alerts-list');
    if (box) {
        box.innerHTML = list.length ?
            list.map(a => `
          <div style="padding:10px 12px;border-bottom:1px solid #232734;background:${a.acknowledged ? 'transparent' : 'rgba(220,38,38,0.12)'};">
            <div style="display:flex;justify-content:space-between;font-size:11.5px;color:#9ca3af;">
              <span>${a.acknowledged ? '✓ Acknowledged' : '🔴 ACTION NEEDED'}</span>
              <span>${escHtml(a.created_at)}</span>
            </div>
            <div style="font-size:13px;color:#f3f4f6;margin-top:3px;">${escHtml(a.message)}</div>
          </div>`).join('') :
            '<div style="padding:14px;color:#888;font-size:13px;">No low-stock or roll reorder alerts logged.</div>';
    }
}

async function toggleReorderAlerts() {
    const m = $('reorder-alerts-modal');
    if (!m) return;
    m.classList.remove('hidden');
    await refreshReorderBell();
}

async function ackReorderAlerts() {
    await apiFetch('/api/reorder-alerts/ack', {
        method: 'POST'
    });
    await refreshReorderBell();
    showToast('All reorder alerts marked as read.');
}

window.bootWorkshop = async function() {
    $('view-hub')?.classList.remove('hidden');
    connectSse();
    await pullTableState();
    await renderChat();
    await nav('hub');
};
window.bootWorkshop();

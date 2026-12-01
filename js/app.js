const SCALE = 8.0,
	BED_W = 100,
	BED_H = 46,
	BORDER = 2,
	GAP = 2,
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

async function sendChat() {
	const inp = $('chat-input'),
		text = inp.value.trim();
	if (!text) return;
	inp.value = '';
	await apiFetch('/api/chat', {
		method: 'POST',
		body: `recipient=${encodeURIComponent(activeChatPeer)}&message=${encodeURIComponent(text)}`
	});
	await renderChat(true);
}

function renderJobs() {
	const q = ($('job-search')?.value || '').trim().toLowerCase(),
		box = $('jobs-list');
	if (!box) return;
	box.innerHTML = '';
	allJobs.filter(j => j.status === jobTab && (!q || j.job_name.toLowerCase().includes(q) || j.job_number.toLowerCase().includes(q))).forEach(j => {
		box.appendChild(el('div', {
			className: 'card',
			style: `cursor:pointer;border-color:${selectedJob?.id === j.id ? 'var(--gold)' : '#2b303c'}`,
			onclick: () => loadJobDetail(j.id)
		}, `<strong>${escHtml(j.job_name)} <span style="color:var(--gold)">#${escHtml(j.job_number)}</span></strong><div style="font-size:12px;color:#aaa;">Install: ${escHtml(j.installation_date || 'N/A')}</div>`));
	});
}

async function loadJobDetail(id) {
	selectedJob = await (await apiFetch('/api/jobs/' + id)).json();
	renderJobs();
	const rem = selectedJob.pieces
		.filter(p => p.quantity > p.completed_qty)
		.map(p => `<div>• <strong>${p.quantity - p.completed_qty}x</strong> ${p.width}" × ${p.height}" [${escHtml(p.color)}] ${p.is_hamper ? '[Hamper]' : ''} ${p.is_drawer ? '[Drawer]' : ''} ${p.is_slab ? '[Slab]' : ''} ${p.wood_grain ? '[Grain]' : ''} ${p.vertical_grain ? '[V-Grain]' : ''}</div>`)
		.join('');
	const done = selectedJob.pieces.filter(p => p.completed_qty > 0).map(p => `<div>✓ <strong>${p.completed_qty}x</strong> ${p.width}" × ${p.height}" [${escHtml(p.color)}]</div>`).join('');
	const notes = selectedJob.notes.map(n => `<div>- ${escHtml(n.note_text)} <small style="color:#888">(${escHtml(n.created_at)})</small></div>`).join('');
	$('job-detail').innerHTML = `
    <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;">
      <h3 style="margin:0;color:var(--gold)">${escHtml(selectedJob.job_name)} (#${escHtml(selectedJob.job_number)})</h3>
      <div style="display:flex;gap:6px;flex-wrap:wrap;">
        <button class="btn" style="border-color:#e5c07b;color:#e5c07b;" onclick="openIncidentForm('go_back')">↩ Go Back</button>
        <button class="btn" style="border-color:#ff6478;color:#ff8fa3;" onclick="openIncidentForm('service_call')">🛠 Service Call</button>
        ${selectedJob.status === 'active'
          ? `<button class="btn" onclick="openJobModal(selectedJob)">Edit Job</button><button class="btn-primary" onclick="setStatus(${selectedJob.id},'completed')">Mark Complete</button>`
          : `<button class="btn" onclick="setStatus(${selectedJob.id},'active')">Reopen</button><button class="btn-primary" onclick="delJob(${selectedJob.id})">Delete Job</button>`}
      </div>
    </div>

    <div id="incident-box" class="hidden card" style="margin-top:10px;background:#14171f;border-color:#dc2626;">
      <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
        <strong id="incident-title" style="color:#ff8fa3;">Log Go Back</strong>
        <button class="btn" style="padding:2px 8px;font-size:11px;" onclick="$('incident-box').classList.add('hidden')">✕</button>
      </div>
      <div style="font-size:12px;color:#aaa;margin-bottom:6px;">Submitting will automatically reopen this job if closed and record the reason in Notes &amp; Analytics.</div>
      <input type="hidden" id="incident-kind" value="go_back">
      <input type="text" id="incident-reason" placeholder="Reason for Go Back or Service Call..." style="width:100%;margin-bottom:8px;">
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <label style="font-size:13px;color:#e5c07b;cursor:pointer;"><input type="checkbox" id="incident-ccc"> CCC Fault</label>
        <button class="btn-primary" onclick="submitJobIncident(${selectedJob.id})">Save &amp; Reopen Job</button>
      </div>
    </div>

    <p>Install: ${escHtml(selectedJob.installation_date || 'N/A')} | Thermo Ready: ${escHtml(selectedJob.thermofoil_ready_date || 'N/A')}</p>
    <h4>Uncompleted Pieces</h4>${rem || '<span style="color:#888">None</span>'}
    <h4>Completed Pieces</h4>${done || '<span style="color:#888">None</span>'}
    <h4>Notes</h4>${notes || '<span style="color:#888">No notes</span>'}
    <div style="display:flex;gap:6px;margin-top:8px;"><input type="text" id="note-in" placeholder="Add note..." style="flex:1;"><button class="btn-primary" onclick="saveNote(${selectedJob.id})">Save Note</button></div>`;

}

async function setStatus(id, st) {
	await apiFetch(`/api/jobs/${id}/status`, {
		method: 'POST',
		body: 'status=' + st
	});
	allJobs = await (await apiFetch('/api/jobs')).json();
	selectedJob = null;
	renderJobs();
	$('job-detail').innerHTML = '';
}
async function delJob(id) {
	if (!confirm('Delete job?')) return;
	await apiFetch('/api/jobs/' + id, {
		method: 'DELETE'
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
		body: 'note_text=' + encodeURIComponent(v)
	});
	loadJobDetail(id);
}

function openJobModal(job) {
	editJobId = job ? job.id : null;
	$('modal-title').textContent = job ? 'Edit Job #' + job.job_number : 'Create New Job';
	$('m-name').value = job?.job_name || '';
	$('m-num').value = job?.job_number || '';
	$('m-inst').value = job?.installation_date || '';
	$('m-therm').value = job?.thermofoil_ready_date || '';
	$('m-paint').checked = !!job?.paintable_mdf;
	$('modal-rows').innerHTML = '';
	if (job?.pieces?.length) job.pieces.forEach(p => addModalRow(p));
	else addModalRow();
	$('job-modal').classList.remove('hidden');
}

function addModalRow(p = {}) {
	const r = el('div', {
		className: 'm-row',
		style: 'display:flex;gap:5px;align-items:center;flex-wrap:wrap;'
	}, `
    <input type="number" step="0.001" placeholder="W" class="rw" style="width:70px" value="${escHtml(p.width || '')}">
    <input type="number" step="0.001" placeholder="H" class="rh" style="width:70px" value="${escHtml(p.height || '')}">
    <input type="number" placeholder="Qty" class="rq" style="width:55px" value="${Number(p.quantity || 1)}">
    <input type="text" placeholder="Color" class="rc" style="width:90px" value="${escHtml(p.color || 'White')}">
    <label><input type="checkbox" class="r-hamp" ${p.is_hamper ? 'checked' : ''}> Hamper</label>
    <label><input type="checkbox" class="r-draw" ${p.is_drawer ? 'checked' : ''}> Drawer</label>
    <label><input type="checkbox" class="r-slab" ${p.is_slab ? 'checked' : ''}> Slab</label>
    <label><input type="checkbox" class="r-grain" ${p.wood_grain ? 'checked' : ''}> Grain</label>
    <label><input type="checkbox" class="r-vgrain" ${p.vertical_grain ? 'checked' : ''} ${p.wood_grain && p.is_hamper ? '' : 'disabled'}> V-Grain</label>
    <button class="btn" onclick="this.parentElement.remove()">✕</button>`);
	const sync = () => {
		const ok = r.querySelector('.r-grain').checked && r.querySelector('.r-hamp').checked;
		const vg = r.querySelector('.r-vgrain');
		vg.disabled = !ok;
		if (!ok) vg.checked = false;
	};
	r.querySelector('.r-grain').onchange = sync;
	r.querySelector('.r-hamp').onchange = sync;
	$('modal-rows').appendChild(r);
}

async function submitJobModal() {
	const pieces = Array.from(document.querySelectorAll('.m-row')).map(r => [
		r.querySelector('.rw').value, r.querySelector('.rh').value, r.querySelector('.rq').value, r.querySelector('.rc').value.trim() || 'White',
		r.querySelector('.r-grain').checked ? 1 : 0, r.querySelector('.r-vgrain').checked ? 1 : 0,
		r.querySelector('.r-draw').checked ? 1 : 0, r.querySelector('.r-slab').checked ? 1 : 0, r.querySelector('.r-hamp').checked ? 1 : 0
	].join('|')).join(';');
	const body = `job_name=${encodeURIComponent($('m-name').value)}&job_number=${encodeURIComponent($('m-num').value)}&installation_date=${encodeURIComponent($('m-inst').value)}&thermofoil_ready_date=${encodeURIComponent($('m-therm').value)}&paintable_mdf=${$('m-paint').checked ? 1 : 0}&pieces=${encodeURIComponent(pieces)}`;
	await apiFetch(editJobId ? '/api/jobs/' + editJobId : '/api/jobs', {
		method: editJobId ? 'PUT' : 'POST',
		body
	});
	$('job-modal').classList.add('hidden');
	allJobs = await (await apiFetch('/api/jobs')).json();
	renderJobs();
	if (editJobId) loadJobDetail(editJobId);
}

function exportJobsCsv() {
	downloadServerCsv(`/api/export/jobs.csv?status=${encodeURIComponent(jobTab)}`, `thermo_jobs_${jobTab}.csv`);
}

function renderTplJobs() {
	const box = $('tpl-jobs');
	if (!box) return;
	box.innerHTML = '';
	allJobs.filter(j => j.status === 'active').forEach(j => {
		box.appendChild(el('div', {
			className: 'card',
			style: `cursor:pointer;border-color:${tplJob?.id === j.id ? 'var(--gold)' : '#2b303c'}`,
			onclick: async () => {
				tplJob = j;
				renderTplJobs();
				await reloadTplJobPieces(j.id);
			}
		}, `<strong>${escHtml(j.job_name)}</strong><br><small style="color:var(--gold)">#${escHtml(j.job_number)}</small>`));
	});
}

async function reloadTplJobPieces(jobId) {
	const res = await apiFetch(`/api/jobs/${jobId}/support-pieces`);
	if (!res.ok) return;
	tplPieces.set(jobId, await res.json());
	renderTplPieces();
}

function renderTplPieces() {
	const box = $('tpl-pieces');
	if (!box) return;
	box.innerHTML = '';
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
		renderTplPieces();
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
	let w0 = v0.w,
		h0 = v0.h,
		target = null,
		spot = null;
	for (const s of tables) {
		spot = findSpot(s, w0, h0) || (!p.wood_grain ? findSpot(s, h0, w0) : null);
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
		x: spot.x,
		y: spot.y,
		w: w0,
		h: h0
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
		card.appendChild(hdr);

		// 1" Grid background + 2" perimeter border overlay
		const gridPx = SCALE;
		const bed = el('div', {
			style: `position:relative;width:${BED_W * SCALE}px;height:${BED_H * SCALE}px;` +
				`background-color:#12151d;` +
				`background-image:linear-gradient(to right, rgba(255,255,255,0.06) 1px, transparent 1px),` +
				`linear-gradient(to bottom, rgba(255,255,255,0.06) 1px, transparent 1px);` +
				`background-size:${gridPx}px ${gridPx}px;` +
				`border:2px solid var(--gold);overflow:hidden;box-shadow:inset 0 0 0 ${BORDER * SCALE}px rgba(229,192,123,0.08);`
		});

		// Dashed inner usable boundary (96" x 42")
		bed.appendChild(el('div', {
			style: `position:absolute;left:${BORDER * SCALE}px;top:${BORDER * SCALE}px;` +
				`width:${(BED_W - BORDER * 2) * SCALE}px;height:${(BED_H - BORDER * 2) * SCALE}px;` +
				`border:1px dashed rgba(229,192,123,0.35);pointer-events:none;box-sizing:border-box;`
		}));

		// Dimension ruler badge
		bed.appendChild(el('div', {
			style: 'position:absolute;right:6px;bottom:4px;font-size:10px;color:rgba(255,255,255,0.45);pointer-events:none;'
		}, `100" × 46" Bed • 2" Border • 1" Grid`));

		s.placed.forEach(p => {
			const pieceEl = el('div', {
				style: `position:absolute;left:${p.x * SCALE}px;top:${p.y * SCALE}px;width:${p.w * SCALE}px;height:${p.h * SCALE}px;` +
					`background:rgba(114,28,47,0.9);border:1.5px solid var(--gold);color:#fff;font-size:11px;padding:4px;` +
					`cursor:grab;user-select:none;box-sizing:border-box;display:flex;flex-direction:column;justify-content:space-between;`
			}, `
        <div>
          <strong>#${escHtml(p.jobNum)}</strong> • ${p.w}" × ${p.h}"
          <div style="font-size:10px;color:#e5c07b;">${escHtml(p.color)}${p.grain ? ' [Grain]' : ''}</div>
        </div>
      `);

			const ctrl = el('div', {
				style: 'display:flex;gap:3px;margin-top:3px;'
			});
			if (!p.grain) {
				ctrl.appendChild(el('button', {
					className: 'btn',
					style: 'padding:1px 6px;font-size:10px;',
					title: 'Rotate 90°',
					onclick: ev => {
						ev.stopPropagation();
						if (validSpot(s, p.x, p.y, p.h, p.w, p.id)) {
							[p.w, p.h] = [p.h, p.w];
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
				style: 'padding:1px 6px;font-size:10px;',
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

			pieceEl.appendChild(ctrl);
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

function clearTables() {
	tables = [];
	lockedColor = null;
	if (tplJob) reloadTplJobPieces(tplJob.id);
	renderTplBeds();
	pushTableState();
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
		if (!byJob.has(p.jobId)) byJob.set(p.jobId, new Map());
		const m = byJob.get(p.jobId);
		m.set(p.pieceId, (m.get(p.pieceId) || 0) + 1);
	});
	let first = true;
	for (const [jid, m] of byJob.entries()) {
		const tParam = first ? `&tables=${list.length}` : '&tables=0';
		first = false;
		await apiFetch(`/api/jobs/${jid}/runs`, {
			method: 'POST',
			body: Array.from(m.entries()).map(([pid, c]) => `run_${pid}=${c}`).join('&') + tParam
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
	allJobs.filter(j => j.status === 'active').forEach(j => {
		box.appendChild(el('div', {
			className: 'card',
			style: `cursor:pointer;border-color:${hingeJob?.id === j.id ? 'var(--gold)' : '#2b303c'}`,
			onclick: async () => {
				hingeJob = j;
				renderHingeJobs();
				await renderHingeCalc();
			}
		}, `<strong>${escHtml(j.job_name)}</strong><br><small style="color:var(--gold)">#${escHtml(j.job_number)}</small>`));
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
	const res = await apiFetch('/api/inventory');
	if (!res.ok) return;
	allInventory = await res.json();
	const q = ($('inv-search')?.value || '').trim().toLowerCase();
	const box = $('inv-list');
	if (!box) return;
	box.innerHTML = '';

	allInventory.filter(it => !q || it.name.toLowerCase().includes(q) || it.category.toLowerCase().includes(q)).forEach(it => {
		const low = Number(it.quantity) <= Number(it.min_threshold);
		box.appendChild(el('div', {
			className: 'card',
			style: `border-color:${low ? '#ff6478' : '#2b303c'}`
		}, `
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <div>
          <strong>${escHtml(it.name)}</strong> <span style="color:var(--gold)">[${escHtml(it.category)}]</span>
          ${low ? '<span style="color:#ff8fa3;font-weight:bold;margin-left:6px;">⚠ LOW STOCK</span>' : ''}
          <div style="font-size:13px;color:#ccc;margin-top:3px;">Stock: <strong>${it.quantity} ${escHtml(it.unit)}</strong> (Alert at ≤ ${it.min_threshold})</div>
          ${it.notes ? `<div style="font-size:12px;color:#888;">${escHtml(it.notes)}</div>` : ''}
        </div>
        <div style="display:flex;gap:6px;">
          <button class="btn" onclick="adjInv(${it.id},-1)">-1</button>
          <button class="btn" onclick="adjInv(${it.id},1)">+1</button>
          <button class="btn" style="border-color:#ff6478;color:#ff8fa3;" onclick="delInv(${it.id})">Delete</button>
        </div>
      </div>`));
	});
}

function openInvForm() {
	$('inv-form-box')?.classList.toggle('hidden');
}

async function saveInvItem() {
	const name = $('inv-name').value.trim();
	if (!name) return showToast('Item name is required.');
	await apiFetch('/api/inventory', {
		method: 'POST',
		body: `name=${encodeURIComponent(name)}&category=${encodeURIComponent($('inv-cat').value.trim() || 'Thermofoil Roll')}&quantity=${encodeURIComponent($('inv-qty').value || '0')}&unit=${encodeURIComponent($('inv-unit').value.trim() || 'pcs')}&min_threshold=${encodeURIComponent($('inv-min').value || '0')}&notes=${encodeURIComponent($('inv-notes').value.trim())}`
	});
	$('inv-name').value = '';
	$('inv-notes').value = '';
	$('inv-form-box')?.classList.add('hidden');
	await renderInventory();
}

async function adjInv(id, d) {
	await apiFetch(`/api/inventory/${id}/adjust`, {
		method: 'POST',
		body: 'delta=' + d
	});
	renderInventory();
}
async function delInv(id) {
	if (confirm('Delete inventory item?')) {
		await apiFetch('/api/inventory/' + id, {
			method: 'DELETE'
		});
		renderInventory();
	}
}

function exportInventoryCsv() {
	downloadServerCsv('/api/export/inventory.csv', 'thermo_shop_inventory.csv');
}

function connectSse() {
	if (!authToken) return;
	if (window.evtSource) window.evtSource.close();
	window.evtSource = new EventSource(`${API_BASE}/api/events?token=${encodeURIComponent(authToken)}`);
	window.evtSource.onmessage = async e => {
		const msg = JSON.parse(e.data || '{}');
		if (msg.alert) showToast(msg.alert);
		if (suppressSse) return;
		if (msg.type === 'presence') await verifyAuthBoot();
		else if (msg.type === 'jobs') {
			allJobs = await (await apiFetch('/api/jobs')).json();
			if (currentView === 'jobs') {
				renderJobs();
				if (selectedJob) loadJobDetail(selectedJob.id);
			}
			if (currentView === 'templates') {
				tplPieces.clear();
				renderTplJobs();
				if (tplJob) await reloadTplJobPieces(tplJob.id);
			}
			if (currentView === 'hinge') {
				renderHingeJobs();
				if (hingeJob) await renderHingeCalc();
			}
		} else if (msg.type === 'table') await pullTableState();
		else if (msg.type === 'inventory' && currentView === 'inventory') await renderInventory();
		else if (msg.type === 'chat') await renderChat();
	};
}

function nav(v) {
	['hub', 'jobs', 'templates', 'hinge', 'inventory', 'analytics'].forEach(id => {
		const el = $('view-' + id);
		if (el) el.classList.toggle('hidden', id !== v);
	});
	if (v === 'jobs') return loadJobs();
	if (v === 'templates') return loadTemplates();
	if (v === 'hinge') return loadHingeJobs();
	if (v === 'inventory') return loadInventory();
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
	const ccc = $('incident-ccc').checked ? '1' : '0';
	if (!reason) return showToast('Please enter a reason for the Go Back or Service Call.');
	const res = await apiFetch(`/api/jobs/${id}/incident`, {
		method: 'POST',
		body: `kind=${encodeURIComponent(kind)}&reason=${encodeURIComponent(reason)}&ccc_fault=${ccc}`
	});
	if (!res.ok) return showToast('Could not save record.');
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

	const metrics = [{
			label: 'Jobs Ran',
			val: d.jobs_ran,
			sub: 'Unique jobs processed on table',
			color: 'var(--gold)'
		},
		{
			label: 'Tables Ran',
			val: d.tables_ran,
			sub: 'Full or partial 100" × 46" beds run',
			color: 'var(--gold)'
		},
		{
			label: 'Pieces Ran',
			val: d.pieces_ran,
			sub: 'Total individual MDF components pressed',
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
			label: 'Go Backs',
			val: d.go_backs,
			sub: `CCC Fault: ${d.go_backs_ccc}`,
			color: '#e5c07b'
		},
		{
			label: 'Service Calls',
			val: d.service_calls,
			sub: `CCC Fault: ${d.service_calls_ccc}`,
			color: '#ff8fa3'
		}
	];

	const listRows = metrics.map(m => `
    <div style="display:flex;justify-content:space-between;align-items:center;padding:12px 16px;border-bottom:1px solid #232734;">
      <div>
        <div style="font-size:14px;font-weight:600;color:#f3f4f6;">${m.label}</div>
        <div style="font-size:11.5px;color:#8b92a5;margin-top:2px;">${m.sub}</div>
      </div>
      <div style="font-size:18px;font-weight:700;color:${m.color};font-variant-numeric:tabular-nums;">${m.val}</div>
    </div>`).join('');

	const colorsHtml = d.colors_ran.length ?
		d.colors_ran.map(c => `
        <div style="display:flex;justify-content:space-between;align-items:center;padding:8px 14px;border-bottom:1px solid #202430;font-size:13px;">
          <span>🎨 ${escHtml(c)}</span>
          <span style="font-size:11px;color:#8b92a5;">Active in period</span>
        </div>`).join('') :
		'<div style="padding:12px 14px;color:#777;font-size:12.5px;">No thermofoil colors ran in this timeframe.</div>';

	box.innerHTML = `
    <div style="max-width:780px;margin:0 auto;display:flex;flex-direction:column;gap:14px;">
      <!-- Top Subtle Telemetry Strip -->
      <div style="display:flex;flex-wrap:wrap;gap:8px;justify-content:space-between;background:#14171f;border:1px solid #282d3c;border-radius:8px;padding:8px 14px;font-size:12px;color:#9ca3af;">
        <span>👁 Page Visits: <strong style="color:#e5e7eb;">${t.visits ?? 1}</strong></span>
        <span>⏱ This Session: <strong style="color:var(--green);">${fmtDuration(thisSessionSecs)}</strong></span>
        <span>🕒 Total Shop Time: <strong style="color:#7dd3fc;">${fmtDuration(t.active_secs ?? thisSessionSecs)}</strong></span>
        <span>🟢 Active Devices: <strong style="color:var(--gold);">${t.active_sessions ?? 1}</strong></span>
      </div>

      <!-- Clean Main Analytics List -->
      <div class="card" style="padding:0;overflow:hidden;border-color:#34394a;">
        <div style="padding:10px 16px;background:#161922;border-bottom:1px solid #2c3140;display:flex;justify-content:space-between;align-items:center;">
          <span style="font-size:12px;font-weight:700;letter-spacing:0.6px;color:var(--gold);text-transform:uppercase;">Production &amp; Quality Metrics</span>
          <span style="font-size:11.5px;color:#8b92a5;">${t.active_jobs ?? 0} Active Jobs • ${t.completed_jobs ?? 0} Completed</span>
        </div>
        ${listRows}
      </div>

      <!-- Scrollable Different Colors Ran List -->
      <div class="card" style="padding:0;overflow:hidden;border-color:#34394a;">
        <div style="padding:10px 16px;background:#161922;border-bottom:1px solid #2c3140;display:flex;justify-content:space-between;align-items:center;">
          <span style="font-size:12px;font-weight:700;letter-spacing:0.6px;color:#7dd3fc;text-transform:uppercase;">Different Colors Ran (${d.colors_ran.length})</span>
          <span style="font-size:11.5px;color:#8b92a5;">Inventory SKUs: ${t.inventory_skus ?? 0}</span>
        </div>
        <div style="max-height:190px;overflow-y:auto;">
          ${colorsHtml}
        </div>
      </div>
    </div>`;
}

window.bootWorkshop = async function() {
	$('view-hub')?.classList.remove('hidden');
	connectSse();
	await pullTableState();
	await renderChat();
	await nav('hub');
};
window.bootWorkshop();

const isCapAndroid = window.Capacitor && window.Capacitor.getPlatform && window.Capacitor.getPlatform() === 'android';
const API_BASE = isCapAndroid ? 'http://10.0.2.2:8080' : window.location.origin;
let authToken = localStorage.getItem('thermo_java_token') || '';
let authMode = 'login';
let captchaId = '';
const $ = id => document.getElementById(id);
const escHtml = s => String(s ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function el(tag, attrs = {}, html = '') {
    const node = document.createElement(tag);
    Object.entries(attrs).forEach(([k, v]) => {
        if (k === 'style') node.style.cssText = v;
        else if (k === 'className') node.className = v;
        else if (k.startsWith('on') && typeof v === 'function') node[k] = v;
        else node.setAttribute(k, v);
    });
    if (html) node.innerHTML = html;
    return node;
}

function showToast(text) {
    if (!text) return;
    let box = $('toast-stack');
    if (!box) {
        box = el('div', {
            id: 'toast-stack',
            style: 'position:fixed;top:16px;right:16px;z-index:1200;display:flex;flex-direction:column;gap:8px;max-width:340px;pointer-events:none;'
        });
        document.body.appendChild(box);
    }
    const toast = el('div', {
        style: 'background:#20232c;color:#fff;border:1px solid var(--gold);border-left:4px solid var(--green);padding:10px 14px;border-radius:6px;font-size:13px;box-shadow:0 6px 20px rgba(0,0,0,0.55);'
    });
    toast.textContent = text;
    box.appendChild(toast);
    setTimeout(() => toast.remove(), 4500);
}
async function apiFetch(path, options = {}) {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 8000);
    const headers = {
        'X-Requested-With': 'ThermoTS',
        ...(options.headers || {})
    };
    let body = options.body;
    if (body && typeof body === 'object' && !(body instanceof FormData)) {
        headers['Content-Type'] = 'application/json';
        body = JSON.stringify(body);
    } else if (typeof body === 'string' && !headers['Content-Type']) {
        headers['Content-Type'] = body.trim().startsWith('{') ? 'application/json' : 'application/x-www-form-urlencoded';
    }
    if (authToken) headers['Authorization'] = 'Bearer ' + authToken;
    try {
        return await fetch(API_BASE + path, {
            ...options,
            body,
            headers,
            signal: ctrl.signal
        });
    } finally {
        clearTimeout(timer);
    }
}

function loadProtectedApp() {
    return new Promise(resolve => {
        if (window.__appLoaded) return resolve();
        const s = el('script', {
            id: 'protected-app-js',
            src: '/js/app.js?v=1'
        });
        s.onload = () => {
            window.__appLoaded = true;
            resolve();
        };
        document.body.appendChild(s);
    });
}
async function loadCaptcha() {
    const qEl = $('captcha-question');
    if (!qEl) return;
    qEl.textContent = 'Loading check...';
    try {
        const res = await apiFetch('/api/auth/captcha', {
            cache: 'no-store'
        });
        if (!res.ok) {
            qEl.textContent = 'Check failed — click ↻';
            return;
        }
        const data = await res.json();
        captchaId = data.id;
        qEl.textContent = data.question;
        if ($('captcha-ans')) $('captcha-ans').value = '';
    } catch (_) {
        qEl.textContent = 'Server offline — click ↻';
    }
}

function setAuthMode(mode) {
    authMode = mode;
    ['login', 'register', 'forgot'].forEach(m => {
        const btn = $(m === 'register' ? 'tab-reg' : 'tab-' + m);
        if (btn) btn.className = authMode === m ? 'btn-primary' : 'btn';
    });
    const isReg = mode === 'register',
        isReset = mode === 'reset';
    $('auth-user')?.classList.toggle('hidden', isReset);
    $('auth-reset-token')?.classList.toggle('hidden', !isReset);
    $('auth-pass')?.classList.toggle('hidden', mode === 'forgot');
    $('pw-meter-wrap')?.classList.toggle('hidden', !(isReg || isReset));
    $('auth-confirm')?.classList.toggle('hidden', !(isReg || isReset));
    $('auth-pin')?.classList.toggle('hidden', !(isReg || isReset));
    $('captcha-box')?.classList.toggle('hidden', mode === 'forgot' || isReset);
    if ($('auth-err')) $('auth-err').textContent = '';
    if (mode !== 'forgot' && !isReset) loadCaptcha();
}

function updatePwMeter() {
    const len = ($('auth-pass')?.value || '').length;
    const bar = $('pw-meter-bar'),
        txt = $('pw-meter-text');
    if (!bar || !txt) return;
    bar.style.width = Math.min(100, Math.round((len / 20) * 100)) + '%';
    bar.style.background = len < 12 ? '#ff6478' : len < 16 ? '#e5c07b' : '#4ade80';
    txt.textContent = len < 12 ? `Too Short (${len} / 12 chars min)` : len < 16 ? `Strong (${len} chars)` : `Passphrase Grade (${len} chars)`;
}

function clearAuthFields() {
    ['auth-user', 'auth-pass', 'auth-confirm', 'auth-pin', 'captcha-ans', 'auth-reset-token'].forEach(id => {
        if ($(id)) $(id).value = '';
    });
    if ($('auth-err')) $('auth-err').textContent = '';
}
async function verifyAuthBoot() {
    const overlay = $('auth-overlay');
    const wasLocked = !overlay.classList.contains('hidden');
    if (!authToken) {
        overlay.classList.remove('hidden');
        $('chat-fab')?.classList.add('hidden');
        return loadCaptcha();
    }
    try {
        const res = await apiFetch('/api/auth/me', {
            cache: 'no-store'
        });
        if (res.ok) {
            const data = await res.json();
            $('active-operator').textContent = data.username || 'Operator';
            overlay.classList.add('hidden');
            $('chat-fab')?.classList.remove('hidden');
            await loadProtectedApp();
            if (wasLocked && window.bootWorkshop) await window.bootWorkshop();
            else if (!$('sessions-box')?.classList.contains('hidden') && window.renderSessions) await window.renderSessions();
            return;
        }
        if (res.status !== 401) return;
    } catch (_) {
        return;
    }
    localStorage.removeItem('thermo_java_token');
    authToken = '';
    overlay.classList.remove('hidden');
    $('chat-fab')?.classList.add('hidden');
    await loadCaptcha();
}
async function submitAuth() {
    const errEl = $('auth-err');
    errEl.style.color = '#ff8fa3';
    try {
        const u = $('auth-user').value.trim(),
            p = $('auth-pass').value;
        const cf = $('auth-confirm').value,
            pin = $('auth-pin').value;
        const capAns = $('captcha-ans').value.trim(),
            hp = $('auth-website').value;
        const isReg = authMode === 'register';
        const body = isReg ? `username=${encodeURIComponent(u)}&password=${encodeURIComponent(p)}&confirmPassword=${encodeURIComponent(cf)}&pin=${encodeURIComponent(pin)}&captchaId=${encodeURIComponent(captchaId)}&captchaAns=${encodeURIComponent(capAns)}&website=${encodeURIComponent(hp)}` : `username=${encodeURIComponent(u)}&credential=${encodeURIComponent(p)}&captchaId=${encodeURIComponent(captchaId)}&captchaAns=${encodeURIComponent(capAns)}&website=${encodeURIComponent(hp)}`;
        const res = await apiFetch(isReg ? '/api/auth/register' : '/api/auth/login', {
            method: 'POST',
            body
        });
        const data = await res.json();
        if (!res.ok) {
            errEl.textContent = data.error || 'Auth failed';
            return loadCaptcha();
        }
        authToken = data.token;
        localStorage.setItem('thermo_java_token', authToken);
        clearAuthFields();
        $('active-operator').textContent = data.username;
        $('auth-overlay').classList.add('hidden');
        $('chat-fab')?.classList.remove('hidden');
        await loadProtectedApp();
        if (window.bootWorkshop) await window.bootWorkshop();
    } catch (err) {
        errEl.textContent = 'Error: ' + err.message;
    }
}
async function logoutUser() {
    try {
        await apiFetch('/api/auth/logout', {
            method: 'POST'
        });
    } catch (_) {}
    if (window.evtSource) {
        window.evtSource.close();
        window.evtSource = null;
    }
    localStorage.removeItem('thermo_java_token');
    authToken = '';
    clearAuthFields();
    $('chat-drawer')?.classList.add('hidden');
    $('chat-fab')?.classList.add('hidden');
    ['hub', 'jobs', 'templates', 'hinge', 'inventory'].forEach(v => $('view-' + v)?.classList.add('hidden'));
    $('auth-overlay').classList.remove('hidden');
    loadCaptcha();
}
setInterval(() => {
    if (authToken) verifyAuthBoot();
}, 30000);
verifyAuthBoot();

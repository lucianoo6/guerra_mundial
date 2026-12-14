// ---- S4: Ordem de Batalha ----
let oobFilter = 'all', oobSig = '';
function oobArmyStatus(a) {
  const moving = Boolean(a.movement?.path?.length);
  const pname = id => state.provinces?.[id]?.name || `#${id}`;
  if (a.air_mission) return { txt: t('oobAir'), sub: pname(a.air_mission.target), cls: 'blue', moving: true };
  if (a.bombard_target != null) return { txt: t('oobBombard'), sub: pname(a.bombard_target), cls: 'blue', moving: false };
  if (moving) {
    const dest = pname(a.movement.path[a.movement.path.length - 1]);
    const sub = t('oobEta', { e: formatEta(estimateArmyEtaTicks(a)), p: dest });
    if (a.paused) return { txt: t('oobPaused'), sub, cls: 'warn', moving };
    if (a.attack_target != null) return { txt: t('oobAttack', { p: pname(a.attack_target) }), sub, cls: 'bad', moving };
    return { txt: t('upMarching'), sub, cls: 'blue', moving };
  }
  if (a.supplied === false) return { txt: t('upNoSupply'), sub: '', cls: 'warn', moving };
  if (a.stance === 'Fortified') return { txt: t('upFortified'), sub: `+${state.config?.fortify_defense_bonus ?? 3} DEF`, cls: 'ok', moving };
  return { txt: t('oobIdleSt'), sub: '', cls: 'ok', moving };
}
function oobArmyStats(a) {
  const units = (a.units || []).map(uid => state.units?.[uid]).filter(Boolean);
  const counts = {};
  let hp = 0, hpMax = 0, atk = 0, def = 0;
  units.forEach(u => {
    const st = state.config?.units?.[u.kind] || {};
    counts[u.kind] = (counts[u.kind] || 0) + 1;
    hp += Math.max(0, u.hp || 0);
    hpMax += st.max_hp || 100;
    atk += st.attack || 0;
    def += st.defense || 0;
  });
  return { units, counts, hp, hpMax, atk, def };
}
function myArmies() {
  const myId = me();
  return Object.values(state?.armies || {}).filter(a => a.owner === myId && (a.units || []).length).sort((x, y) => x.id - y.id);
}
function renderOob() {
  if (!state) return;
  const rows = myArmies().map(a => ({ a, s: oobArmyStatus(a), st: oobArmyStats(a) }));
  const isMoving = r => r.s.moving;
  const counts = {
    all: rows.length,
    moving: rows.filter(isMoving).length,
    idle: rows.filter(r => !isMoving(r)).length,
    nosupply: rows.filter(r => r.a.supplied === false).length,
  };
  $('oobCntAll').textContent = String(counts.all);
  $('oobCntMoving').textContent = String(counts.moving);
  $('oobCntIdle').textContent = String(counts.idle);
  $('oobCntNoSup').textContent = String(counts.nosupply);
  const totHp = rows.reduce((n, r) => n + r.st.hp, 0);
  const totMax = rows.reduce((n, r) => n + r.st.hpMax, 0);
  $('oobArmiesStat').textContent = String(rows.length);
  $('oobUnitsStat').textContent = String(rows.reduce((n, r) => n + r.st.units.length, 0));
  $('oobHpStat').textContent = `${totMax ? Math.round((totHp / totMax) * 100) : 0}%`;

  const shown = rows.filter(r => oobFilter === 'all'
    || (oobFilter === 'moving' && isMoving(r))
    || (oobFilter === 'idle' && !isMoving(r))
    || (oobFilter === 'nosupply' && r.a.supplied === false));
  const structSig = JSON.stringify([
    currentLang,
    oobFilter,
    selArmy,
    shown.map(({ a, s, st }) => [a.id, a.location, a.supplied, s.cls, s.txt, st.hp, st.hpMax, st.atk, st.def, st.units.length]),
  ]);
  if (structSig === oobSig) {
    // Atualiza apenas o ETA in-place sem destruir os botões da Ordem de Batalha
    shown.forEach(({ a, s }) => {
      const subEl = $('oobRows')?.querySelector(`[data-oob-sub="${a.id}"]`);
      if (subEl) subEl.textContent = s.sub || '';
    });
    return;
  }
  const html = shown.length ? shown.map(({ a, s, st }) => {
    const pct = Math.round((st.hp / Math.max(1, st.hpMax)) * 100);
    const barCls = pct < 35 ? 'red' : pct < 70 ? 'amber' : '';
    const comp = Object.entries(st.counts).sort((x, y) => y[1] - x[1])
      .map(([k, n]) => `<span>${n}× ${escHtml(unitLabel(k))}</span>`).join('');
    const loc = state.provinces?.[a.location];
    const rowCls = [a.id === selArmy ? 'selected' : '', a.supplied === false ? 'nosup' : s.moving ? 'moving' : ''].join(' ');
    return `<button type="button" class="oob-row ${rowCls}" data-oob-army="${a.id}">
      <b>#${a.id}</b>
      <span class="oob-comp">${comp}</span>
      <span class="oob-loc">${escHtml(loc?.name || `#${a.location}`)}<small>${escHtml(terrainLabel(loc?.terrain || 'Plains'))}</small></span>
      <span class="oob-status ${s.cls}">${escHtml(s.txt)}<small data-oob-sub="${a.id}">${escHtml(s.sub || '')}</small></span>
      <span class="oob-hp"><i><u class="${barCls}" style="width:${pct}%"></u></i><b>${pct}%</b></span>
      <span class="oob-atk">${st.atk} / ${st.def}</span>
    </button>`;
  }).join('') : `<div class="lobby-empty">${escHtml(t('oobEmpty'))}</div>`;
  $('oobRows').innerHTML = html;
  oobSig = structSig;
}
function openOob() {
  if (!state) return;
  oobSig = '';
  openModal('modalOob');
  renderOob();
}

// ---- S6: velocidade real da partida (comando SetSpeed no servidor) ----
function currentMatchSummary() {
  return matchesList.find(x => x.id === currentMatchId) || null;
}
function speedLockReason() {
  if (!state || !matchToken) return t('evJoinFirst');
  if (state.finished) return t('speedFinished');
  const m = currentMatchSummary();
  if (m && (m.players || []).some(p => p.claimed && p.id !== state.viewer)) return t('speedLocked');
  return '';
}
function syncSpeedCtl() {
  const box = $('speedCtl');
  if (!box) return;
  const spd = Math.max(1, Math.round(1000 / Math.max(1, matchTickMs)));
  const lock = speedLockReason();
  box.title = lock || t('speedTitle');
  box.querySelectorAll('button').forEach(b => {
    const v = b.dataset.speed;
    b.classList.toggle('active', v === 'pause' ? matchPaused : !matchPaused && Number(v) === spd);
    b.disabled = Boolean(lock);
  });
}
function requestSpeed(v) {
  if (speedLockReason()) { logMsg(speedLockReason(), true); return; }
  const spd = Math.max(1, Math.round(1000 / Math.max(1, matchTickMs)));
  if (v === 'pause') send({ type: 'SetSpeed', speed: [1, 2, 5, 10, 100, 1000].includes(spd) ? spd : 1, paused: !matchPaused });
  else send({ type: 'SetSpeed', speed: Number(v), paused: false });
}
function onSpeedChanged(sp) {
  const wasPaused = matchPaused;
  matchTickMs = Math.max(1, Number(sp.tick_ms) || matchTickMs);
  matchPaused = Boolean(sp.paused);
  lastTickAt = performance.now();
  const m = currentMatchSummary();
  if (m) { m.tick_ms = matchTickMs; m.speed = sp.speed; m.paused = matchPaused; }
  if (matchPaused) logMsg(t('evPaused'));
  else if (wasPaused) logMsg(t('evResumed', { s: sp.speed }));
  else logMsg(t('evSpeedSet', { s: sp.speed }));
  render();
}

// ---- S5: Fila de produção & obras ----
let queueFilter = 'all', queueSig = '';
function queueItems() {
  if (!state) return [];
  const myId = me();
  const pname = id => state.provinces?.[id]?.name || `#${id}`;
  const items = [];
  (state.production || []).filter(o => o.owner === myId).forEach(o => {
    const total = Math.max(o.ticks_left, state.config?.units?.[o.kind]?.build_ticks || o.ticks_left);
    items.push({ type: 'unit', label: t('qUnits'), item: unitLabel(o.kind), where: pname(o.province), province: o.province, left: o.ticks_left, total });
  });
  (state.constructions || []).filter(c => c.owner === myId).forEach(c => {
    const total = Math.max(c.ticks_left, state.config?.buildings?.[c.kind]?.build_ticks || c.ticks_left);
    items.push({ type: 'bldg', label: t('qBldgs'), item: bldgLabel(c.kind), where: pname(c.province), province: c.province, left: c.ticks_left, total });
  });
  (state.missiles || []).forEach(ms => {
    const hostile = ms.owner !== myId;
    items.push({
      type: 'missile', hostile, label: hostile ? t('qMissileHostile') : t('qMissileOwn'), item: `#${ms.id}`,
      where: t('qFromTo', { a: pname(ms.from), b: pname(ms.target) }), province: ms.target,
      left: ms.ticks_left, total: Math.max(ms.ticks_left, ms.ticks_total || ms.ticks_left),
    });
  });
  return items.sort((x, y) => x.left - y.left);
}
function renderQueue() {
  const items = queueItems();
  const cnt = k => items.filter(q => q.type === k).length;
  $('qStatUnits').textContent = String(cnt('unit'));
  $('qStatBldgs').textContent = String(cnt('bldg'));
  $('qStatMissiles').textContent = String(cnt('missile'));
  $('qCntAll').textContent = String(items.length);
  $('qCntUnit').textContent = String(cnt('unit'));
  $('qCntBldg').textContent = String(cnt('bldg'));
  $('qCntMissile').textContent = String(cnt('missile'));
  const shown = items.filter(q => queueFilter === 'all' || q.type === queueFilter);
  const structSig = JSON.stringify([
    currentLang,
    queueFilter,
    shown.map(q => [q.type, q.hostile, q.item, q.province, q.where]),
  ]);
  if (structSig === queueSig) {
    // Atualiza barra e ETA in-place sem destruir os botões da fila
    shown.forEach((q, idx) => {
      const pct = q.total > 0 ? Math.max(0, Math.min(100, Math.round(((q.total - q.left) / q.total) * 100))) : 0;
      const bar = $('queueRows')?.querySelector(`[data-q-bar="${idx}"]`);
      if (bar) bar.style.width = `${pct}%`;
      const pctEl = $('queueRows')?.querySelector(`[data-q-pct="${idx}"]`);
      if (pctEl) pctEl.textContent = `${pct}%`;
      const etaEl = $('queueRows')?.querySelector(`[data-q-eta="${idx}"]`);
      if (etaEl) etaEl.textContent = formatEta(q.left);
    });
    return;
  }
  const html = shown.length ? shown.map((q, idx) => {
    const pct = q.total > 0 ? Math.max(0, Math.min(100, Math.round(((q.total - q.left) / q.total) * 100))) : 0;
    return `<button type="button" class="q-row ${q.type}${q.hostile ? ' hostile' : ''}" data-q-prov="${q.province}">
      <span class="q-type">${escHtml(q.label)}</span>
      <span class="q-item">${escHtml(q.item)}</span>
      <span class="oob-loc">${escHtml(q.where)}</span>
      <span class="q-prog"><i><u data-q-bar="${idx}" style="width:${pct}%"></u></i><b data-q-pct="${idx}">${pct}%</b></span>
      <span class="q-eta" data-q-eta="${idx}">${escHtml(formatEta(q.left))}</span>
    </button>`;
  }).join('') : `<div class="lobby-empty">${escHtml(t('qEmpty'))}</div>`;
  $('queueRows').innerHTML = html;
  queueSig = structSig;
}
function openQueue() {
  if (!state) return;
  queueSig = '';
  openModal('modalQueue');
  renderQueue();
}

// ---- S3: Central de comunicações ----
let commsLog = [], commsUnread = 0, commsFilter = 'all';
const COMMS_MAX = 300;
function recordComms(m) {
  commsLog.push(m);
  if (commsLog.length > COMMS_MAX) commsLog.splice(0, commsLog.length - COMMS_MAX);
  if ($('modalComms')?.classList.contains('open')) renderComms();
  else if (m.from_player !== me()) commsUnread++;
  if (m.from_player !== me()) playAlertTone('message');
  updateCommsBadge();
}
function updateCommsBadge() {
  const b = $('commsBadge');
  if (!b) return;
  b.textContent = String(commsUnread);
  b.classList.toggle('show', commsUnread > 0);
}
function renderComms() {
  const myId = me();
  const n = ch => commsLog.filter(m => m.channel === ch).length;
  $('commsCount').textContent = String(commsLog.length);
  $('commsCntAll').textContent = String(commsLog.length);
  $('commsCntGlobal').textContent = String(n('global'));
  $('commsCntAllies').textContent = String(n('allies'));
  $('commsSub').textContent = t('commsSub', { n: commsLog.length, u: commsUnread });
  const shown = commsLog.filter(m => commsFilter === 'all' || m.channel === commsFilter);
  const feed = $('commsFeed');
  feed.innerHTML = shown.length ? shown.map(m => {
    const mine = m.from_player === myId;
    const chan = m.channel === 'allies' ? t('chanAllies') : t('chanGlobal');
    return `<article class="cm-msg ${m.channel === 'allies' ? 'allies' : ''}${mine ? ' mine' : ''}">
      <div class="cm-head"><b>${escHtml(mine ? t('commsYou') : m.from_name)}</b><i>${escHtml(chan)}</i><time>T:${escHtml(m.tick)}</time></div>
      <p>${escHtml(m.text)}</p>
    </article>`;
  }).join('') : `<div class="td-empty">${escHtml(t('commsEmpty'))}</div>`;
  feed.scrollTop = feed.scrollHeight;
}
function openComms() {
  openModal('modalComms');
  commsUnread = 0;
  updateCommsBadge();
  renderComms();
  setTimeout(() => $('commsInput')?.focus(), 30);
}

// ---- S7: Perfil do comandante & ranking ----
let cmdTab = 'profile', rankingCache = null;
async function loadRanking() {
  try {
    rankingCache = await api('/api/ranking');
  } catch (e) {
    rankingCache = null;
    $('accMsg').textContent = e.message || 'Error';
  }
}
function commanderRankPos() {
  if (!accountProfile || !rankingCache) return null;
  const idx = rankingCache.findIndex(r => r.username === accountProfile.username);
  return idx >= 0 ? idx + 1 : null;
}
function winRate(p) {
  const total = (p.wins || 0) + (p.losses || 0);
  return total ? Math.round(((p.wins || 0) / total) * 100) : 0;
}
function renderCommander() {
  const p = accountProfile;
  const pos = commanderRankPos();
  const ranked = rankingCache?.length || 0;
  $('cmdTitle').textContent = p ? p.username : t('cmdGuest');
  $('cmdRatingStat').textContent = p ? String(p.rating) : '—';
  $('cmdRankStat').textContent = pos ? `#${pos}` : '—';
  $('cmdWlStat').textContent = p ? `${p.wins} / ${p.losses}` : '—';
  $('cmdStatusLine').textContent = p ? t('cmdStatusIn', { n: ranked }) : t('cmdStatusGuest');
  document.querySelectorAll('#cmdTabs button').forEach(b => b.classList.toggle('active', b.dataset.cmdTab === cmdTab));
  $('cmdProfile').style.display = cmdTab === 'profile' ? 'block' : 'none';
  $('cmdRanking').style.display = cmdTab === 'ranking' ? 'block' : 'none';
  $('cmdGuest').style.display = p ? 'none' : 'grid';
  $('cmdCard').style.display = p ? 'grid' : 'none';
  if (p) {
    const wr = winRate(p);
    const cur = matchesList.find(m => (m.players || []).some(pl => pl.account === p.username));
    const curSlot = cur ? cur.players.find(pl => pl.account === p.username) : null;
    $('cmdCardBody').innerHTML = `
      <div class="cmd-hero">
        <span class="cmd-insignia">${escHtml(lobbyInitials(p.username))}</span>
        <div><small>${escHtml(t('cmdKicker'))}</small><h3>${escHtml(p.username)}</h3></div>
        <div class="cmd-rating"><small>${escHtml(t('cmdRatingLbl'))}</small><b>${p.rating}</b></div>
      </div>
      <div class="cmd-metrics">
        <div><small>${escHtml(t('cmdMatches'))}</small><b>${p.matches_played ?? (p.wins + p.losses)}</b></div>
        <div><small>${escHtml(t('cmdWins'))}</small><b style="color:var(--green)">${p.wins}</b></div>
        <div><small>${escHtml(t('cmdLosses'))}</small><b style="color:var(--red)">${p.losses}</b></div>
        <div><small>${escHtml(t('cmdWinRate'))}</small><b>${wr}%</b></div>
        <div><small>${escHtml(t('cmdRankPos'))}</small><b>${pos ? `#${pos}` : escHtml(ranked ? t('cmdOutside', { n: ranked }) : '—')}</b></div>
      </div>
      <div class="cmd-bar"><u style="width:${wr}%"></u></div>
      <div class="cmd-current"><span>${escHtml(t('cmdCurrent'))}</span><b>${cur ? escHtml(`${cur.name} · ${curSlot?.name || ''} · T:${cur.tick}`) : escHtml(t('cmdNoCurrent'))}</b></div>`;
  }
  const rows = rankingCache || [];
  $('rankBody').innerHTML = rows.length ? rows.map((r, i) => {
    const rate = winRate(r);
    const mine = p && r.username === p.username;
    return `<div class="cmd-rank-row${mine ? ' me' : ''}${i < 3 ? ' top' : ''}">
      <b>${i + 1}</b><span>${escHtml(r.username)}</span><b>${r.rating}</b><span>${r.wins} / ${r.losses}</span>
      <span>${r.matches_played ?? (r.wins + r.losses)}</span>
      <span class="wr"><i><u style="width:${rate}%"></u></i><b>${rate}%</b></span>
    </div>`;
  }).join('') : `<div class="lobby-empty">${escHtml(rankingCache ? t('cmdNoRank') : t('loading'))}</div>`;
}
async function openCommander(tab) {
  cmdTab = tab;
  $('accMsg').textContent = '';
  openModal('modalCommander');
  renderCommander();
  await Promise.all([loadRanking(), refreshAccount()]);
  renderCommander();
}

// ---- Minimapa do teatro (projeção equiretangular dos centróides) ----
const MINI_LAT_TOP = 80, MINI_LAT_BOTTOM = -60;
let miniSig = '';
let lastMiniDrawAt = 0;
function miniProject(lon, lat, w, h) {
  return [((lon + 180) / 360) * w, ((MINI_LAT_TOP - lat) / (MINI_LAT_TOP - MINI_LAT_BOTTOM)) * h];
}
function drawMinimap() {
  if (hudHidden || $('warLayersPanel')?.classList.contains('collapsed')) return;
  const cv = $('miniCanvas');
  if (!cv || !state?.provinces) return;
  const now = performance.now();
  if (now - lastMiniDrawAt < 450 && miniSig) {
    updateMiniViewport();
    return;
  }
  lastMiniDrawAt = now;
  const myId = me();
  const sig = JSON.stringify([myId, mapLayerMode, Object.values(state.provinces).map(p => p.owner ?? -1).join(','), (state.alliances || []).length]);
  if (sig !== miniSig) {
    miniSig = sig;
    const ctx = cv.getContext('2d');
    const w = cv.width, h = cv.height;
    ctx.fillStyle = '#080e14';
    ctx.fillRect(0, 0, w, h);
    ctx.strokeStyle = 'rgba(136,177,196,.08)';
    ctx.lineWidth = 1;
    for (let lon = -180; lon <= 180; lon += 30) { const [x] = miniProject(lon, 0, w, h); ctx.beginPath(); ctx.moveTo(x + 0.5, 0); ctx.lineTo(x + 0.5, h); ctx.stroke(); }
    for (let lat = -60; lat <= 80; lat += 20) { const [, y] = miniProject(0, lat, w, h); ctx.beginPath(); ctx.moveTo(0, y + 0.5); ctx.lineTo(w, y + 0.5); ctx.stroke(); }
    Object.values(state.provinces).forEach(p => {
      if (p.is_sea) return;
      const c = centroids[p.id];
      if (!c) return;
      const [x, y] = miniProject(c[0], c[1], w, h);
      let col = 'rgba(120,135,150,.38)';
      if (p.owner === myId) col = (p.occupation_ticks > 0) ? '#f59e0b' : '#38bdf8';
      else if (p.owner != null && isAlliedOrSelf(p.owner)) col = '#22c55e';
      else if (p.owner != null && (p.visible || mapLayerMode === 'diplomacy')) col = '#ef4444';
      ctx.fillStyle = col;
      ctx.fillRect(Math.round(x) - 1, Math.round(y) - 1, 2, 2);
    });
  }
  updateMiniViewport();
}
function updateMiniViewport() {
  const vp = $('miniViewport');
  const cv = $('miniCanvas');
  if (!vp || !cv || !mapReady || !map) return;
  const b = map.getBounds();
  const w = cv.clientWidth, h = cv.clientHeight;
  const west = Math.max(-180, b.getWest()), east = Math.min(180, b.getEast());
  const north = Math.min(MINI_LAT_TOP, b.getNorth()), south = Math.max(MINI_LAT_BOTTOM, b.getSouth());
  const [x1, y1] = miniProject(west, north, w, h);
  const [x2, y2] = miniProject(east, south, w, h);
  vp.style.display = 'block';
  vp.style.left = `${Math.max(0, x1)}px`;
  vp.style.top = `${Math.max(0, y1)}px`;
  vp.style.width = `${Math.max(6, Math.min(w, x2) - Math.max(0, x1))}px`;
  vp.style.height = `${Math.max(6, Math.min(h, y2) - Math.max(0, y1))}px`;
}
$('miniMap')?.addEventListener('click', ev => {
  if (!mapReady || !map) return;
  const r = ev.currentTarget.getBoundingClientRect();
  const fx = (ev.clientX - r.left) / r.width, fy = (ev.clientY - r.top) / r.height;
  const lon = fx * 360 - 180;
  const lat = MINI_LAT_TOP - fy * (MINI_LAT_TOP - MINI_LAT_BOTTOM);
  map.easeTo({ center: [lon, lat], duration: 350 });
});

// ---- Drawer: Registro de Operações ----
let tdFilter = 'all';
let tdOpenIdx = -1;
const TD_ICON = { attack: '⚔', intel: '◉', progress: '▲', system: '•', err: '!' };
function tdMatches(ev, f) {
  if (f === 'all') return true;
  if (f === 'attack') return ev.kind === 'attack' || ev.kind === 'intel';
  if (f === 'progress') return ev.kind === 'progress';
  return ev.kind === 'system' || ev.kind === 'err';
}
function renderTurnDrawer() {
  if (!state) return;
  const myId = me();
  const ownArmies = Object.values(state.armies || {}).filter(a => a.owner === myId);
  const hostileProvs = new Set();
  const ownProvs = new Set();
  Object.values(state.units || {}).forEach(u => {
    if (u.owner === myId) ownProvs.add(u.location);
    else if (!isAlliedOrSelf(u.owner)) hostileProvs.add(u.location);
  });
  const fronts = Array.from(ownProvs).filter(pid => hostileProvs.has(pid)).length;
  const spd = Math.max(1, Math.round(1000 / Math.max(1, matchTickMs)));
  $('tdTick').textContent = String(state.tick);
  $('tdSub').textContent = `${currentMatchId} // ${t('tdSpeed', { s: spd, ms: matchTickMs })}`;
  const total = unifiedEvents.length;
  const readPct = total ? Math.round(((total - Math.min(unreadEvents, total)) / total) * 100) : 100;
  $('tdStatusLbl').textContent = unreadEvents ? t('tdUnread', { n: unreadEvents }) : t('tdSync');
  $('tdStatusPct').textContent = `${readPct}%`;
  $('tdStatusBar').style.width = `${readPct}%`;
  $('tdStatusSub').textContent = t('tdStatusSub', { e: total, u: unreadEvents });
  $('tdBattles').textContent = String(fronts);
  $('tdMoving').textContent = String(ownArmies.filter(a => a.movement?.path?.length).length);
  $('tdSupply').textContent = String(ownArmies.filter(a => !a.supplied).length);
  $('tdCntAll').textContent = String(total);
  $('tdCntAttack').textContent = String(unifiedEvents.filter(ev => tdMatches(ev, 'attack')).length);
  $('tdCntProgress').textContent = String(unifiedEvents.filter(ev => tdMatches(ev, 'progress')).length);
  $('tdCntSystem').textContent = String(unifiedEvents.filter(ev => tdMatches(ev, 'system')).length);
  const linkOn = Boolean(ws && ws.readyState === 1);
  $('tdLinkDot').classList.toggle('on', linkOn);
  $('tdLinkTxt').textContent = linkOn ? t('tdLinkOn') : t('tdLinkOff');

  const feed = $('tdFeed');
  feed.replaceChildren();
  const list = unifiedEvents.map((ev, idx) => ({ ev, idx })).filter(({ ev }) => tdMatches(ev, tdFilter)).slice(0, 120);
  if (!list.length) {
    const empty = document.createElement('div');
    empty.className = 'td-empty';
    empty.textContent = t('tdEmpty');
    feed.appendChild(empty);
    return;
  }
  list.forEach(({ ev, idx }) => {
    const art = document.createElement('article');
    art.className = `td-event ${ev.kind}${tdOpenIdx === idx ? ' open' : ''}`;
    const sum = document.createElement('button');
    sum.type = 'button';
    sum.className = 'td-sum';
    sum.innerHTML = `<time>T:${escHtml(ev.tick)}</time><span class="td-ico">${escHtml(TD_ICON[ev.kind] || '•')}</span><span class="td-copy"><small>${escHtml(ev.category || ev.kind)}</small><b>${escHtml(ev.text)}</b></span><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"><path d="m9 7 5 5-5 5"/></svg>`;
    sum.onclick = () => { tdOpenIdx = tdOpenIdx === idx ? -1 : idx; renderTurnDrawer(); };
    art.appendChild(sum);
    if (tdOpenIdx === idx && ev.province != null && centroids[ev.province]) {
      const det = document.createElement('div');
      det.className = 'td-detail';
      const go = document.createElement('button');
      go.type = 'button';
      go.textContent = `${t('tdViewMap')} · ${state.provinces?.[ev.province]?.name || ev.province}`;
      go.onclick = () => {
        selProv = ev.province;
        selCountryIso = provMeta[ev.province]?.country || null;
        closeModal('modalTurnLog');
        if (mapReady) map.easeTo({ center: centroids[ev.province], zoom: Math.max(map.getZoom(), 3.6), duration: 400 });
        render();
      };
      det.appendChild(go);
      art.appendChild(det);
    }
    feed.appendChild(art);
  });
}
function openTurnDrawer() {
  openModal('modalTurnLog');
  renderTurnDrawer();
}

// ---- Modal: Relatório de Vitória ----
let vicTab = 'summary';
// S8: histórico de VP vindo de GET /api/matches/{id}/vp_history (cache por partida + tick).
let vpHistoryCache = { key: '', data: null, error: '', loading: false };

async function loadVpHistory() {
  const key = `${currentMatchId}|${state?.tick ?? 0}`;
  if (!currentMatchId || vpHistoryCache.loading || vpHistoryCache.key === key) return;
  vpHistoryCache = { key, data: vpHistoryCache.data, error: '', loading: true };
  try {
    const data = await api(`/api/matches/${encodeURIComponent(currentMatchId)}/vp_history`);
    vpHistoryCache = { key, data, error: '', loading: false };
  } catch (e) {
    vpHistoryCache = { key, data: null, error: e.message || String(e), loading: false };
  }
  if (vicTab === 'campaign' && $('modalVictory')?.classList.contains('open')) renderVictoryModal();
}

const VP_CHART_TOP = 8;
function vpChartSeries(data) {
  const last = data.samples[data.samples.length - 1]?.vp || {};
  const ranked = data.players.slice().sort((a, b) => (last[b.id] || 0) - (last[a.id] || 0) || a.id - b.id);
  const myId = me();
  const top = new Set(ranked.slice(0, VP_CHART_TOP).map(p => p.id));
  if (myId != null) top.add(myId);
  return ranked.map(p => ({
    id: p.id, name: p.name, top: top.has(p.id),
    color: p.id === myId ? '#38bdf8' : (p.id === data.winner ? '#f0bd54' : (factionOf(p.id)?.color || '#9aa5b4')),
    points: data.samples.map(s => [s.tick, s.vp[p.id] || 0]),
  }));
}

function renderVictoryCampaign(main) {
  const d = vpHistoryCache.data;
  const head = (sub) => `<div class="vic-section-title"><span>${escHtml(t('vicCampaignTitle'))}</span><small>${escHtml(sub)}</small></div>`;
  loadVpHistory();
  if (!d || !d.samples?.length) {
    const msg = vpHistoryCache.error ? t('vicCampaignErr', { e: vpHistoryCache.error })
      : (vpHistoryCache.loading || !d ? t('vicCampaignLoading') : t('vicCampaignEmpty'));
    main.innerHTML = `<div class="vic-section" style="margin-top:0">${head('—')}<div class="vic-empty">${escHtml(msg)}</div></div>`;
    return;
  }
  const data = Object.assign({}, d, { winner: state.winner });
  const series = vpChartSeries(data);
  const W = 720, H = 300, L = 40, R = 12, T = 12, B = 24;
  const t0 = d.samples[0].tick, t1 = Math.max(t0 + 1, d.samples[d.samples.length - 1].tick);
  const maxVp = Math.max(d.victory_points_goal || 0, ...series.flatMap(s => s.points.map(p => p[1])), 1);
  const x = tk => L + ((tk - t0) / (t1 - t0)) * (W - L - R);
  const y = vp => T + (1 - vp / maxVp) * (H - T - B);
  const grid = [0, .25, .5, .75, 1].map(f => {
    const v = Math.round(maxVp * f);
    return `<line class="ax" x1="${L}" x2="${W - R}" y1="${y(v)}" y2="${y(v)}"/><text class="ax-lbl" x="${L - 6}" y="${y(v) + 3}" text-anchor="end">${v}</text>`;
  }).join('');
  const xt = [0, .5, 1].map(f => {
    const tk = Math.round(t0 + (t1 - t0) * f);
    return `<text class="ax-lbl" x="${x(tk)}" y="${H - 6}" text-anchor="${f === 0 ? 'start' : f === 1 ? 'end' : 'middle'}">T:${tk}</text>`;
  }).join('');
  const goal = d.victory_points_goal
    ? `<line class="goal" x1="${L}" x2="${W - R}" y1="${y(d.victory_points_goal)}" y2="${y(d.victory_points_goal)}"/><text class="goal-lbl" x="${W - R}" y="${y(d.victory_points_goal) - 4}" text-anchor="end">${escHtml(t('vicGoalLine', { g: d.victory_points_goal }))}</text>`
    : '';
  const myId = me();
  const ordered = series.filter(s => !s.top).concat(series.filter(s => s.top && s.id !== myId), series.filter(s => s.id === myId));
  const lines = ordered.map(s => {
    const pts = s.points.map(([tk, vp]) => `${x(tk).toFixed(1)},${y(vp).toFixed(1)}`).join(' ');
    const cls = `ln${s.top ? '' : ' dim'}${s.id === myId ? ' me' : ''}`;
    return `<polyline class="${cls}" style="stroke:${s.color}" points="${pts}"/>`;
  }).join('');
  const legend = series.filter(s => s.top).map(s => `<span><i style="background:${s.color}"></i>${flagHtmlForPlayer(s.id, 'sm')}${escHtml(s.name)}</span>`).join('')
    + (series.some(s => !s.top) ? `<span><i style="background:#3a444d"></i>${escHtml(t('vicOthers'))}</span>` : '');
  main.innerHTML = `<div class="vic-section" style="margin-top:0">${head(t('vicCampaignSub', { n: d.interval }))}
    <div class="vic-chart" id="vicChart"><svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" role="img" aria-label="${escHtml(t('vicCampaignTitle'))}">
      ${grid}${goal}${lines}${xt}<line class="cross" id="vicCross" x1="0" x2="0" y1="${T}" y2="${H - B}" style="display:none"/></svg>
      <div class="vic-chart-tip" id="vicChartTip"></div></div>
    <div class="vic-legend">${legend}</div></div>`;
  bindVictoryChartHover(series.filter(s => s.top), d.samples, { W, L, R, x });
}

function bindVictoryChartHover(series, samples, geo) {
  const box = $('vicChart'), svg = box?.querySelector('svg'), tip = $('vicChartTip'), cross = $('vicCross');
  if (!svg) return;
  svg.onmouseleave = () => { tip.style.display = 'none'; cross.style.display = 'none'; };
  svg.onmousemove = (ev) => {
    const rect = svg.getBoundingClientRect();
    const vx = ((ev.clientX - rect.left) / rect.width) * geo.W;
    let idx = 0, best = Infinity;
    samples.forEach((s, i) => { const dd = Math.abs(geo.x(s.tick) - vx); if (dd < best) { best = dd; idx = i; } });
    const s = samples[idx];
    const cx = geo.x(s.tick);
    cross.setAttribute('x1', cx); cross.setAttribute('x2', cx); cross.style.display = '';
    const rows = series.map(se => ({ se, vp: s.vp[se.id] || 0 })).sort((a, b) => b.vp - a.vp)
      .map(r => `<div><span style="color:${r.se.color}">${escHtml(r.se.name)}</span><span>${r.vp}</span></div>`).join('');
    tip.innerHTML = `<b>TICK ${s.tick}</b>${rows}`;
    tip.style.display = 'block';
    const px = (cx / geo.W) * rect.width;
    tip.style.left = px > rect.width / 2 ? `${Math.max(0, px - tip.offsetWidth - 4)}px` : `${px + 16}px`;
  };
}
let vicAutoShownFor = '';
function victoryRanking() {
  return Object.values(state.players || {}).slice()
    .sort((a, b) => (b.victory_points || 0) - (a.victory_points || 0) || a.id - b.id);
}
function syncVictory() {
  const btn = $('btnOpenVictory');
  if (!btn || !state) return;
  btn.style.display = state.finished ? 'flex' : 'none';
  if (!state.finished) return;
  const pos = victoryRanking().findIndex(p => p.id === me());
  $('victoryRankBadge').textContent = pos >= 0 ? `#${pos + 1}` : '—';
  const key = `${currentMatchId}|${state.winner ?? 'draw'}`;
  if (vicAutoShownFor !== key) {
    vicAutoShownFor = key;
    openModal('modalVictory');
    renderVictoryModal();
  }
}
function renderVictoryModal() {
  if (!state) return;
  const myId = me();
  const goal = state.victory_points_goal || 1;
  const ranking = victoryRanking();
  const pos = ranking.findIndex(p => p.id === myId);
  const myPl = state.players?.[myId];
  const myVp = myPl?.victory_points || 0;
  const won = state.winner != null && state.winner === myId;
  const draw = state.winner == null;
  const winnerName = state.winner != null ? (state.players?.[state.winner]?.name || '?') : t('draw');
  const modal = document.querySelector('#modalVictory .victory-modal');
  modal.classList.toggle('defeat', !won && !draw);
  $('vicTitle').textContent = won ? t('vicWinTitle') : draw ? t('vicDrawTitle') : t('vicLossTitle');
  $('vicSub').textContent = t('vicSub', { m: currentMatchId, t: state.tick });
  $('vicScore').textContent = String(myVp);
  $('vicScoreSub').textContent = t('vicScoreSub', { g: goal });
  $('vicRank').textContent = pos >= 0 ? `#${pos + 1}` : '—';
  $('vicStamp').textContent = `TICK ${state.tick} · ${t('vicNations', { n: ranking.length })}`;
  $('vicFtrLeft').textContent = `AFTER-ACTION REPORT // ${String(currentMatchId).toUpperCase()}`;
  $('vicVerdict').textContent = won ? t('vicWinVerdict') : draw ? t('vicDrawVerdict') : t('vicLossVerdict');
  const reason = state.players?.[state.winner]?.victory_points >= goal ? t('vicWinTxt', { g: goal }) : t('vicElimTxt');
  $('vicVerdictTxt').textContent = won ? reason : draw ? t('vicDrawTxt') : t('vicLossTxt', { w: winnerName, reason });

  const myProvs = Object.values(state.provinces || {}).filter(p => !p.is_sea && p.owner === myId);
  const keyProvs = myProvs.filter(p => p.is_key_province).length;
  const techs = (myPl?.researched_techs || []).length;
  const armies = Object.values(state.armies || {}).filter(a => a.owner === myId).length;
  const units = Object.values(state.units || {}).filter(u => u.owner === myId).length;

  const br = $('vicBreakdown');
  br.innerHTML = [
    [t('vicProvinces'), myProvs.length], [t('vicKeyProv'), keyProvs], [t('vicTechs'), techs],
    [t('vicArmies'), armies], [t('vicUnits'), units],
  ].map(([k, v]) => `<span><small>${escHtml(k)}</small><b>${escHtml(v)}</b></span>`).join('')
    + `<span class="total"><small>${escHtml(t('vicTotal'))}</small><b>${myVp} / ${goal}</b></span>`;

  document.querySelectorAll('#vicTabs button').forEach(b => b.classList.toggle('active', b.dataset.vicTab === vicTab));
  const main = $('vicMain');
  const barRow = (p, i, maxVp) => {
    const vp = p.victory_points || 0;
    const pct = Math.round((vp / Math.max(1, maxVp)) * 100);
    const cls = `vic-bar${p.id === myId ? ' me' : ''}${p.id === state.winner ? ' win' : ''}`;
    return `<div class="${cls}"><span>#${i + 1}</span><span>${flagHtmlForPlayer(p.id, 'sm')}${escHtml(p.name)}</span><i><u style="width:${pct}%"></u></i><b>${vp} VP</b></div>`;
  };
  if (vicTab === 'summary') {
    const pctGoal = Math.round((myVp / goal) * 100);
    main.innerHTML = `<div class="vic-metrics">
        <div><small>${escHtml(t('vicScoreLbl'))}</small><b>${myVp}</b><em>${escHtml(t('vicGoalPct', { p: pctGoal }))}</em></div>
        <div><small>${escHtml(t('vicProvinces'))}</small><b>${myProvs.length}</b><em>★ ${keyProvs}</em></div>
        <div><small>${escHtml(t('vicTechs'))}</small><b>${techs}</b><em>/ ${Object.keys(state.config?.techs || {}).length}</em></div>
        <div><small>${escHtml(t('vicUnits'))}</small><b>${units}</b><em>${armies} ${escHtml(t('vicArmies'))}</em></div>
      </div>
      <div class="vic-section"><div class="vic-section-title"><span>${escHtml(t('vicStandingsTop'))}</span><small>${escHtml(t('vicScoreSub', { g: goal }))}</small></div>
        <div class="vic-bars">${ranking.slice(0, 8).map((p, i) => barRow(p, i, goal)).join('')}</div></div>`;
  } else if (vicTab === 'standings') {
    main.innerHTML = `<div class="vic-section" style="margin-top:0"><div class="vic-section-title"><span>${escHtml(t('vicTabStandings'))}</span><small>${escHtml(t('vicNations', { n: ranking.length }))}</small></div>
      <div class="vic-bars">${ranking.map((p, i) => barRow(p, i, goal)).join('')}</div></div>`;
  } else if (vicTab === 'campaign') {
    renderVictoryCampaign(main);
  } else {
    const combat = unifiedEvents.filter(ev => ev.kind === 'attack');
    main.innerHTML = `<div class="vic-section" style="margin-top:0"><div class="vic-section-title"><span>${escHtml(t('vicLogTitle'))}</span><small>${combat.length}</small></div>
      ${combat.length ? combat.slice(0, 60).map(ev => `<div class="vic-log-row"><span>T:${escHtml(ev.tick)}</span><i></i><div><small>${escHtml(ev.category || 'COMBAT')}</small><b>${escHtml(ev.text)}</b></div></div>`).join('') : `<div class="vic-empty">${escHtml(t('vicNoLog'))}</div>`}</div>`;
  }
}

function renderWarAlerts() {
  const box = $('warAlerts');
  if (!box || !state) return;
  const myId = me();
  const unsupArmies = Object.values(state.armies || {}).filter(a => a.owner === myId && !a.supplied);
  const ownProvsWithUnits = new Set();
  const hostileProvsWithUnits = new Set();
  Object.values(state.units || {}).forEach(u => {
    if (u.owner === myId) ownProvsWithUnits.add(u.location);
    else if (!isAlliedOrSelf(u.owner)) hostileProvsWithUnits.add(u.location);
  });
  const combatProvs = Array.from(ownProvsWithUnits).filter(pid => hostileProvsWithUnits.has(pid));
  const sig = JSON.stringify([currentLang, unsupArmies.length, unsupArmies[0]?.location, combatProvs.length, combatProvs[0], unreadEvents]);
  if (sig === lastAlertsSig) return;
  lastAlertsSig = sig;

  box.replaceChildren();
  const addCard = (cls, ico, small, title, detail, onClick) => {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `war-alert ${cls}`;
    btn.innerHTML = `<span class="war-alert-ico">${escHtml(ico)}</span><span class="war-alert-copy"><small>${escHtml(small)}</small><b>${escHtml(title)}</b><em>${escHtml(detail)}</em></span>`;
    btn.onclick = onClick;
    box.appendChild(btn);
  };

  if (unsupArmies.length > 0) {
    const loc = unsupArmies[0].location;
    const pname = state.provinces[loc]?.name || `#${loc}`;
    addCard('warn', '!', 'LOGISTICS', t('supplyWarningTitle'), `${unsupArmies.length} ${t('unitsShort')} · ${pname}`, () => {
      selProv = loc;
      if (mapReady && centroids[loc]) map.easeTo({ center: centroids[loc], zoom: Math.max(map.getZoom(), 3.6), duration: 400 });
      render();
    });
  }
  if (combatProvs.length > 0) {
    const loc = combatProvs[0];
    const pname = state.provinces[loc]?.name || `#${loc}`;
    addCard('combat', '⚔', 'FRONT', t('combatActiveTitle'), `${pname}${combatProvs.length > 1 ? ` (+${combatProvs.length - 1})` : ''}`, () => {
      selProv = loc;
      if (mapReady && centroids[loc]) map.easeTo({ center: centroids[loc], zoom: Math.max(map.getZoom(), 3.8), duration: 400 });
      render();
    });
  }
  if (unreadEvents > 0) {
    addCard('info', String(unreadEvents > 9 ? '9+' : unreadEvents), t('tabEvents'), t('hdrEvents'), unifiedEvents[0]?.text || '', () => {
      setActiveTab('events', true);
    });
  }
}

let lastWarResSig = '';
function renderWarResearchModal() {
  if (!state) return;
  const mePl = state.players?.[me()];
  const researched = new Set(mePl?.researched_techs || []);
  const active = mePl?.active_research || null;
  const res = mePl?.resources || null;
  const resSpeedPct = mePl?.research_speed_pct || 100;
  const effResearchTicks = (base) => Math.max(1, Math.round((base * 100) / Math.max(50, resSpeedPct)));
  const allTechs = state.config?.techs || {};
  const totalCount = Object.keys(allTechs).length;

  $('warResDoneStat').textContent = `${researched.size}/${totalCount}`;
  $('warResActiveStat').textContent = active ? formatEta(active.ticks_left) : '---';
  if (active) {
    const td = allTechs[active.tech_id];
    $('warResStatusLine').textContent = t('researchInProgress', { name: techName(td || { id: active.tech_id, name: active.tech_id }), t: active.ticks_left, eta: formatEta(active.ticks_left) });
  } else {
    $('warResStatusLine').textContent = t('researchSummary', { done: researched.size, total: totalCount });
  }
  $('warResFooterRight').textContent = `P&D ${(resSpeedPct / 100).toFixed(2)}x · T:${state.tick}`;

  if (!allTechs[selectedWarTechId]) {
    selectedWarTechId = Object.keys(allTechs)[0] || '';
  }

  const affordMask = Object.keys(allTechs).sort().map(id => canAffordCost(res, allTechs[id]?.cost) ? '1' : '0').join('');
  const warSig = JSON.stringify([currentLang, Array.from(researched).sort(), active?.tech_id || null, selectedWarTechId, matchTickMs, affordMask, resSpeedPct]);
  if (warSig === lastWarResSig) {
    // Atualiza progresso e ETA in-place sem destruir os botões a cada tick (corrige falha de clique em 5x/10x)
    if (active) {
      const etaTxt = formatEta(active.ticks_left);
      const pct = Math.max(0, Math.min(100, Math.round(((active.ticks_total - active.ticks_left) / Math.max(1, active.ticks_total)) * 100)));
      const progBar = $('warTechTree')?.querySelector('.war-tech-node.active .war-node-prog i');
      if (progBar) progBar.style.width = `${Math.max(4, pct)}%`;
      if (selectedWarTechId === active.tech_id) {
        const arc = $('warResArc');
        if (arc) {
          const circ = 2 * Math.PI * 38;
          arc.setAttribute('stroke-dashoffset', (circ * (1 - pct / 100)).toFixed(2));
        }
        const timeEl = $('warResTime');
        if (timeEl) timeEl.textContent = etaTxt;
        const pctEl = $('warResPct');
        if (pctEl) pctEl.textContent = `${pct}%`;
        const btn = $('warResCmdBtn');
        if (btn) btn.textContent = `${t('researching')} (${etaTxt})`;
      }
    }
    return;
  }
  lastWarResSig = warSig;

  const branches = [
    { code: 'LW', name: currentLang === 'en' ? 'Land Warfare' : 'Guerra Terrestre', ids: ['field_logistics', 'mechanized_doctrine', 'composite_armor'] },
    { code: 'AS', name: currentLang === 'en' ? 'Air & Radar' : 'Aéreo & Radar', ids: ['radar_network', 'air_defense_grid'] },
    { code: 'EW', name: currentLang === 'en' ? 'Ballistics & Missiles' : 'Artilharia & Mísseis', ids: ['precision_ballistics', 'aerial_bombs', 'tactical_missiles'] },
  ];
  const knownIds = new Set(branches.flatMap(b => b.ids));
  const extraIds = Object.keys(allTechs).filter(id => !knownIds.has(id));
  if (extraIds.length) branches.push({ code: 'EX', name: 'Special', ids: extraIds });

  const tree = $('warTechTree');
  tree.replaceChildren();
  const hdr = document.createElement('div');
  hdr.className = 'war-tier-hdr';
  hdr.innerHTML = '<span>BRANCH</span><span>TIER I</span><span>TIER II</span><span>TIER III</span>';
  tree.appendChild(hdr);

  branches.forEach(br => {
    const row = document.createElement('div');
    row.className = 'war-branch';
    const lbl = document.createElement('div');
    lbl.className = 'war-branch-lbl';
    lbl.innerHTML = `<b>${escHtml(br.code)}</b><span>${escHtml(br.name)}</span>`;
    const line = document.createElement('div');
    line.className = 'war-branch-line';
    row.append(lbl, line);

    br.ids.slice(0, 3).forEach((tid, idx) => {
      const tech = allTechs[tid];
      if (!tech) return;
      const isDone = researched.has(tid);
      const isActive = Boolean(active && active.tech_id === tid);
      const missingPre = (tech.prerequisites || []).some(p => !researched.has(p));
      const status = isDone ? 'done' : isActive ? 'active' : missingPre ? 'locked' : 'avail';
      const tier = ['I', 'II', 'III'][idx] || 'I';
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `war-tech-node ${status}${selectedWarTechId === tid ? ' selected' : ''}`;
      const ico = isDone ? '✓' : status === 'locked' ? '🔒' : tier;
      const pct = isActive ? Math.max(4, Math.min(100, Math.round(((active.ticks_total - active.ticks_left) / Math.max(1, active.ticks_total)) * 100))) : 0;
      btn.innerHTML = `<span class="war-node-ico">${ico}</span><span><small>${escHtml(br.code)}-${tier}</small><b>${escHtml(techName(tech))}</b><em>${escHtml(formatEta(effResearchTicks(tech.research_ticks)))} · $${fmtNum(tech.cost.money)}</em></span>${isActive ? `<span class="war-node-prog"><i style="width:${pct}%"></i></span>` : ''}`;
      btn.onclick = () => { selectedWarTechId = tid; renderWarResearchModal(); };
      row.appendChild(btn);
    });
    tree.appendChild(row);
  });

  // Painel direito de detalhes
  const detail = $('warTechDetail');
  detail.replaceChildren();
  const tech = allTechs[selectedWarTechId];
  if (!tech) return;
  const isDone = researched.has(tech.id);
  const isActive = Boolean(active && active.tech_id === tech.id);
  const missingPre = (tech.prerequisites || []).filter(p => !researched.has(p));
  const affordable = canAffordCost(res, tech.cost);
  const preTxt = (tech.prerequisites || []).length
    ? tech.prerequisites.map(p => techName(allTechs[p] || { id: p, name: p })).join(', ')
    : t('noPrereq');

  const ringPct = isDone ? 100 : isActive
    ? Math.max(0, Math.min(100, Math.round(((active.ticks_total - active.ticks_left) / Math.max(1, active.ticks_total)) * 100)))
    : 0;
  const ringCirc = 2 * Math.PI * 38;
  const ringOffset = ringCirc * (1 - ringPct / 100);
  const ringMain = isDone ? '✓' : isActive ? formatEta(active.ticks_left) : 'R&D';
  const ringSub = isDone ? '100%' : isActive ? `${ringPct}%` : formatEta(effResearchTicks(tech.research_ticks));
  const gradStart = isDone ? '#22c55e' : '#0284c7';
  const gradEnd = isDone ? '#6ee7b7' : '#7dd3fc';

  const schem = document.createElement('div');
  schem.className = 'war-schematic';
  schem.innerHTML =
    `<div class="war-ring${isDone ? ' is-done' : ''}" id="warResRing">` +
      `<svg viewBox="0 0 96 96" aria-hidden="true">` +
        `<defs><linearGradient id="warResGrad" x1="0%" y1="0%" x2="100%" y2="100%"><stop offset="0%" stop-color="${gradStart}"/><stop offset="100%" stop-color="${gradEnd}"/></linearGradient></defs>` +
        `<circle cx="48" cy="48" r="45" fill="none" stroke="rgba(56,189,248,0.22)" stroke-width="1" stroke-dasharray="2 5"/>` +
        `<circle cx="48" cy="48" r="38" fill="none" stroke="rgba(148,163,184,0.14)" stroke-width="5"/>` +
        `<circle id="warResArc" class="war-ring-arc" cx="48" cy="48" r="38" fill="none" stroke="url(#warResGrad)" stroke-width="5" stroke-linecap="round" stroke-dasharray="${ringCirc.toFixed(2)}" stroke-dashoffset="${ringOffset.toFixed(2)}" transform="rotate(-90 48 48)"/>` +
      `</svg>` +
      `<div class="war-ring-center"><span class="war-ring-time" id="warResTime">${escHtml(ringMain)}</span><span class="war-ring-pct" id="warResPct">${escHtml(ringSub)}</span></div>` +
    `</div>`;
  const copy = document.createElement('div');
  copy.className = 'war-tech-copy';
  copy.innerHTML = `<small class="mono muted">${escHtml(tech.id.toUpperCase())}</small>` +
    `<h3>${escHtml(techName(tech))}</h3>` +
    `<p>${escHtml(techDesc(tech))}</p>` +
    `<div class="war-tech-kv"><span>${escHtml(t('money'))}/${escHtml(t('metal'))}/${escHtml(t('oil'))}</span><b>$${fmtNum(tech.cost.money)} / ${fmtNum(tech.cost.metal)} / ${fmtNum(tech.cost.oil)}</b></div>` +
    `<div class="war-tech-kv"><span>ETA</span><b>${escHtml(formatEta(effResearchTicks(tech.research_ticks)))}</b></div>` +
    `<div class="war-tech-kv"><span>${escHtml(t('prereq'))}</span><b>${escHtml(preTxt)}</b></div>`;

  const actWrap = document.createElement('div');
  actWrap.style.padding = '12px';
  const cmdBtn = document.createElement('button');
  cmdBtn.id = 'warResCmdBtn';
  cmdBtn.type = 'button';
  cmdBtn.className = 'primary';
  cmdBtn.style.width = '100%';
  cmdBtn.style.padding = '10px';
  cmdBtn.disabled = Boolean(isDone || isActive || active || missingPre.length || !affordable);
  if (isDone) cmdBtn.textContent = t('techCompleted');
  else if (isActive) cmdBtn.textContent = `${t('researching')} (${formatEta(active.ticks_left)})`;
  else if (missingPre.length) cmdBtn.textContent = t('techLocked');
  else if (active) cmdBtn.textContent = currentLang === 'en' ? 'Another research active' : 'Outra pesquisa ativa';
  else if (!affordable) cmdBtn.textContent = currentLang === 'en' ? 'Insufficient resources' : 'Recursos insuficientes';
  else cmdBtn.textContent = t('beginResearch');
  cmdBtn.onclick = () => {
    send({ type: 'StartResearch', tech_id: tech.id });
  };
  actWrap.appendChild(cmdBtn);
  detail.append(schem, copy, actWrap);
}

let lastWarDipSig = '';
function renderWarDiplomacyModal() {
  if (!state) return;
  const myId = me();
  const goal = state.victory_points_goal || 1;
  const myVp = state.players?.[myId]?.victory_points ?? 0;
  const alliesCount = (state.alliances || []).filter(([a, b]) => a === myId || b === myId).length;
  $('warDipVpStat').textContent = `${myVp}/${goal}`;
  $('warDipAlliesStat').textContent = String(alliesCount);

  const isAllied = id => state.alliances.some(([a, b]) => (a === myId && b === id) || (b === myId && a === id));
  const incoming = id => state.alliance_proposals.some(([a, b]) => a === id && b === myId);
  const outgoing = id => state.alliance_proposals.some(([a, b]) => a === myId && b === id);

  const query = ($('warDipSearch')?.value || '').trim().toLowerCase();
  const others = Object.values(state.players || {}).filter(p => p.id !== myId && (!query || p.name.toLowerCase().includes(query)));
  const rankDip = p => (isAllied(p.id) ? 0 : (incoming(p.id) || outgoing(p.id)) ? 1 : 2);
  others.sort((a, b) => rankDip(a) - rankDip(b) || (b.victory_points || 0) - (a.victory_points || 0) || a.id - b.id);

  if (selectedWarNationId == null || !others.some(p => p.id === selectedWarNationId)) {
    selectedWarNationId = others[0]?.id ?? null;
  }

  const dipSig = JSON.stringify([
    currentLang,
    query,
    warDipActiveTab,
    selectedWarNationId,
    state.alliances || [],
    state.alliance_proposals || [],
    others.map(p => [p.id, p.victory_points || 0]),
    (state.intel_reports || []).length,
  ]);
  if (dipSig === lastWarDipSig) return;
  lastWarDipSig = dipSig;

  const listEl = $('warDipList');
  listEl.replaceChildren();
  others.forEach(p => {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'war-nation-item' + (p.id === selectedWarNationId ? ' selected' : '');
    const fl = flagHtmlForPlayer(p.id, 'sm');
    const rel = isAllied(p.id) ? t('ally') : (incoming(p.id) || outgoing(p.id)) ? t('proposal') : t('war');
    btn.innerHTML = `${fl}<span style="flex:1;min-width:0"><b style="display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${escHtml(p.name)}</b><small class="mono muted">${escHtml(rel)}</small></span><span class="mono" style="color:var(--accent)">${p.victory_points || 0}</span>`;
    btn.onclick = () => { selectedWarNationId = p.id; renderWarDiplomacyModal(); };
    listEl.appendChild(btn);
  });

  // Centro: Visão Geral (VP Top 10) ou Inteligência
  const center = $('warDipCenter');
  center.replaceChildren();
  if (warDipActiveTab === 'overview') {
    const h = document.createElement('h3');
    h.textContent = t('hdrVpBoard');
    center.appendChild(h);
    const ranked = Object.values(state.players || {}).slice().sort((a, b) => (b.victory_points || 0) - (a.victory_points || 0) || a.id - b.id).slice(0, 12);
    ranked.forEach((p, idx) => {
      const row = document.createElement('div');
      row.className = 'vp-row' + (p.id === myId ? ' me' : '');
      const vp = p.victory_points || 0;
      const pct = Math.min(100, Math.round((vp / Math.max(1, goal)) * 100));
      row.innerHTML = `<span class="row"><span class="mono muted" style="min-width:20px">#${idx + 1}</span>${flagHtmlForPlayer(p.id, 'sm')}<span>${escHtml(p.name)}</span></span><span class="mono">${vp}/${goal} <span class="muted">(${pct}%)</span></span>`;
      center.appendChild(row);
    });
  } else {
    const h = document.createElement('h3');
    h.textContent = t('dipTabIntel');
    center.appendChild(h);
    const reports = (state.players?.[myId]?.intel_reports || []).slice().reverse().slice(0, 25);
    if (!reports.length) {
      const empty = document.createElement('div');
      empty.className = 'muted';
      empty.textContent = t('noEvents');
      center.appendChild(empty);
    } else {
      reports.forEach(r => {
        const card = document.createElement('div');
        const hostileEvent = r.category === 'Alerta de Ataque' || (r.category === 'Interceptação Aérea' && !r.success);
        card.className = 'ev-item ' + (hostileEvent ? 'attack' : 'intel');
        const txt = document.createElement('div');
        txt.innerHTML = `<div class="ev-meta">T:${r.tick} · ${escHtml(r.category)}</div><div>${escHtml(r.detail)}</div>`;
        card.appendChild(txt);
        if (r.province != null && centroids[r.province]) {
          const go = document.createElement('button');
          go.type = 'button';
          go.className = 'sm';
          go.textContent = t('btnGo');
          go.onclick = () => {
            closeModal('modalDiplomacy');
            selProv = r.province;
            if (mapReady) map.easeTo({ center: centroids[r.province], zoom: Math.max(map.getZoom(), 3.6), duration: 400 });
            render();
          };
          card.appendChild(go);
        }
        center.appendChild(card);
      });
    }
  }

  // Direita: Dossiê da nação selecionada
  const dossier = $('warDipDossier');
  dossier.replaceChildren();
  const targetPl = selectedWarNationId != null ? state.players?.[selectedWarNationId] : null;
  if (!targetPl) {
    dossier.innerHTML = `<div class="muted">${escHtml(t('noOtherPlayers'))}</div>`;
    return;
  }
  const targetProvs = Object.values(state.provinces || {}).filter(p => !p.is_sea && p.owner === targetPl.id);
  const relCls = isAllied(targetPl.id) ? 'ally' : (incoming(targetPl.id) || outgoing(targetPl.id)) ? 'prop' : 'war';
  const relTxt = isAllied(targetPl.id) ? t('ally') : (incoming(targetPl.id) || outgoing(targetPl.id)) ? t('proposal') : t('war');

  const top = document.createElement('div');
  top.className = 'row';
  top.style.gap = '10px';
  top.innerHTML = `${flagHtmlForPlayer(targetPl.id, 'md')}<div><div style="font:700 16px var(--font-display);text-transform:uppercase">${escHtml(targetPl.name)}</div><span class="pill ${relCls}">${escHtml(relTxt)}</span></div>`;
  dossier.appendChild(top);

  const stats = document.createElement('div');
  stats.innerHTML = `<div class="war-tech-kv"><span>VP</span><b>${targetPl.victory_points || 0} / ${goal}</b></div>` +
    `<div class="war-tech-kv"><span>${escHtml(t('tabProvince'))}</span><b>${targetProvs.length}</b></div>`;
  dossier.appendChild(stats);

  const actCol = document.createElement('div');
  actCol.style.display = 'grid';
  actCol.style.gap = '6px';
  const addAct = (label, cls, fn) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = cls;
    b.textContent = label;
    b.onclick = fn;
    actCol.appendChild(b);
  };
  if (isAllied(targetPl.id)) {
    addAct(t('btnBreak'), 'danger', () => send({ type: 'BreakAlliance', target: targetPl.id }));
  } else if (incoming(targetPl.id)) {
    addAct(t('btnAccept'), 'primary', () => send({ type: 'AcceptAlliance', from: targetPl.id }));
  } else if (outgoing(targetPl.id)) {
    addAct(t('btnCancel'), '', () => send({ type: 'BreakAlliance', target: targetPl.id }));
  } else {
    addAct(t('btnPropose'), 'primary', () => send({ type: 'ProposeAlliance', target: targetPl.id }));
  }
  const spyTargetProv = targetProvs.find(p => p.is_key_province)?.id ?? targetProvs[0]?.id ?? null;
  if (spyTargetProv != null && !isAllied(targetPl.id)) {
    addAct(t('btnSpyIntel'), '', () => send({ type: 'DeploySpy', target_province: spyTargetProv, mission: 'Intel' }));
    addAct(t('btnSpySabotage'), 'danger', () => send({ type: 'DeploySpy', target_province: spyTargetProv, mission: 'Sabotage' }));
  }
  dossier.appendChild(actCol);
}

// Bindings dos botões War Room
$('btnOpenResModal')?.addEventListener('click', () => { openModal('modalResearch'); renderWarResearchModal(); });
$('btnOpenDipModal')?.addEventListener('click', () => { openModal('modalDiplomacy'); renderWarDiplomacyModal(); });
$('warDipSearch')?.addEventListener('input', () => renderWarDiplomacyModal());
document.querySelectorAll('#warDipTabs .war-dip-tab').forEach(btn => {
  btn.onclick = () => {
    warDipActiveTab = btn.dataset.dipTab;
    document.querySelectorAll('#warDipTabs .war-dip-tab').forEach(b => b.classList.toggle('active', b === btn));
    renderWarDiplomacyModal();
  };
});
document.querySelectorAll('#warLayerBtns button').forEach(btn => {
  btn.onclick = () => {
    mapLayerMode = btn.dataset.layer || 'political';
    document.querySelectorAll('#warLayerBtns button').forEach(b => b.classList.toggle('active', b === btn));
    appliedVisual.clear();
    render();
  };
});
$('tick')?.addEventListener('click', openTurnDrawer);
$('btnOpenVictory')?.addEventListener('click', () => { openModal('modalVictory'); renderVictoryModal(); });
$('btnVicNewMatch')?.addEventListener('click', () => { closeModal('modalVictory'); openModal('modalNewMatch'); });
document.querySelectorAll('#vicTabs button').forEach(btn => {
  btn.onclick = () => { vicTab = btn.dataset.vicTab; renderVictoryModal(); };
});
document.querySelectorAll('#tdFilters button').forEach(btn => {
  btn.onclick = () => {
    tdFilter = btn.dataset.tdFilter;
    tdOpenIdx = -1;
    document.querySelectorAll('#tdFilters button').forEach(b => b.classList.toggle('active', b === btn));
    renderTurnDrawer();
  };
});
$('btnTdAck')?.addEventListener('click', () => {
  unreadEvents = 0;
  updateEventBadges();
  lastAlertsSig = '';
  closeModal('modalTurnLog');
  render();
});
function focusArmyTab() {
  if (selArmy != null && activeTab !== 'army') setActiveTab('army', false);
}
function splitSelectedArmy() {
  if (selArmy == null || !state?.armies?.[selArmy]) return;
  if (!checkedUnits.size) {
    setActiveTab('army', true);
    showShortcutFeedback(t('splitPick'));
    return;
  }
  focusArmyTab();
  $('btnSplitArmy')?.click();
}
$('waSplit')?.addEventListener('click', splitSelectedArmy);
$('waPosture')?.addEventListener('click', () => { focusArmyTab(); $('btnFortify')?.click(); });
// Oculta o tooltip de ordem/rota quando o cursor entra no painel lateral
$('sideDrawer')?.addEventListener('mouseenter', () => {
  if (typeof clearOrderPreview === 'function') clearOrderPreview();
  const tip = $('orderPreviewTip');
  if (tip) tip.style.display = 'none';
});
// S2: ações do dossiê de província
$('pdActions')?.addEventListener('click', ev => {
  const b = ev.target.closest('button[data-pd-act]');
  if (b && !b.disabled) onProvPanelAction(b.dataset.pdAct);
});
$('pdBldgs')?.addEventListener('click', ev => {
  const b = ev.target.closest('button[data-pd-bldg]');
  if (!b) return;
  const kind = b.dataset.pdBldg;
  selBldgKind = selBldgKind === kind ? null : kind;
  renderProvPanel();
});
$('pdBldgClose')?.addEventListener('click', () => {
  selBldgKind = null;
  renderProvPanel();
});
// S1: sala de operações
$('btnLobby')?.addEventListener('click', openLobby);
$('btnLobbyRefresh')?.addEventListener('click', async () => { await refreshMatches(); renderLobby(); });
$('btnLobbyNew')?.addEventListener('click', () => { $('newMatchMsg').textContent = ''; openModal('modalNewMatch'); });
$('lobbyRoomList')?.addEventListener('click', ev => {
  const b = ev.target.closest('button[data-room]');
  if (!b) return;
  lobbySel = b.dataset.room;
  lobbySlot = null;
  renderLobby();
});
$('lobbySlotGrid')?.addEventListener('click', ev => {
  const b = ev.target.closest('button[data-slot]');
  if (!b || b.disabled) return;
  lobbySlot = Number(b.dataset.slot);
  renderLobby();
});
$('lobbySlotSearch')?.addEventListener('input', () => renderLobby());
$('lobbyBrief')?.addEventListener('click', ev => {
  if (ev.target.closest('#btnLobbyJoin:not(:disabled)')) lobbyJoin();
});
// S4: ordem de batalha
$('btnOpenOob')?.addEventListener('click', openOob);
document.querySelectorAll('#oobFilters button').forEach(btn => {
  btn.onclick = () => {
    oobFilter = btn.dataset.oobFilter;
    document.querySelectorAll('#oobFilters button').forEach(b => b.classList.toggle('active', b === btn));
    renderOob();
  };
});
$('oobRows')?.addEventListener('click', ev => {
  const b = ev.target.closest('button[data-oob-army]');
  if (!b) return;
  const army = state?.armies?.[Number(b.dataset.oobArmy)];
  if (!army) return;
  closeModal('modalOob');
  onArmyClick(army.id);
  if (mapReady && centroids[army.location]) map.easeTo({ center: centroids[army.location], zoom: Math.max(map.getZoom(), 3.4), duration: 400 });
});
// S5/S3/S7/S6: filas, comunicações, comandante e velocidade
$('btnOpenQueue')?.addEventListener('click', openQueue);
document.querySelectorAll('#queueFilters button').forEach(btn => {
  btn.onclick = () => {
    queueFilter = btn.dataset.qFilter;
    document.querySelectorAll('#queueFilters button').forEach(b => b.classList.toggle('active', b === btn));
    renderQueue();
  };
});
$('queueRows')?.addEventListener('click', ev => {
  const b = ev.target.closest('button[data-q-prov]');
  if (!b) return;
  const pid = Number(b.dataset.qProv);
  if (!state?.provinces?.[pid]) return;
  closeModal('modalQueue');
  selArmy = null;
  selProv = pid;
  selCountryIso = provMeta[pid]?.country || null;
  if (mapReady && centroids[pid]) map.easeTo({ center: centroids[pid], zoom: Math.max(map.getZoom(), 3.4), duration: 400 });
  render();
});
$('btnOpenComms')?.addEventListener('click', openComms);
document.querySelectorAll('#commsFilters button').forEach(btn => {
  btn.onclick = () => {
    commsFilter = btn.dataset.commsFilter;
    document.querySelectorAll('#commsFilters button').forEach(b => b.classList.toggle('active', b === btn));
    if (commsFilter !== 'all') $('commsChan').value = commsFilter;
    renderComms();
  };
});
$('commsForm')?.addEventListener('submit', ev => {
  ev.preventDefault();
  const txt = $('commsInput').value.trim();
  if (!txt) return;
  send({ type: 'Chat', channel: $('commsChan').value, text: txt });
  $('commsInput').value = '';
});
document.querySelectorAll('#cmdTabs button').forEach(btn => {
  btn.onclick = () => { cmdTab = btn.dataset.cmdTab; renderCommander(); };
});
$('speedCtl')?.addEventListener('click', ev => {
  const b = ev.target.closest('button[data-speed]');
  if (b && !b.disabled) requestSpeed(b.dataset.speed);
});
['resOilPill', 'resFuelGroundPill', 'resFuelAirPill'].forEach(pid => {
  $(pid)?.addEventListener('click', ev => {
    ev.stopPropagation();
    const pop = $('refiningPopover');
    if (!pop) return;
    const willOpen = !pop.classList.contains('open');
    pop.classList.toggle('open', willOpen);
    if (willOpen) {
      const rect = $(pid).getBoundingClientRect();
      pop.style.left = `${Math.max(12, Math.min(window.innerWidth - 352, rect.left))}px`;
      renderRefiningPopover();
    }
  });
});
$('btnCloseRefining')?.addEventListener('click', () => $('refiningPopover')?.classList.remove('open'));
$('chkRefGround')?.addEventListener('change', () => sendRefiningSettings(true));
$('chkRefAviation')?.addEventListener('change', () => sendRefiningSettings(true));
$('chkRefByproducts')?.addEventListener('change', () => sendRefiningSettings(true));
['rngRefGround', 'rngRefAviation', 'rngRefByproducts'].forEach(rid => {
  const el = $(rid);
  if (!el) return;
  el.addEventListener('pointerdown', () => { refiningDragging = true; });
  el.addEventListener('input', () => {
    refiningDragging = true;
    const val = Number(el.value || 0);
    const outId = rid.replace('rng', 'out');
    const chkId = rid.replace('rng', 'chk');
    if ($(outId)) $(outId).textContent = `${val}%`;
    if ($(chkId) && !$(chkId).disabled) $(chkId).checked = val > 0;
    syncRangeFill(el, val);
  });
  el.addEventListener('change', () => {
    refiningDragging = false;
    sendRefiningSettings(false);
  });
});
window.addEventListener('pointerup', () => { refiningDragging = false; });
$('btnOpenRefiningTech')?.addEventListener('click', () => {
  $('refiningPopover')?.classList.remove('open');
  openModal('modalResearch');
});
document.addEventListener('click', ev => {
  const pop = $('refiningPopover');
  if (pop?.classList.contains('open') && !pop.contains(ev.target)) {
    pop.classList.remove('open');
  }
});
// Clique fora do modal fecha os modais War Room
['modalResearch', 'modalDiplomacy', 'modalNewMatch', 'modalTurnLog', 'modalVictory', 'modalLobby', 'modalOob', 'modalQueue', 'modalComms', 'modalCommander'].forEach(mid => {
  $(mid)?.addEventListener('mousedown', ev => { if (ev.target === $(mid)) closeModal(mid); });
});
// Bindings da barra inferior de ações
$('waMove')?.addEventListener('click', () => {
  if (selArmy == null) return;
  focusArmyTab();
  orderMode = orderMode === 'move' ? 'idle' : 'move';
  routeWaypoints = [];
  if (orderMode === 'move') showShortcutFeedback(t('actMove'));
  else { clearOrderPreview(); clearRouteStopPreview(); }
  render();
});
$('waAttack')?.addEventListener('click', () => { focusArmyTab(); $('btnAttackMode')?.click(); });
$('waRoute')?.addEventListener('click', () => { focusArmyTab(); $('btnRouteMode')?.click(); });
$('waFortify')?.addEventListener('click', () => { focusArmyTab(); $('btnFortify')?.click(); });
$('waPause')?.addEventListener('click', () => { focusArmyTab(); $('btnPauseArmy')?.click(); });
$('waStop')?.addEventListener('click', () => { focusArmyTab(); $('btnCancelMove')?.click(); });
$('waRetreat')?.addEventListener('click', () => { focusArmyTab(); $('btnRetreat')?.click(); });

let hudHidden = false;
function setHudHidden(hidden) {
  hudHidden = Boolean(hidden);
  document.body.classList.toggle('hud-hidden', hudHidden);
  const btn = $('btnToggleHud');
  if (btn) {
    btn.classList.toggle('active', hudHidden);
    btn.setAttribute('aria-pressed', String(hudHidden));
    btn.title = hudHidden ? 'Mostrar janelas [F2]' : 'Esconder janelas [F2]';
  }
  if (hudHidden) $('refiningPopover')?.classList.remove('open');
  if (mapReady && map) setTimeout(() => map.resize(), 40);
}
$('btnToggleHud')?.addEventListener('click', () => setHudHidden(!hudHidden));
$('btnRestoreHud')?.addEventListener('click', () => setHudHidden(false));
$('btnMinLayers')?.addEventListener('click', () => {
  const pnl = $('warLayersPanel');
  if (!pnl) return;
  const col = pnl.classList.toggle('collapsed');
  const b = $('btnMinLayers');
  if (b) b.textContent = col ? '+' : '−';
});
$('btnCloseProvPanel')?.addEventListener('click', () => {
  selProv = null;
  selBldgKind = null;
  render();
});
$('btnCloseUnitPanel')?.addEventListener('click', () => {
  selArmy = null;
  orderMode = 'idle';
  routeWaypoints = [];
  clearOrderPreview();
  render();
});

window.addEventListener('keydown', ev => {
  if (ev.key === 'Escape') {
    const openModals = document.querySelectorAll('.modal-bg.open');
    if (openModals.length) {
      openModals.forEach(m => m.classList.remove('open'));
      return;
    }
    if (mobileDrawerOpen) {
      closeMobileDrawer();
      return;
    }
    if (selArmy != null || orderMode !== 'move' || missileFromProv != null) {
      selArmy = null;
      orderMode = 'idle';
      missileFromProv = null;
      routeWaypoints = [];
      render();
    }
    return;
  }
  if (ev.metaKey || ev.ctrlKey || ev.altKey) return;
  if (document.querySelector('.modal-bg.open')) return;
  const tag = ev.target?.tagName;
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || ev.target?.isContentEditable) return;
  if (ev.key === 'F2') {
    ev.preventDefault();
    setHudHidden(!hudHidden);
    return;
  }
  // Atalhos de desenvolvimento para velocidades de teste (100x / 1000x)
  if (ev.key === 'F8' || (ev.shiftKey && ev.code === 'Digit8')) {
    ev.preventDefault();
    requestSpeed(100);
    showShortcutFeedback('DEV 100x [F8]');
    return;
  }
  if (ev.key === 'F9' || (ev.shiftKey && ev.code === 'Digit9')) {
    ev.preventDefault();
    requestSpeed(1000);
    showShortcutFeedback('DEV 1000x [F9]');
    return;
  }
  if (ev.key.toLowerCase() === 'o') { openOob(); return; }
  if (selArmy == null || !state?.armies?.[selArmy] || state.armies[selArmy].owner !== me()) return;

  const k = ev.key.toLowerCase();
  if (k === 'm') { orderMode = orderMode === 'move' ? 'idle' : 'move'; routeWaypoints = []; if (orderMode === 'move') showShortcutFeedback(`${t('actMove')} [M]`); else clearOrderPreview(); render(); }
  else if (k === 'a') { $('btnAttackMode')?.click(); showShortcutFeedback(`${t('btnAttack')} [A]`); }
  else if (k === 'r') { $('btnRouteMode')?.click(); showShortcutFeedback(`${t('btnRoute')} [R]`); }
  else if (k === 'h') { $('btnFortify')?.click(); showShortcutFeedback(`${t('btnFortify')} [H]`); }
  else if (k === 'p') { $('btnPauseArmy')?.click(); showShortcutFeedback(`${t('btnPause')} [P]`); }
  else if (k === 'x') { $('btnCancelMove')?.click(); showShortcutFeedback(`${t('btnStop')} [X]`); }
  else if (k === 'b') { $('btnRetreat')?.click(); showShortcutFeedback(`${t('btnRetreat')} [B]`); }
  else if (k === 's') { splitSelectedArmy(); }
});

init();

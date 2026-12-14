async function refreshMatches() {
  try {
    matchesList = await api('/api/matches');
  } catch (e) {
    logMsg('Erro ao listar salas: ' + e.message, true);
    return;
  }
  const ms = $('matchSelect');
  ms.replaceChildren();
  matchesList.forEach(m => {
    const o = document.createElement('option');
    o.value = m.id;
    const spd = m.speed || Math.max(1, Math.round(1000 / (m.tick_ms || 1000)));
    const nPlayers = (m.players || []).length;
    const botTag = m.bots_count ? ` · ${m.bots_count} bots` : '';
    const scTag = nPlayers > 2 ? ` · ${nPlayers}N` : '';
    o.textContent = `${m.name} (${spd}x${scTag}${botTag} · T:${m.tick})${m.finished ? ' ' + t('matchFinishedTag') : ''}`;
    ms.appendChild(o);
  });
  if (matchesList.some(m => m.id === currentMatchId)) ms.value = currentMatchId;
  else if (matchesList.length) { currentMatchId = matchesList[0].id; ms.value = currentMatchId; }
  fillSlotSelect();
}

function fillSlotSelect() {
  const ss = $('slotSelect');
  ss.replaceChildren();
  const m = matchesList.find(x => x.id === $('matchSelect').value);
  if (!m) return;
  m.players.forEach(p => {
    const o = document.createElement('option');
    o.value = p.id;
    let tag = ' ' + t('slotFree');
    if (p.is_boss) {
      tag = ' [' + t('lobbyBossTag') + ']';
    } else if (p.claimed) {
      tag = p.auto_bot
        ? (p.account ? ` [${p.account} · Auto-Bot]` : ' ' + t('slotAutoBot'))
        : (p.account ? ` [${p.account}]` : ' ' + t('slotClaimed'));
    } else if (p.is_bot) {
      tag = ' ' + t('slotBot');
    }
    const vpTxt = p.victory_points != null ? ` (${p.victory_points} VP)` : '';
    o.textContent = p.name + vpTxt + tag;
    ss.appendChild(o);
  });
}

function savedMatchSession(mid) {
  try {
    const all = JSON.parse(localStorage.getItem('gw_saved_sessions') || '{}');
    return all && typeof all === 'object' ? all[mid] || null : null;
  } catch { return null; }
}
function saveMatchSession(mid, token, playerId) {
  if (!mid || !token) return;
  try {
    const all = JSON.parse(localStorage.getItem('gw_saved_sessions') || '{}');
    all[mid] = { token, playerId };
    localStorage.setItem('gw_saved_sessions', JSON.stringify(all));
  } catch {}
}

async function joinSelectedMatch() {
  const mid = $('matchSelect').value;
  const pid = Number($('slotSelect').value) || null;
  const saved = savedMatchSession(mid);
  const resumeToken = (mid === currentMatchId && matchToken) ? matchToken : (saved?.token || null);
  try {
    const res = await api(`/api/matches/${encodeURIComponent(mid)}/join`, {
      method: 'POST',
      body: JSON.stringify({
        player_id: pid,
        token: resumeToken,
      }),
    });
    currentMatchId = res.match_id;
    matchToken = res.token;
    sessionStorage.setItem('gw_match', currentMatchId);
    sessionStorage.setItem('gw_token', matchToken);
    saveMatchSession(currentMatchId, matchToken, res.player_id);
    selProv = null;
    selArmy = null;
    selCountryIso = null;
    orderMode = 'idle';
    missileFromProv = null;
    routeWaypoints = [];
    checkedUnits.clear();
    lastFilterProv = null;
    lastFilterSea = null;
    lastFilterCountry = null;
    lastDipSig = '';
    $('chatBox').replaceChildren();
    commsLog = [];
    commsUnread = 0;
    unifiedEvents = [];
    unreadEvents = 0;
    updateEventBadges();
    clearMissileSprites();
    armyMarkers.forEach(m => m.marker.remove());
    armyMarkers.clear();
    radarBlipMarkers.forEach(m => m.marker.remove());
    radarBlipMarkers.clear();
    armyMarkers.clear();
    logMsg(t('evConnected', { name: res.player_name, id: res.match_id }));
    hasCenteredOnMatch = false;
    lastAttackAlertTick = 0;
    seenIntelKeys.clear();
    prevResearchedSet = null;
    prevOwnedProvs = null;
    prevProductionKeys = null;
    prevConstructionKeys = null;
    connectWs();
    await refreshMatches();
  } catch (e) {
    logMsg(e.message, true);
  }
}

let wallClock = null;

function renderWallClock() {
  const display = $('matchWallClock');
  let label = '–';
  if (wallClock) {
    const sinceSync = wallClock.running && ws?.readyState === 1
      ? performance.now() - wallClock.receivedAt : 0;
    const seconds = Math.floor((wallClock.elapsed_ms + sinceSync) / 1000);
    label = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
      .map(value => String(value).padStart(2, '0')).join(':');
  }
  if (display.textContent !== label) display.textContent = label;
}

setInterval(renderWallClock, 250);

function connectWs() {
  wallClock = null;
  renderWallClock();
  if (wsReconnectTimer) { clearTimeout(wsReconnectTimer); wsReconnectTimer = null; }
  if (ws) {
    wsClosingIntentional = true;
    ws.onopen = ws.onclose = ws.onmessage = ws.onerror = null;
    try { ws.close(); } catch {}
    ws = null;
  }
  if (!currentMatchId || !matchToken) return;
  wsClosingIntentional = false;
  const proto = location.protocol === 'https:' ? 'wss://' : 'ws://';
  const url = `${proto}${location.host}/ws?match=${encodeURIComponent(currentMatchId)}&token=${encodeURIComponent(matchToken)}`;
  const sock = new WebSocket(url);
  ws = sock;
  sock.onopen = () => {
    if (ws !== sock) return;
    wsReconnectDelay = 1000;
    $('status').textContent = t('online');
    $('led').classList.add('on');
  };
  sock.onclose = ev => {
    if (ws !== sock) return;
    $('status').textContent = t('offline');
    $('led').classList.remove('on');
    if (!wsClosingIntentional && ev.code !== 1008 && currentMatchId && matchToken) {
      const delay = wsReconnectDelay;
      wsReconnectDelay = Math.min(15000, Math.round(wsReconnectDelay * 1.8));
      wsReconnectTimer = setTimeout(() => {
        wsReconnectTimer = null;
        if (ws === sock) connectWs();
      }, delay);
    }
  };
  sock.onmessage = e => {
    if (ws !== sock) return;
    let m;
    try { m = JSON.parse(e.data); } catch { return; }
    if (Number.isFinite(m.wall_clock?.elapsed_ms)) {
      wallClock = { ...m.wall_clock, receivedAt: performance.now() };
      renderWallClock();
    }
    if (m.type === 'Snapshot') {
      const hadState = Boolean(state);
      if (!hadState) visibleSalvoFlights.clear();
      state = m.state;
      state.armies ||= {};
      state.constructions ||= [];
      state.missiles ||= [];
      state.radar_contacts ||= [];
      if (m.tick_ms) matchTickMs = Math.max(1, Number(m.tick_ms));
      matchPaused = Boolean(m.paused);
      lastTickAt = performance.now();
      appliedVisual.clear();
      lastRosterSig = '';
      lastBldgSig = '';
      lastProdSig = '';
      lastTechSig = '';
      lastIntelSig = '';
      lastVpSig = '';
      lastDipSig = '';
      rebuildCountryOwners();
      const initReports = state?.players?.[state.viewer]?.intel_reports || [];
      initReports.forEach(r => {
        if (casualtyTitleKey(r.category)) return;
        seenIntelKeys.add(`${r.tick}|${r.category}|${r.province}|${r.detail}`);
        if (r.category === 'Alerta de Ataque' && r.tick > lastAttackAlertTick) lastAttackAlertTick = r.tick;
      });
      processCasualtyReports(initReports, hadState);
      if (!hasCenteredOnMatch && mapReady) {
        hasCenteredOnMatch = true;
        const myKeyProv = Object.values(state.provinces || {}).find(p => p.owner === state.viewer && p.is_key_province)
          || Object.values(state.provinces || {}).find(p => p.owner === state.viewer);
        if (myKeyProv) {
          if (selProv == null) {
            selProv = myKeyProv.id;
            selCountryIso = provMeta[myKeyProv.id]?.country || null;
          }
          if (centroids[myKeyProv.id]) {
            const isWorld = Object.keys(state.players || {}).length > 10;
            map.easeTo({ center: centroids[myKeyProv.id], zoom: isWorld ? 2.4 : 3.0, duration: 500 });
          }
        }
      }
      detectProgressEvents();
      render();
      renderLabels();
    } else if (m.type === 'Delta' && state) {
      const ownerChanged = applyDelta(m.delta);
      if (m.delta.my_intel_reports) processCasualtyReports(m.delta.my_intel_reports, true);
      lastTickAt = performance.now();
      detectProgressEvents();
      scheduleRender(ownerChanged);
    } else if (m.type === 'Chat') {
      addChat(m.message);
    } else if (m.type === 'Speed' && m.speed) {
      onSpeedChanged(m.speed);
    } else if (m.error) {
      const errorText = commandErrorText(m.error);
      logMsg(errorText, true);
      showShortcutFeedback(errorText);
      if ($('mapHud')) $('mapHud').textContent = errorText;
    } else if (m.ok) {
      logMsg(t('evOrderOk'));
    }
  };
}

let renderRafId = null;
let renderPendingOwnerChanged = false;
function scheduleRender(ownerChanged = false) {
  if (ownerChanged) renderPendingOwnerChanged = true;
  if (renderRafId != null) return;
  renderRafId = requestAnimationFrame(() => {
    renderRafId = null;
    const changed = renderPendingOwnerChanged;
    renderPendingOwnerChanged = false;
    render();
    if (changed) {
      rebuildCountryOwners();
      renderLabels();
    }
  });
}

function applyDelta(d) {
  let ownerChanged = false;
  state.tick = d.tick;
  if (d.finished !== undefined) state.finished = d.finished;
  if (d.winner !== undefined) state.winner = d.winner;
  const mePlayer = state.players[state.viewer];
  if (mePlayer) {
    if (d.my_resources) mePlayer.resources = d.my_resources;
    if (d.my_fuel_ground !== undefined) mePlayer.fuel_ground = d.my_fuel_ground;
    if (d.my_fuel_aviation !== undefined) mePlayer.fuel_aviation = d.my_fuel_aviation;
    if (d.my_ordnance !== undefined) mePlayer.ordnance = d.my_ordnance;
    if (d.my_refining !== undefined) mePlayer.refining = d.my_refining;
    if (d.my_refining_caps !== undefined) mePlayer.refining_caps = d.my_refining_caps;
    if (d.my_researched_techs !== undefined) mePlayer.researched_techs = d.my_researched_techs;
    if (d.my_active_research !== undefined) mePlayer.active_research = d.my_active_research;
    if (d.my_stability !== undefined) mePlayer.stability = d.my_stability;
    if (d.my_intel_reports !== undefined) mePlayer.intel_reports = d.my_intel_reports;
  }
  if (d.provinces_changed) {
    d.provinces_changed.forEach(p => {
      if (state.provinces[p.id]?.owner !== p.owner) ownerChanged = true;
      state.provinces[p.id] = p;
    });
  }
  if (d.units_removed) d.units_removed.forEach(uid => { delete state.units[uid]; checkedUnits.delete(uid); });
  if (d.units_upsert) d.units_upsert.forEach(u => { state.units[u.id] = u; });
  if (d.unit_definitions !== undefined) state.unit_definitions = d.unit_definitions;
  state.armies ||= {};
  if (d.armies_removed) d.armies_removed.forEach(aid => { delete state.armies[aid]; if (selArmy === aid) { selArmy = null; orderMode = 'idle'; routeWaypoints = []; } });
  if (d.armies_upsert) d.armies_upsert.forEach(a => { state.armies[a.id] = a; });
  if (d.production !== undefined) state.production = d.production;
  if (d.constructions !== undefined) state.constructions = d.constructions;
  if (d.missiles !== undefined) state.missiles = d.missiles;
  if (d.salvos !== undefined) state.salvos = d.salvos;
  if (d.radar_contacts !== undefined) state.radar_contacts = d.radar_contacts;
  if (d.alliances !== undefined) state.alliances = d.alliances;
  if (d.alliance_proposals !== undefined) state.alliance_proposals = d.alliance_proposals;
  if (d.player_vps) {
    Object.entries(d.player_vps).forEach(([pid, vp]) => {
      if (state.players[pid]) state.players[pid].victory_points = vp;
    });
  }
  return ownerChanged;
}

function send(cmd) {
  if (!ws || ws.readyState !== 1) { logMsg(t('evJoinFirst'), true); return; }
  ws.send(JSON.stringify(cmd));
}

function myResearchedSet() {
  const arr = state?.players?.[me()]?.researched_techs || [];
  return new Set(arr);
}

function renderProductionButtons() {
  const grid = $('prodGrid');
  const prov = selProv != null ? state?.provinces?.[selProv] : null;
  const isOwnProv = Boolean(prov && prov.owner === me());
  const techs = myResearchedSet();
  const provBldgs = prov?.buildings || {};
  const sig = JSON.stringify([
    currentLang,
    selProv,
    isOwnProv,
    Array.from(techs).sort(),
    Object.keys(provBldgs).filter(k => provBldgs[k]?.hp > 0).sort(),
    Object.keys(state?.config?.unit_definitions || {}).sort(),
  ]);
  if (sig === lastProdSig) return;
  lastProdSig = sig;
  grid.replaceChildren();

  const definitions = Object.values(state?.config?.unit_definitions || {}).filter(def => def.id !== transportShipId());
  definitions.forEach(({ kind, id, name, stats: st }) => {
    if (!st) return;
    const costTxt = `$${fmtNum(st.cost.money)} M${fmtNum(st.cost.metal)} ${t('oilShort')}${fmtNum(st.cost.oil)}`;
    const missingTech = st.required_tech && !techs.has(st.required_tech);
    const missingBldg = st.required_building && !(provBldgs[st.required_building]?.hp > 0);
    let reqNote = '';
    if (missingTech) {
      const td = state?.config?.techs?.[st.required_tech];
      reqNote = `${t('reqLabel')}: ${techName(td || { id: st.required_tech, name: st.required_tech })}`;
    } else if (isOwnProv && missingBldg) {
      reqNote = `${t('reqLabel')}: ${bldgLabel(st.required_building)}`;
    }
    const uLbl = name;
    const btn = document.createElement('button');
    btn.className = 'prod-btn';
    btn.disabled = Boolean(!isOwnProv || missingTech || missingBldg);
    btn.title = reqNote || `${uLbl} (${formatEta(st.build_ticks)})`;
    btn.innerHTML = `<span class="sym-icon" style="color:#e2e8f0">${UNIT_SYMBOLS[kind]}</span><span><span class="u-name">${escHtml(uLbl)}</span><span class="cost">${escHtml(costTxt)}</span>${reqNote ? `<span class="b-req">${escHtml(reqNote)}</span>` : ''}</span>`;
    btn.onclick = () => {
      if (selProv == null) { logMsg(t('evSelectOwnProv'), true); return; }
      send({ type: 'ProduceUnit', province: selProv, definition_id: id });
    };
    grid.appendChild(btn);
  });
}

function renderBuildings() {
  const chipsEl = $('provBuildings');
  const grid = $('bldgGrid');
  const prov = selProv != null ? state?.provinces?.[selProv] : null;
  const isOwnProv = Boolean(prov && prov.owner === me());
  const techs = myResearchedSet();
  const queued = new Set(
    (state?.constructions || [])
      .filter(c => c.province === selProv)
      .map(c => c.kind)
  );
  const provBldgs = prov?.buildings || {};
  const sig = JSON.stringify([
    currentLang,
    selProv,
    isOwnProv,
    Array.from(techs).sort(),
    Array.from(queued).sort(),
    provBldgs,
  ]);
  if (sig === lastBldgSig) return;
  lastBldgSig = sig;

  $('provBldgTag').textContent = prov ? prov.name : '---';
  chipsEl.replaceChildren();
  const bKeys = Object.keys(provBldgs);
  if (!prov) {
    chipsEl.innerHTML = `<span class="muted">${t('selectProvinceShort')}</span>`;
  } else if (!bKeys.length) {
    chipsEl.innerHTML = `<span class="muted">${t('noBuildings')}</span>`;
  } else {
    bKeys.sort().forEach(k => {
      const b = provBldgs[k];
      const chip = document.createElement('span');
      chip.className = 'bldg-chip' + (b.hp < b.max_hp ? ' damaged' : '');
      chip.textContent = `${bldgLabel(k)} ${b.hp}/${b.max_hp}`;
      chipsEl.appendChild(chip);
    });
  }

  grid.replaceChildren();
  if (!isOwnProv) return;
  BUILDING_ORDER.forEach(kind => {
    const st = state?.config?.buildings?.[kind];
    if (!st) return;
    const existing = provBldgs[kind];
    const atFull = existing && existing.hp >= existing.max_hp;
    const inQueue = queued.has(kind);
    const missingTech = st.required_tech && !techs.has(st.required_tech);
    const missingCoast = kind === 'Port' && !prov.coastal;
    const btn = document.createElement('button');
    btn.className = 'bldg-btn';
    btn.disabled = Boolean(atFull || inQueue || missingTech || missingCoast);
    let sub = `$${fmtNum(st.cost.money)} M${fmtNum(st.cost.metal)} ${t('oilShort')}${fmtNum(st.cost.oil)} · ${formatEta(st.build_ticks)}`;
    let req = '';
    if (missingTech) req = `${t('reqLabel')}: ${techName(state?.config?.techs?.[st.required_tech] || { id: st.required_tech, name: st.required_tech })}`;
    else if (missingCoast) req = t('reqCoast');
    else if (inQueue) req = t('buildingInProgress');
    else if (atFull) req = t('installed');
    else if (existing && existing.hp < existing.max_hp) req = t('repairBldg');
    btn.innerHTML = `<span class="b-name">${escHtml(bldgLabel(kind))}</span><span class="b-meta">${escHtml(sub)}</span>${req ? `<span class="b-req">${escHtml(req)}</span>` : ''}`;
    if (kind === 'MunitionsPlant') btn.title = t('ordnanceStock', state.players?.[me()]?.ordnance || { bombs: 0, missiles: 0 });
    btn.onclick = () => send({ type: 'Construct', province: selProv, kind });
    grid.appendChild(btn);
  });
}

function casualtyTitleKey(category) {
  if (category === 'Baixa Inimiga') return 'enemyCasualty';
  if (category === 'Baixa Própria') return 'ownCasualty';
  return null;
}

function processCasualtyReports(reports, notify) {
  const groups = new Map();
  for (const report of reports) {
    if (!casualtyTitleKey(report.category)) continue;
    const key = `${report.tick}|${report.category}|${report.province}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(report);
  }
  for (const [key, group] of groups) {
    if (seenIntelKeys.has(key)) continue;
    seenIntelKeys.add(key);
    const { category, tick, province } = group[0];
    const title = t(casualtyTitleKey(category));
    const place = state?.provinces?.[province]?.name ?? `#${province}`;
    const detail = group.length > 1 ? `${group.length}× · ${place}` : place;
    if (notify) showGameToast({ type: 'casualty', title, message: detail, province });
    const targets = group.map(report => report.detail)
      .filter(text => text?.includes(' HP'));
    const text = targets.length ? [place, ...targets].join(' · ') : detail;
    pushEvent({ kind: 'intel', tick, category: title, text, province });
  }
}

function renderIntel() {
  const mePl = state?.players?.[me()];
  const stab = mePl?.stability ?? 100;
  const stEl = $('myStability');
  stEl.textContent = `${t('stabShort')} ${stab}%`;
  stEl.className = 'pill ' + (stab >= 70 ? 'ally' : stab >= 40 ? 'prop' : 'war');

  const prov = selProv != null ? state?.provinces?.[selProv] : null;
  const foreignLand = Boolean(prov && !prov.is_sea && prov.owner !== me());
  const spyCost = state?.config?.spy_cost;
  const spyTip = spyCost ? ` ($${fmtNum(spyCost.money)} ${t('oilShort')}${fmtNum(spyCost.oil)})` : '';
  $('btnSpyIntel').disabled = !foreignLand;
  $('btnSpyIntel').title = `${t('btnSpyIntel')}${spyTip}`;
  $('btnSpySabotage').disabled = !foreignLand;
  $('btnSpySabotage').title = `${t('btnSpySabotage')}${spyTip}`;

  const techs = myResearchedSet();
  const ordnance = state?.config?.ordnance;
  const research = ordnance?.missile_research ?? 'tactical_missiles';
  const stock = state?.players?.[me()]?.ordnance;
  const canLaunchMissile = Boolean(
    prov && !prov.is_sea && prov.owner === me() && techs.has(research) && (!ordnance || stock?.missiles > 0) &&
    ((prov.buildings?.Factory?.hp > 0) || (prov.buildings?.Airbase?.hp > 0))
  );
  $('btnMissileMode').disabled = !canLaunchMissile && orderMode !== 'missile';
  $('btnMissileMode').classList.toggle('active-mode', orderMode === 'missile');
  $('btnMissileMode').title = techs.has(research)
    ? (ordnance ? t('ordnanceStock', stock || { bombs: 0, missiles: 0 }) : t('btnMissile'))
    : `${t('reqLabel')}: ${techName(state?.config?.techs?.tactical_missiles || { id: 'tactical_missiles', name: 'Mísseis Táticos Guiados' })}`;

  const reports = mePl?.intel_reports || [];
  // E3/U1: Alerta visual imediato + envia novos relatórios para a Central de Eventos unificada
  reports.forEach(r => {
    if (casualtyTitleKey(r.category)) return;
    const key = `${r.tick}|${r.category}|${r.province}|${r.detail}`;
    if (!seenIntelKeys.has(key)) {
      seenIntelKeys.add(key);
      const isAtk = r.category === 'Alerta de Ataque';
      pushEvent({
        kind: isAtk ? 'attack' : 'intel',
        tick: r.tick,
        category: isAtk ? t('attackAlertTitle') : r.category,
        text: r.detail,
        province: r.province,
      });
    }
  });

  const latestAlert = reports.slice().reverse().find(r => r.category === 'Alerta de Ataque');
  if (latestAlert && latestAlert.tick > lastAttackAlertTick) {
    lastAttackAlertTick = latestAlert.tick;
    if (settings.attackToast) {
      const toast = $('attackToast');
      toast.textContent = `⚠ ${t('attackAlertTitle')} (T:${latestAlert.tick}): ${latestAlert.detail}`;
      toast.style.display = 'block';
      if (attackToastTimer) clearTimeout(attackToastTimer);
      attackToastTimer = setTimeout(() => { toast.style.display = 'none'; }, 6500);
    }
    if ((state?.tick ?? 0) - latestAlert.tick <= ALERT_SOUND_MAX_AGE_TICKS) playAlertTone('attack');
    if (browserAlertsEnabled && typeof Notification !== 'undefined' && Notification.permission === 'granted') {
      try { new Notification(`${t('brandTitle')} — ${t('attackAlertTitle')}`, { body: latestAlert.detail }); } catch {}
    }
  }
}

function renderVpBoard() {
  if (!state) return;
  const myId = me();
  const goal = state.victory_points_goal || 1;
  const myVp = state.players?.[myId]?.victory_points ?? 0;
  const vpEl = $('myVpBadge');
  vpEl.textContent = `VP ${myVp}/${goal}`;
  vpEl.title = `VP: ${myVp} / ${goal}`;

  const ranked = Object.values(state.players || {})
    .slice()
    .sort((a, b) => (b.victory_points || 0) - (a.victory_points || 0) || a.id - b.id);
  const top = ranked.slice(0, 5);
  if (myId != null && !top.some(p => p.id === myId) && state.players[myId]) {
    top.push(state.players[myId]);
  }
  const sig = JSON.stringify([goal, myId, top.map(p => [p.id, p.victory_points || 0])]);
  if (sig === lastVpSig) return;
  lastVpSig = sig;

  const board = $('vpBoard');
  board.replaceChildren();
  top.forEach(p => {
    const rankPos = ranked.findIndex(x => x.id === p.id) + 1;
    const row = document.createElement('div');
    row.className = 'vp-row' + (p.id === myId ? ' me' : '');
    const fac = factionOf(p.id);
    const vp = p.victory_points || 0;
    const pct = Math.min(100, Math.round((vp / Math.max(1, goal)) * 100));
    const fl = flagHtmlForPlayer(p.id, 'sm') || `<span style="display:inline-block;width:7px;height:7px;border-radius:2px;background:${fac ? fac.color : '#64748b'}"></span>`;
    row.innerHTML = `<span class="row"><span class="mono muted" style="min-width:16px">#${rankPos}</span>${fl}<span>${escHtml(p.name)}</span></span><span class="mono" style="color:#e2e8f0">${vp}/${goal} <span class="muted">(${pct}%)</span></span>`;
    board.appendChild(row);
  });
}

function canAffordCost(res, cost) {
  if (!res || !cost) return true;
  return (res.money || 0) >= (cost.money || 0) &&
    (res.metal || 0) >= (cost.metal || 0) &&
    (res.oil || 0) >= (cost.oil || 0);
}

function renderResearch() {
  const mePl = state?.players?.[me()];
  const researched = new Set(mePl?.researched_techs || []);
  const active = mePl?.active_research || null;
  const res = mePl?.resources || null;
  const pill = $('topResearchPill');
  if (pill) {
    if (active) {
      const td = state?.config?.techs?.[active.tech_id];
      const tn = techName(td || { id: active.tech_id, name: active.tech_id });
      const total = Math.max(1, active.ticks_total || td?.research_ticks || active.ticks_left || 1);
      const pct = Math.max(0, Math.min(100, Math.round(((total - active.ticks_left) / total) * 100)));
      const etaTxt = formatEta(active.ticks_left);
      $('topResName').textContent = tn;
      $('topResPct').textContent = `${pct}% · ${etaTxt}`;
      $('topResBar').style.width = `${pct}%`;
      pill.classList.add('active-mode');
      pill.title = `${t('researching')}: ${tn} (${etaTxt})`;
    } else {
      $('topResName').textContent = t('hudNoResearch');
      $('topResPct').textContent = t('hudTechsDone', { n: researched.size });
      $('topResBar').style.width = '0%';
      pill.classList.remove('active-mode');
      pill.title = t('hdrResearch');
    }
  }

  const statusEl = $('researchStatus');
  if (active) {
    const td = state?.config?.techs?.[active.tech_id];
    const tn = techName(td || { id: active.tech_id, name: active.tech_id });
    statusEl.textContent = t('researchInProgress', { name: tn, t: active.ticks_left, eta: formatEta(active.ticks_left) });
  } else {
    statusEl.textContent = t('researchSummary', { done: researched.size, total: Object.keys(state?.config?.techs || {}).length });
  }

  const techs = Object.values(state?.config?.techs || {}).sort((a, b) => (a.prerequisites.length - b.prerequisites.length) || a.id.localeCompare(b.id));
  const affordMask = techs.map(tech => canAffordCost(res, tech.cost) ? '1' : '0').join('');
  const sig = JSON.stringify([currentLang, Array.from(researched).sort(), active?.tech_id || null, matchTickMs, affordMask]);
  if (sig === lastTechSig) {
    // Atualiza apenas barra de progresso e ETA in-place sem recriar os botões (evita perder cliques em 10x)
    if (active) {
      const pct = Math.max(0, Math.min(100, Math.round(((active.ticks_total - active.ticks_left) / Math.max(1, active.ticks_total)) * 100)));
      const etaEl = $('techList')?.querySelector('[data-active-tech-eta]');
      if (etaEl) etaEl.textContent = formatEta(active.ticks_left);
      const fillEl = $('techList')?.querySelector('[data-active-tech-fill]');
      if (fillEl) fillEl.style.width = `${pct}%`;
    }
    return;
  }
  lastTechSig = sig;

  const listEl = $('techList');
  listEl.replaceChildren();
  techs.forEach(tech => {
    const isDone = researched.has(tech.id);
    const isActive = active && active.tech_id === tech.id;
    const missingPre = (tech.prerequisites || []).filter(p => !researched.has(p));
    const affordable = canAffordCost(res, tech.cost);
    const card = document.createElement('div');
    card.className = 'tech-card' + (isDone ? ' done' : isActive ? ' active' : '');

    let badge = '';
    if (isDone) badge = `<span class="pill ally">${t('done')}</span>`;
    else if (isActive) badge = `<span class="pill speed" data-active-tech-eta>${escHtml(formatEta(active.ticks_left))}</span>`;
    else if (missingPre.length) badge = `<span class="pill prop">${t('locked')}</span>`;

    const preTxt = (tech.prerequisites || []).length
      ? `${t('prereq')}: ${tech.prerequisites.map(p => techName(state?.config?.techs?.[p] || { id: p, name: p })).join(', ')}`
      : t('noPrereq');

    card.innerHTML = `<div class="t-title"><span>${escHtml(techName(tech))}</span>${badge}</div>` +
      `<div class="t-desc">${escHtml(techDesc(tech))}</div>` +
      `<div class="t-meta">$${fmtNum(tech.cost.money)} M${fmtNum(tech.cost.metal)} ${escHtml(t('oilShort'))}${fmtNum(tech.cost.oil)} · ${escHtml(formatEta(tech.research_ticks))}</div>` +
      `<div class="t-desc">${escHtml(preTxt)}</div>`;

    if (isActive) {
      const pct = Math.max(0, Math.min(100, Math.round(((active.ticks_total - active.ticks_left) / Math.max(1, active.ticks_total)) * 100)));
      const bar = document.createElement('div');
      bar.className = 'tech-prog';
      bar.innerHTML = `<div class="tech-prog-fill" data-active-tech-fill style="width:${pct}%"></div>`;
      card.appendChild(bar);
    } else if (!isDone) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'primary sm';
      if (missingPre.length) b.textContent = t('techLocked');
      else if (active) b.textContent = currentLang === 'en' ? 'Another research active' : 'Outra pesquisa ativa';
      else if (!affordable) b.textContent = currentLang === 'en' ? 'Insufficient resources' : 'Recursos insuficientes';
      else b.textContent = t('btnResearch');
      b.disabled = Boolean(active || missingPre.length || !affordable);
      b.onclick = () => send({ type: 'StartResearch', tech_id: tech.id });
      card.appendChild(b);
    }
    listEl.appendChild(card);
  });
}


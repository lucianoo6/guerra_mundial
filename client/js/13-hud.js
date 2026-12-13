// ---------- War Room Tactical HUD (Modais, Camadas, Alertas e Atalhos) ----------
function showShortcutFeedback(text) {
  const el = $('shortcutFeedback');
  if (!el) return;
  el.textContent = text;
  el.classList.add('show');
  if (shortcutToastTimer) clearTimeout(shortcutToastTimer);
  shortcutToastTimer = setTimeout(() => el.classList.remove('show'), 1350);
}

function syncWarHud() {
  if (!state) return;
  const myId = me();
  const curArmy = selArmy != null ? state.armies?.[selArmy] : null;
  const isOwnArmy = Boolean(curArmy && curArmy.owner === myId);
  const isMoving = Boolean(isOwnArmy && curArmy.movement?.path?.length);
  const curArmyUnits = isOwnArmy ? (curArmy.units || []).map(uid => state.units?.[uid]).filter(Boolean) : [];
  const isAircraftArmy = curArmyUnits.length > 0 && curArmyUnits.every(unit => unit.kind === 'Aircraft');

  $('waMove')?.classList.toggle('active-mode', isOwnArmy && orderMode === 'move');
  if ($('waMove')) $('waMove').disabled = !isOwnArmy;
  const attackButton = $('waAttack');
  if (attackButton) {
    const bombing = isAircraftArmy && Boolean(state.config?.ordnance);
    const label = t(bombing ? 'btnBombard' : 'btnAttack');
    attackButton.disabled = !isOwnArmy || armyUsesTransport(curArmy) || (bombing && !armyBombingRadiusKm(curArmy));
    attackButton.classList.toggle('active-mode', orderMode === 'attack');
    attackButton.querySelector('span').textContent = label;
    attackButton.title = label;
  }
  if ($('waRoute')) { $('waRoute').disabled = !isOwnArmy; $('waRoute').classList.toggle('active-mode', orderMode === 'route'); }
  if ($('waFortify')) { $('waFortify').disabled = !isOwnArmy; $('waFortify').classList.toggle('active-mode', Boolean(isOwnArmy && curArmy.stance === 'Fortified' && !isMoving)); }
  const airPatrolling = airMissionLoiters(curArmy?.air_mission) && !curArmy.air_mission.returning && !isMoving;
  const airActive = Boolean(curArmy?.air_mission);
  if ($('waPause')) { $('waPause').disabled = !isMoving && !airPatrolling; $('waPause').classList.toggle('active-mode', Boolean(curArmy?.paused || airPatrolling)); }
  if ($('waStop')) $('waStop').disabled = !isMoving && !airActive;
  if ($('waRetreat')) { $('waRetreat').disabled = !isOwnArmy || (isAircraftArmy && !airActive && !curArmy?.repeat_air_strike_target); $('waRetreat').classList.toggle('active-mode', orderMode === 'retreat'); }

  // Badge de propostas diplomáticas pendentes
  const pendingProps = (state.alliance_proposals || []).filter(([, to]) => to === myId).length;
  const dipBadge = $('warDipBadge');
  if (dipBadge) {
    dipBadge.textContent = String(pendingProps);
    dipBadge.classList.toggle('show', pendingProps > 0);
  }

  // Rótulo do botão de pesquisa no topo esquerdo
  const activeRes = state.players?.[myId]?.active_research;
  const resBtnLbl = $('warResBtnLabel');
  if (resBtnLbl) {
    if (activeRes) {
      const td = state.config?.techs?.[activeRes.tech_id];
      resBtnLbl.innerHTML = `${escHtml(techName(td || { id: activeRes.tech_id, name: activeRes.tech_id }))} <span class="eta-val">(${escHtml(formatEta(activeRes.ticks_left))})</span>`;
    } else {
      resBtnLbl.textContent = t('hdrResearch');
    }
  }

  if ($('waSplit')) $('waSplit').disabled = !(isOwnArmy && curArmyUnits.length > 1 && !isMoving);
  syncPosture(curArmy, isOwnArmy, isMoving);
  renderUnitPanel(curArmy);
  renderProvPanel();
  const oobBadge = $('oobBadge');
  if (oobBadge) oobBadge.textContent = String(myArmies().length);
  const qBadge = $('queueBadge');
  if (qBadge) {
    const nq = queueItems().filter(q => !q.hostile).length;
    qBadge.textContent = String(nq);
    qBadge.classList.toggle('show', nq > 0);
  }
  updateCommsBadge();
  const launchers = document.querySelector('.war-launchers');
  if (launchers) document.documentElement.style.setProperty('--launch-clear', `${launchers.offsetTop + launchers.offsetHeight + 12}px`);
  updateLobbyButton();
  drawMinimap();
  syncVictory();

  renderWarAlerts();
  if ($('modalResearch')?.classList.contains('open')) renderWarResearchModal();
  if ($('modalDiplomacy')?.classList.contains('open')) renderWarDiplomacyModal();
  if ($('modalTurnLog')?.classList.contains('open')) renderTurnDrawer();
  if ($('modalVictory')?.classList.contains('open')) renderVictoryModal();
  if ($('modalOob')?.classList.contains('open')) renderOob();
  if ($('modalQueue')?.classList.contains('open')) renderQueue();
}

// ---- Postura (barra de ações) ----
function syncPosture(army, isOwnArmy, isMoving) {
  const btn = $('waPosture');
  if (!btn) return;
  const fortified = Boolean(army && army.stance === 'Fortified' && !isMoving);
  const bonus = state.config?.fortify_defense_bonus ?? 3;
  if (!army) {
    $('waPostureName').textContent = '---';
    $('waPostureFx').textContent = '---';
  } else if (isMoving) {
    $('waPostureName').textContent = t('postureMarching');
    $('waPostureFx').textContent = t('postureMarchFx');
  } else if (fortified) {
    $('waPostureName').textContent = t('postureFortified');
    $('waPostureFx').textContent = t('postureFortFx', { n: bonus });
  } else {
    $('waPostureName').textContent = t('postureNormal');
    $('waPostureFx').textContent = t('postureNormalFx');
  }
  btn.disabled = !(isOwnArmy && !isMoving && !fortified);
}

// ---- Painel de unidade selecionada ----
const NATO_GLYPH = { Infantry: '✕', Mechanized: '⊠', Tank: '⬭', Artillery: '●', AntiAir: '⌒', Aircraft: '✈', Navy: '⚓' };
let upSpriteKey = '';
function renderUnitPanel(army) {
  const panel = $('unitPanel');
  if (!panel) return;
  const groupArmies = army
    ? selectedArmyIds().map(id => state.armies?.[id]).filter(Boolean)
    : [];
  const units = groupArmies.flatMap(group =>
    (group.units || []).map(uid => state.units?.[uid]).filter(Boolean)
  );
  const show = Boolean(army && units.length) && !isMobileViewport();
  panel.style.display = show ? 'grid' : 'none';
  document.body.classList.toggle('has-unit-panel', show);
  if (!show) return;

  const myId = me();
  const own = army.owner === myId;
  const hostile = !isAlliedOrSelf(army.owner);
  const counts = {};
  let hp = 0, hpMax = 0, atk = 0, def = 0, supplied = 0, minSpd = Infinity;
  units.forEach(u => {
    const st = state.config?.unit_definitions?.[state.unit_definitions?.[u.id]]?.stats ?? state.config?.units?.[u.kind] ?? {};
    counts[u.kind] = (counts[u.kind] || 0) + 1;
    hp += Math.max(0, u.hp || 0);
    hpMax += st.max_hp || 100;
    atk += st.attack || 0;
    def += st.defense || 0;
    if (u.supplied !== false) supplied++;
    const speedKmH = st.speed_km_per_hour || st.speed_km_per_tick;
    if (speedKmH) minSpd = Math.min(minSpd, speedKmH);
  });
  const mainKind = Object.entries(counts).sort((a, b) => b[1] - a[1])[0][0];
  const hpPct = Math.round((hp / Math.max(1, hpMax)) * 100);
  const supPct = Math.round((supplied / units.length) * 100);
  const moving = Boolean(army.movement?.path?.length);
  const owner = state.players?.[army.owner];

  const transporting = armyUsesTransport(army);
  const troop = armyTroopModel(army);
  const facColor = factionOf(army.owner)?.color || '#38bdf8';

  const isStealth = Boolean(troop?.stats?.stealth);
  const bossTag = currentMatchSummary()?.players?.some(player => player.id === army.owner && player.is_boss) ? ' · ' + t('lobbyBossTag') : '';
  $('upCount').textContent = t('upUnits', { n: units.length });
  $('upOwner').textContent = `${owner?.name || '?'}${bossTag} · ${own ? (troop?.name || unitLabel(mainKind)) : (hostile ? t('upHostile') : t('upAllied'))}${isStealth ? ' · FURTIVO' : ''}`;
  const extraArmies = groupArmies.length - 1;
  $('upName').textContent = `${t('upArmyName', { id: army.id })}${extraArmies > 0 ? ` +${extraArmies}` : ''}`;

  const upCanvas = $('upSprite');
  let spriteShown = false;
  if (troop && upCanvas) {
    const { key, entry } = requestTintedSprite(troop, 'leste', false, facColor);
    if (entry.status === 'ready' && entry.canvas) {
      if (upSpriteKey !== key) {
        upCanvas.width = entry.canvas.width;
        upCanvas.height = entry.canvas.height;
        const ctx = upCanvas.getContext('2d');
        ctx.clearRect(0, 0, upCanvas.width, upCanvas.height);
        ctx.drawImage(entry.canvas, 0, 0);
        upSpriteKey = key;
      }
      spriteShown = true;
    }
  }
  if (upCanvas) upCanvas.style.display = spriteShown ? 'block' : 'none';
  $('upSymbol').style.display = spriteShown ? 'none' : 'grid';
  $('upSymbolGlyph').textContent = NATO_GLYPH[mainKind] || '✕';
  $('upSymbol').classList.toggle('hostile', hostile);
  $('upBadge').classList.toggle('hostile', hostile);
  $('upBadge').querySelector('small').textContent = units.length >= 6 ? 'XX' : units.length >= 3 ? 'X' : 'III';

  const ready = $('upReady');
  let readyTxt = t('upReady'), readyCls = '';
  if (transporting) {
    const phase = { Embarking: 'transportEmbarking', TransportShip: 'transportAboard', Disembarking: 'transportDisembarking' };
    const remaining = (army.amphibious.total_ticks ?? 0) - (army.amphibious.progress_ticks ?? 0);
    readyTxt = t(phase[army.amphibious.state]);
    if (remaining > 0) readyTxt += ` · ${formatEta(remaining)}`;
    readyCls = 'warn';
  } else if (army.supplied === false) { readyTxt = t('upNoSupply'); readyCls = 'bad'; }
  else if (moving) { readyTxt = army.paused ? t('paused') : t('upMarching'); readyCls = 'warn'; }
  else if (army.stance === 'Fortified') readyTxt = t('upFortified');
  ready.textContent = readyTxt;
  ready.className = `up-ready ${readyCls}`;

  const setBar = (pctEl, barEl, pct) => {
    const cls = pct < 35 ? 'red' : pct < 70 ? 'amber' : '';
    pctEl.textContent = `${pct}%`;
    pctEl.className = cls;
    barEl.style.width = `${pct}%`;
    barEl.className = cls;
  };
  setBar($('upHpPct'), $('upHpBar'), hpPct);
  setBar($('upSupPct'), $('upSupBar'), supPct);

  const here = state.provinces?.[army.location]?.name || `#${army.location}`;
  if (moving) {
    const dest = state.provinces?.[army.movement.path[army.movement.path.length - 1]]?.name || '?';
    $('upLoc').textContent = t('upTo', { p: here, d: dest, e: formatEta(estimateArmyEtaTicks(army)) });
  } else {
    $('upLoc').textContent = t('upAt', { p: here });
  }
  $('upAtk').textContent = String(transporting ? 0 : atk);
  const shipStats = state.config?.unit_definitions?.[transportShipId()]?.stats ?? state.config?.units?.Navy;
  $('upDef').textContent = String(transporting ? (shipStats?.defense ?? 0) : def);
  $('upSpd').textContent = Number.isFinite(minSpd) ? String(minSpd) : '—';
  $('upHp').textContent = String(hp);
}

// ---- S2: Dossiê de província (província selecionada, nenhum exército) ----
let pdActionsSig = '';
let pdBldgsSig = '';
let pdBldgSpriteKey = '';
let selBldgKind = null;
function pdQueueItem(label, kind, ticksLeft, total) {
  const pct = total > 0 ? Math.round(((total - ticksLeft) / total) * 100) : 0;
  return `<div class="pd-q"><div><span>${escHtml(label)} · ${escHtml(kind)}</span><b>${escHtml(formatEta(ticksLeft))}</b></div><i><u style="width:${Math.max(0, Math.min(100, pct))}%"></u></i></div>`;
}
function pdActionsHtml(p, own) {
  const btn = (act, label, cls = '', disabled = false) =>
    `<button type="button" class="${cls}" data-pd-act="${act}"${disabled ? ' disabled' : ''}>${escHtml(label)}</button>`;
  const out = [];
  if (own) {
    out.push(btn('mobilize', t('pdMobilize'), 'primary'), btn('build', t('pdBuild')));
    out.push(btn('missile', t('pdMissile'), 'danger', Boolean($('btnMissileMode')?.disabled)));
  } else if (!p.is_sea) {
    out.push(btn('spy', t('pdSpy'), '', Boolean($('btnSpyIntel')?.disabled)));
    out.push(btn('sabotage', t('pdSabotage'), 'danger', Boolean($('btnSpySabotage')?.disabled)));
  }
  out.push(btn('center', t('pdCenter'), '', !centroids[selProv]));
  return out.join('');
}
function renderProvPanel() {
  const panel = $('provPanel');
  if (!panel) return;
  const p = selProv != null ? state.provinces?.[selProv] : null;
  const show = Boolean(p) && selArmy == null && !isMobileViewport();
  panel.style.display = show ? 'flex' : 'none';
  document.body.classList.toggle('has-prov-panel', show);
  if (!show) return;

  const myId = me();
  const own = p.owner === myId;
  const ownerName = p.owner ? state.players?.[p.owner]?.name : null;
  const ti = TERRAIN_INFO[p.terrain || 'Plains'] || TERRAIN_INFO.Plains;
  $('pdId').textContent = `#${selProv}`;
  $('pdFlag').innerHTML = p.owner ? flagHtmlForPlayer(p.owner, 'md') : '';
  $('pdOwner').textContent = p.is_sea ? t('seaZone') : ownerName ? t('pdOwnerOf', { n: ownerName }) : t('neutral');
  $('pdName').textContent = p.name || `#${selProv}`;
  $('pdKey').style.display = p.is_key_province ? 'inline-block' : 'none';
  $('pdKey').title = t('pdKeyProv');
  $('pdDef').textContent = String(ti.def);
  $('pdMov').textContent = String(ti.mov);
  $('pdMorale').textContent = p.morale != null ? `${p.morale}%` : '—';
  $('pdVp').textContent = String(p.victory_points || 0);
  $('pdTerrain').textContent = terrainLabel(p.terrain || 'Plains');
  $('pdIncome').textContent = p.income && !p.is_sea
    ? `$${fmtNum(p.income.money || 0)} · M${fmtNum(p.income.metal || 0)} · ${t('oilShort')}${fmtNum(p.income.oil || 0)}`
    : '—';
  const occ = p.occupation_ticks || 0;
  $('pdOccRow').style.display = occ > 0 ? 'flex' : 'none';
  $('pdOcc').textContent = t('pdOccTicks', { eta: formatEta(occ) });

  const bldgs = Object.values(p.buildings || {});
  const bldgSig = JSON.stringify([selProv, p.is_sea, p.buildings == null, selBldgKind, bldgs.map(b => [b.kind, b.hp, b.max_hp])]);
  if (bldgSig !== pdBldgsSig) {
    pdBldgsSig = bldgSig;
    $('pdBldgs').innerHTML = p.is_sea ? '' : p.buildings == null
      ? `<span class="pd-chip none">${escHtml(t('pdFogged'))}</span>`
      : bldgs.length
      ? bldgs.map(b => {
        const max = b.max_hp || state.config?.buildings?.[b.kind]?.max_hp || b.hp || 1;
        const propName = BUILDING_PROP[b.kind];
        const ico = propName ? `<img src="/assets/props/${propName}?v=${PROP_ASSET_VERSION}" alt="">` : '';
        const activeCls = selBldgKind === b.kind ? ' active' : '';
        return `<button type="button" class="pd-chip${b.hp < max ? ' damaged' : ''}${activeCls}" data-pd-bldg="${escHtml(b.kind)}">${ico}<span>${escHtml(bldgLabel(b.kind))} ${b.hp}/${max}</span></button>`;
      }).join('')
      : `<span class="pd-chip none">${escHtml(t('pdNoBldg'))}</span>`;
  }

  const selBldg = selBldgKind && p.buildings ? p.buildings[selBldgKind] : null;
  const bPreview = $('pdBldgPreview');
  if (bPreview) {
    if (selBldg && BUILDING_PROP[selBldg.kind]) {
      bPreview.style.display = 'grid';
      const maxHp = selBldg.max_hp || state.config?.buildings?.[selBldg.kind]?.max_hp || selBldg.hp || 1;
      const curHp = Math.max(0, selBldg.hp || 0);
      const hpPct = Math.round((curHp / Math.max(1, maxHp)) * 100);
      const destroyed = curHp <= 0;
      $('pdBldgName').textContent = bldgLabel(selBldg.kind);
      const stEl = $('pdBldgStatus');
      if (destroyed) { stEl.textContent = 'DESTRUÍDO'; stEl.className = 'pd-bldg-status bad'; }
      else if (curHp < maxHp) { stEl.textContent = 'DANIFICADO'; stEl.className = 'pd-bldg-status warn'; }
      else { stEl.textContent = 'OPERACIONAL'; stEl.className = 'pd-bldg-status'; }
      $('pdBldgHpTxt').textContent = `${curHp}/${maxHp}`;
      const bar = $('pdBldgHpBar');
      bar.style.width = `${hpPct}%`;
      bar.className = hpPct < 35 ? 'red' : hpPct < 70 ? 'amber' : '';

      const bColor = p.owner != null ? factionOf(p.owner)?.color : null;
      const propName = BUILDING_PROP[selBldg.kind];
      const entry = requestPropSprite(propName, bColor);
      const spKey = `${propName}|${bColor || 'none'}|${destroyed ? 1 : 0}`;
      const bCanvas = $('pdBldgSprite');
      if (entry.status === 'ready' && entry.canvas && bCanvas && pdBldgSpriteKey !== spKey) {
        bCanvas.width = entry.canvas.width;
        bCanvas.height = entry.canvas.height;
        const ctx = bCanvas.getContext('2d');
        ctx.clearRect(0, 0, bCanvas.width, bCanvas.height);
        ctx.filter = destroyed ? 'grayscale(1) brightness(0.65)' : 'none';
        ctx.drawImage(entry.canvas, 0, 0);
        ctx.filter = 'none';
        pdBldgSpriteKey = spKey;
      }
    } else {
      bPreview.style.display = 'none';
      if (selBldgKind && (!p.buildings || !p.buildings[selBldgKind])) selBldgKind = null;
    }
  }

  const q = [];
  (state.production || []).filter(o => o.province === selProv).forEach(o => {
    q.push(pdQueueItem(t('pdQueueUnit'), productionModelLabel(o), o.ticks_left, state.config?.unit_definitions?.[o.definition_id]?.stats?.build_ticks || state.config?.units?.[o.kind]?.build_ticks || o.ticks_left));
  });
  (state.constructions || []).filter(c => c.province === selProv).forEach(c => {
    q.push(pdQueueItem(t('pdQueueBldg'), bldgLabel(c.kind), c.ticks_left, state.config?.buildings?.[c.kind]?.build_ticks || c.ticks_left));
  });
  $('pdQueue').innerHTML = q.join('');

  const actions = pdActionsHtml(p, own);
  if (actions !== pdActionsSig) {
    $('pdActions').innerHTML = actions;
    pdActionsSig = actions;
  }
  document.documentElement.style.setProperty('--prov-panel-offset', `${panel.offsetHeight + 26}px`);
}
function onProvPanelAction(act) {
  if (selProv == null) return;
  if (act === 'mobilize' || act === 'build') {
    setActiveTab('province', true);
    $(act === 'mobilize' ? 'prodGrid' : 'bldgGrid')?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  } else if (act === 'missile') $('btnMissileMode')?.click();
  else if (act === 'spy') $('btnSpyIntel')?.click();
  else if (act === 'sabotage') $('btnSpySabotage')?.click();
  else if (act === 'center' && mapReady && centroids[selProv]) {
    map.easeTo({ center: centroids[selProv], zoom: Math.max(map.getZoom(), 3.4), duration: 400 });
  }
}

// ---- S1: Sala de operações (lobby) ----
let lobbySel = null, lobbySlot = null;
function lobbyScenarioName(sc) {
  const opt = Array.from($('newMatchScenario')?.options || []).find(o => o.value === sc);
  return opt ? opt.textContent.replace(/\s*\(.*\)\s*$/, '') : (sc || '—');
}
function lobbyIsMine(m, p) {
  if (!m || !p) return false;
  if (m.id === currentMatchId && matchToken && state && p.id === state.viewer) return true;
  const myAcc = accountProfile?.username;
  if (myAcc && p.claimed && p.account && p.account.toLowerCase() === myAcc.toLowerCase()) return true;
  const saved = savedMatchSession(m.id);
  if (saved && saved.playerId === p.id && p.claimed) return true;
  return false;
}
function lobbySlotState(m, p) {
  if (lobbyIsMine(m, p)) return { cls: 'free', tag: t('lobbyYouTag'), pick: true };
  if (p.is_boss) return { cls: 'bot', tag: t('lobbyBossTag'), pick: !p.claimed };
  if (!p.claimed) return p.is_bot ? { cls: 'bot', tag: t('lobbyBotTag'), pick: true } : { cls: 'free', tag: t('lobbyFreeTag'), pick: true };
  const tag = p.auto_bot ? t('lobbyAutoBotTag') : (p.account || t('lobbyTakenTag'));
  return { cls: 'taken', tag, pick: false };
}
function lobbyInitials(name) {
  const words = String(name || '?').replace(/[^\p{L}\p{N} ]/gu, '').split(/\s+/).filter(Boolean);
  const code = words.length > 1 ? words.slice(0, 3).map(w => w[0]).join('') : (words[0] || '?').slice(0, 3);
  return code.toUpperCase();
}
function lobbySlotFlagHtml(p, size = 'md') {
  if (!p) return '';
  const iso3 = p.home_province != null ? provMeta[p.home_province]?.country : null;
  return iso3 ? flagHtmlForIso3(iso3, size) : '';
}
function updateLobbyButton() {
  const lbl = $('lobbyBtnLabel');
  if (!lbl) return;
  const m = matchesList.find(x => x.id === currentMatchId);
  const nation = state?.players?.[state?.viewer]?.name;
  lbl.textContent = m && matchToken ? `${m.name}${nation ? ' · ' + nation : ''}` : t('lobbyNoMatch');
}
function renderLobby() {
  const rooms = matchesList || [];
  if (!rooms.some(m => m.id === lobbySel)) lobbySel = rooms.some(m => m.id === currentMatchId) ? currentMatchId : rooms[0]?.id ?? null;
  const open = rooms.filter(m => !m.finished);
  const free = open.reduce((n, m) => n + (m.players || []).filter(p => !p.claimed && !p.is_bot).length, 0);
  const bots = open.reduce((n, m) => n + (m.players || []).filter(p => !p.claimed && p.is_bot).length, 0);
  $('lobbyRoomsStat').textContent = String(rooms.length);
  $('lobbyFreeStat').textContent = String(free);
  $('lobbyStatusLine').textContent = t('lobbyStatus', { r: rooms.length, f: free, b: bots });

  $('lobbyRoomList').innerHTML = rooms.length ? rooms.map(m => {
    const spd = m.speed || Math.max(1, Math.round(1000 / (m.tick_ms || 1000)));
    const tags = [
      m.finished ? `<i class="tag done">${escHtml(t('lobbyDone'))}</i>` : `<i class="tag live">${escHtml(t('lobbyLive'))}</i>`,
      ((m.id === currentMatchId && matchToken) || (m.players || []).some(p => lobbyIsMine(m, p))) ? `<i class="tag me">${escHtml(t('lobbyMine'))}</i>` : '',
    ].join('');
    return `<button type="button" class="lobby-room${m.id === lobbySel ? ' selected' : ''}" data-room="${escHtml(m.id)}">
      <b>${escHtml(m.name)}</b><em>T:${m.tick}</em>
      <small>${escHtml(lobbyScenarioName(m.scenario))} · ${spd}x · ${(m.players || []).length}N${m.bots_count ? ` · ${m.bots_count} bots` : ''} ${tags}</small>
    </button>`;
  }).join('') : `<div class="lobby-empty">${escHtml(t('lobbyNoRooms'))}</div>`;

  const m = rooms.find(x => x.id === lobbySel) || null;
  renderLobbySlots(m);
  renderLobbyBrief(m);
}
function renderLobbySlots(m) {
  $('lobbySlotsHdr').textContent = m ? t('lobbySlotsHdr', { m: m.name }) : '---';
  const grid = $('lobbySlotGrid');
  if (!m) { grid.innerHTML = ''; lobbySlot = null; return; }
  const players = m.players || [];
  const valid = players.find(p => p.id === lobbySlot && lobbySlotState(m, p).pick);
  if (!valid) {
    const mine = players.find(p => lobbyIsMine(m, p));
    const pick = mine || players.find(p => !p.claimed && !p.is_bot) || players.find(p => !p.claimed);
    lobbySlot = pick ? pick.id : null;
  }
  const q = ($('lobbySlotSearch').value || '').trim().toLowerCase();
  const shown = players.filter(p => !q || String(p.name).toLowerCase().includes(q));
  grid.innerHTML = shown.length ? shown.map(p => {
    const st = lobbySlotState(m, p);
    const flag = lobbySlotFlagHtml(p, 'md');
    const badge = flag
      ? `<span class="code has-flag">${flag}</span>`
      : `<span class="code">${escHtml(lobbyInitials(p.name))}</span>`;
    return `<button type="button" class="lobby-slot ${st.cls}${p.id === lobbySlot ? ' selected' : ''}" data-slot="${p.id}"${st.pick ? '' : ' disabled'}>
      ${badge}
      <span><b>${escHtml(p.name)}</b><small>${escHtml(st.tag)}</small></span>
      <em>${p.victory_points ?? 0} VP</em>
    </button>`;
  }).join('') : `<div class="lobby-empty" style="grid-column:1/-1">${escHtml(t('lobbyNoSlots'))}</div>`;
}
function renderLobbyBrief(m) {
  const box = $('lobbyBrief');
  if (!m) { box.innerHTML = `<div class="lobby-empty">${escHtml(t('lobbyNoRooms'))}</div>`; return; }
  const spd = m.speed || Math.max(1, Math.round(1000 / (m.tick_ms || 1000)));
  const slot = (m.players || []).find(p => p.id === lobbySlot) || null;
  const mineSlot = (m.players || []).find(p => lobbyIsMine(m, p));
  const winner = m.winner != null ? (m.players || []).find(p => p.id === m.winner)?.name || `#${m.winner}` : null;
  const row = (k, v) => `<div><dt>${escHtml(k)}</dt><dd>${escHtml(String(v))}</dd></div>`;
  const rows = [
    row(t('lobbyScenario'), lobbyScenarioName(m.scenario)),
    row(t('lobbySpeed'), `${spd}x · ${m.tick_ms || 1000} ms`),
    row(t('lobbyTick'), m.tick),
    row(t('lobbyGoal'), m.victory_points_goal ? `${m.victory_points_goal} VP` : '—'),
    row(t('lobbyNations'), (m.players || []).length),
    row(t('lobbyBots'), m.bots_count || 0),
  ];
  if (mineSlot) {
    const mf = lobbySlotFlagHtml(mineSlot, 'sm');
    rows.push(`<div><dt>${escHtml(t('lobbyYourSlot'))}</dt><dd><span class="lobby-brief-nation">${mf}${escHtml(mineSlot.name)}</span></dd></div>`);
  }
  if (m.finished) rows.push(row(t('lobbyWinner'), winner || '—'));
  const pickable = slot && lobbySlotState(m, slot).pick;
  const label = !slot ? t('lobbyPickSlot') : !pickable ? t('lobbySlotTaken')
    : lobbyIsMine(m, slot) ? t('lobbyReconnect', { n: slot.name }) : t('lobbyJoin', { n: slot.name });
  box.innerHTML = `<div class="lobby-brief-hdr"><small>${escHtml(t('lobbyBriefKicker'))}</small><h3>${escHtml(m.name)}</h3></div>
    <dl>${rows.join('')}</dl>
    <button type="button" class="lobby-join" id="btnLobbyJoin"${pickable ? '' : ' disabled'}>${escHtml(label)}</button>`;
}
async function openLobby() {
  openModal('modalLobby');
  renderLobby();
  await refreshMatches();
  renderLobby();
}
async function lobbyJoin() {
  if (!lobbySel || lobbySlot == null) return;
  $('matchSelect').value = lobbySel;
  fillSlotSelect();
  $('slotSelect').value = String(lobbySlot);
  await joinSelectedMatch();
  if (currentMatchId === lobbySel && matchToken) closeModal('modalLobby');
  updateLobbyButton();
}


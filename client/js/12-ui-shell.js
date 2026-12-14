// ---------- Abas, Drawer Mobile, Idioma, Onboarding e Filtros ----------
document.querySelectorAll('#sideTabs .side-tab').forEach(btn => {
  btn.onclick = () => setActiveTab(btn.dataset.tab, true);
});
document.querySelectorAll('#mobileNav .mob-nav-btn').forEach(btn => {
  btn.onclick = () => {
    const target = btn.dataset.mobTab;
    if (target === 'map') closeMobileDrawer();
    else setActiveTab(target, true);
  };
});
$('btnCloseDrawer').onclick = closeMobileDrawer;
$('topResearchPill').onclick = () => {
  if (isMobileViewport()) setActiveTab('research', true);
  else { openModal('modalResearch'); renderWarResearchModal(); }
};
$('btnLegendToggle').onclick = () => $('terrainLegend').classList.toggle('mob-open');
$('langSelect').onchange = () => setLanguage($('langSelect').value);
$('dipSearch').oninput = () => { if (state) renderDiplomacy(); };
document.querySelectorAll('#eventFilters .event-filter').forEach(btn => {
  btn.onclick = () => {
    eventFilter = btn.dataset.filter;
    document.querySelectorAll('#eventFilters .event-filter').forEach(b => b.classList.toggle('active', b === btn));
    renderEventsFeed();
  };
});
$('onboardHdr').onclick = () => $('onboardingCard').classList.toggle('expanded');
$('btnDismissOnboard').onclick = (e) => {
  e.stopPropagation();
  onboardDismissed = true;
  localStorage.setItem('gw_onboard_dismissed', '1');
  updateOnboarding();
};
$('obStepProduce').onclick = () => {
  if (!state) return;
  const ownProv = Object.values(state.provinces || {}).find(p => p.owner === me() && p.buildings?.Barracks?.hp > 0)
    || Object.values(state.provinces || {}).find(p => p.owner === me());
  if (ownProv) {
    selArmy = null;
    selProv = ownProv.id;
    selCountryIso = provMeta[ownProv.id]?.country || null;
    if (mapReady && centroids[ownProv.id]) map.easeTo({ center: centroids[ownProv.id], zoom: Math.max(map.getZoom(), 3.2), duration: 400 });
  }
  setActiveTab('province', true);
  render();
};
$('obStepMove').onclick = () => {
  if (!state) return;
  const ownArmy = Object.values(state.armies || {}).find(a => a.owner === me());
  if (ownArmy) {
    selArmy = ownArmy.id;
    selProv = null;
    selCountryIso = null;
    orderMode = 'idle';
    if (mapReady && centroids[ownArmy.location]) map.easeTo({ center: centroids[ownArmy.location], zoom: Math.max(map.getZoom(), 3.4), duration: 400 });
  }
  setActiveTab('army', true);
  render();
};
$('obStepResearch').onclick = () => {
  setActiveTab('research', true);
};

$('matchSelect').onchange = fillSlotSelect;
$('btnJoin').onclick = joinSelectedMatch;
$('btnNewMatch').onclick = () => {
  $('newMatchMsg').textContent = '';
  openModal('modalNewMatch');
};
$('btnCreateMatchConfirm').onclick = async () => {
  const name = $('newMatchName').value.trim();
  const speed = Number($('newMatchSpeed').value) || 1;
  const scenario = $('newMatchScenario').value || 'south_america';
  const fill_bots = $('newMatchFillBots').checked;
  try {
    const m = await api('/api/matches', {
      method: 'POST',
      body: JSON.stringify({ name: name || null, speed, scenario, fill_bots }),
    });
    closeModal('modalNewMatch');
    await refreshMatches();
    $('matchSelect').value = m.id;
    fillSlotSelect();
    if ($('modalLobby')?.classList.contains('open')) { lobbySel = m.id; lobbySlot = null; renderLobby(); }
    logMsg(t('evRoomCreated', { name: m.name, spd: m.speed, n: m.players.length, bots: m.bots_count }));
  } catch (e) {
    $('newMatchMsg').textContent = e.message;
  }
};

async function setBrowserAlerts(on) {
  if (on) {
    if (typeof Notification === 'undefined') {
      logMsg(t('evAlertsUnsupported'), true);
      return;
    }
    const perm = Notification.permission === 'granted' ? 'granted' : await Notification.requestPermission();
    if (perm !== 'granted') {
      logMsg(t('evAlertsDenied'), true);
      browserAlertsEnabled = false;
    } else {
      browserAlertsEnabled = true;
      logMsg(t('evAlertsEnabled'));
    }
  } else {
    browserAlertsEnabled = false;
  }
  saveSettings({ browserAlerts: browserAlertsEnabled });
  $('btnNotifyToggle').textContent = browserAlertsEnabled ? t('alertsOn') : t('alertsOff');
  $('btnNotifyToggle').classList.toggle('active-mode', browserAlertsEnabled);
  renderSettings();
}
$('btnNotifyToggle').onclick = () => setBrowserAlerts(!browserAlertsEnabled);

// ---- S9: Configurações ----
let audioCtx = null;
function saveSettings(patchObj) {
  settings = Object.assign({}, settings, patchObj);
  try { localStorage.setItem('gw_settings', JSON.stringify(settings)); } catch (e) { logMsg(String(e.message || e), true); }
}
function playAlertTone(kind, force = false) {
  if ((!settings.sound && !force) || settings.volume <= 0) return;
  const Ctx = window.AudioContext || window.webkitAudioContext;
  if (!Ctx) return;
  try {
    audioCtx = audioCtx || new Ctx();
    if (audioCtx.state === 'suspended') audioCtx.resume();
    const now = audioCtx.currentTime;
    const gain = audioCtx.createGain();
    gain.connect(audioCtx.destination);
    const peak = 0.25 * (settings.volume / 100);
    const notes = kind === 'attack' ? [[880, 0], [660, 0.16]] : [[1320, 0]];
    notes.forEach(([freq, at]) => {
      const osc = audioCtx.createOscillator();
      osc.type = kind === 'attack' ? 'square' : 'sine';
      osc.frequency.setValueAtTime(freq, now + at);
      osc.connect(gain);
      osc.start(now + at);
      osc.stop(now + at + 0.14);
    });
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(peak, now + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + (kind === 'attack' ? 0.32 : 0.16));
  } catch (e) {
    // Navegadores podem bloquear áudio antes de uma interação; o alerta visual continua.
  }
}
function setSegActive(id, val) {
  document.querySelectorAll(`#${id} button`).forEach(b => b.classList.toggle('active', b.dataset.val === String(val)));
}
function renderSettings() {
  if (!$('modalSettings')) return;
  setSegActive('setLang', currentLang);
  setSegActive('setToast', settings.attackToast ? 'on' : 'off');
  setSegActive('setBrowser', browserAlertsEnabled ? 'on' : 'off');
  setSegActive('setSound', settings.sound ? 'on' : 'off');
  setSegActive('setUnitScale', settings.unitScale);
  $('setVolume').value = String(settings.volume);
  $('setVolumeVal').textContent = `${settings.volume}%`;
  const unsupported = typeof Notification === 'undefined';
  const denied = !unsupported && Notification.permission === 'denied';
  document.querySelector('#setBrowser [data-val="on"]').disabled = unsupported || denied;
  $('setBrowserHint').textContent = unsupported ? t('evAlertsUnsupported') : (denied ? t('setBrowserDenied') : t('setBrowserHint'));
  $('setTutorialBtn').disabled = !onboardDismissed;
}
function openSettings() {
  renderSettings();
  openModal('modalSettings');
}
function setLanguage(lang) {
  currentLang = lang === 'en' ? 'en' : 'pt-BR';
  localStorage.setItem('gw_lang', currentLang);
  applyStaticI18n();
  renderSettings();
}
$('btnSettings').onclick = openSettings;
document.querySelectorAll('#setLang button').forEach(b => { b.onclick = () => setLanguage(b.dataset.val); });
document.querySelectorAll('#setToast button').forEach(b => { b.onclick = () => { saveSettings({ attackToast: b.dataset.val === 'on' }); if (!settings.attackToast) $('attackToast').style.display = 'none'; renderSettings(); }; });
document.querySelectorAll('#setBrowser button').forEach(b => { b.onclick = () => setBrowserAlerts(b.dataset.val === 'on'); });
document.querySelectorAll('#setSound button').forEach(b => { b.onclick = () => { saveSettings({ sound: b.dataset.val === 'on' }); renderSettings(); }; });
document.querySelectorAll('#setUnitScale button').forEach(b => { b.onclick = () => { saveSettings({ unitScale: Number(b.dataset.val) }); updateUnitZoom(); renderSettings(); }; });
$('setVolume').oninput = () => { saveSettings({ volume: Number($('setVolume').value) }); $('setVolumeVal').textContent = `${settings.volume}%`; };
$('setSoundTest').onclick = () => playAlertTone('attack', true);
$('setTutorialBtn').onclick = () => {
  onboardDismissed = false;
  clearTimeout(onboardAutoHide);
  onboardAutoHide = null;
  localStorage.removeItem('gw_onboard_dismissed');
  updateOnboarding();
  renderSettings();
};
$('setReset').onclick = () => {
  saveSettings(Object.assign({}, SETTINGS_DEFAULTS));
  browserAlertsEnabled = false;
  $('btnNotifyToggle').textContent = t('alertsOff');
  $('btnNotifyToggle').classList.remove('active-mode');
  updateUnitZoom();
  renderSettings();
};
// Restaura alertas do navegador salvos, desde que a permissão continue concedida.
if (settings.browserAlerts && typeof Notification !== 'undefined' && Notification.permission === 'granted') {
  browserAlertsEnabled = true;
  $('btnNotifyToggle').classList.add('active-mode');
}

$('btnSelectAllProv').onclick = () => {
  if (selProv == null || !state) return;
  const ownUnits = Object.values(state.units).filter(u => u.location === selProv && u.owner === me());
  const allChecked = ownUnits.length > 0 && ownUnits.every(u => checkedUnits.has(u.id));
  if (allChecked) ownUnits.forEach(u => checkedUnits.delete(u.id));
  else ownUnits.forEach(u => checkedUnits.add(u.id));
  renderRoster();
};

$('btnFormArmy').onclick = () => {
  const ids = Array.from(checkedUnits)
    .filter(uid => state?.units?.[uid]?.owner === me())
    .sort((a, b) => a - b);
  if (ids.length < 2) { logMsg(t('evPick2Units'), true); return; }
  send({ type: 'FormArmy', units: ids });
  checkedUnits.clear();
  updateArmyActionButtons();
};

$('btnSplitArmy').onclick = () => {
  if (selArmy == null || !state?.armies?.[selArmy]) return;
  const army = state.armies[selArmy];
  const ids = army.units.filter(uid => checkedUnits.has(uid));
  if (!ids.length || ids.length >= army.units.length) {
    logMsg(t('evSplitNeedSubset'), true);
    return;
  }
  send({ type: 'SplitArmy', army: selArmy, units: ids });
  checkedUnits.clear();
  updateArmyActionButtons();
};

$('btnRouteMode').onclick = () => {
  if (selArmy == null) return;
  if (orderMode === 'route') { orderMode = 'idle'; routeWaypoints = []; }
  else { orderMode = 'route'; routeWaypoints = []; }
  render();
};
$('btnSendRoute').onclick = () => {
  if (selArmy == null || !routeWaypoints.length) return;
  if (routeWaypoints[0]?.point && !routeWaypoints.every(wp => wp.base)) {
    send({ type: 'SetAirPatrolRoute', army: selArmy, points: routeWaypoints.map(wp => wp.point) });
  } else {
    send({ type: 'MoveArmyRoute', army: selArmy, waypoints: routeWaypoints.map(wp => wp.id ?? wp) });
  }
  orderMode = 'idle';
  routeWaypoints = [];
  clearOrderPreview();
  render();
};
$('btnAttackMode').onclick = () => {
  if (selArmy == null) return;
  orderMode = orderMode === 'attack' ? 'idle' : 'attack';
  routeWaypoints = [];
  if (orderMode === 'attack') {
    const army = state?.armies?.[selArmy];
    if (armyIsPureAir(army)) {
      const range = armyAirMissionRangeKm(army, true);
      showShortcutFeedback(state.config?.ordnance ? t('clickBombardHint') : `Ataque aéreo: clique numa tropa inimiga visível dentro de ${range} km.`);
    }
  }
  render();
};
$('btnFortify').onclick = () => {
  if (selArmy == null) return;
  orderMode = 'idle';
  routeWaypoints = [];
  clearOrderPreview();
  send({ type: 'FortifyArmy', army: selArmy });
};
$('btnPauseArmy').onclick = () => {
  if (selArmy == null || !state?.armies?.[selArmy]) return;
  const army = state.armies[selArmy];
  const airPatrolling = airMissionLoiters(army.air_mission) && !army.air_mission.returning && !army.movement?.path?.length;
  const paused = army.air_mission ? !airPatrolling : !army.paused;
  send({ type: 'SetArmyPaused', army: selArmy, paused });
};
$('btnCancelMove').onclick = () => {
  if (selArmy == null) return;
  orderMode = 'idle';
  routeWaypoints = [];
  clearOrderPreview();
  send({ type: 'CancelArmyMove', army: selArmy });
};
$('btnRetreat').onclick = () => {
  if (selArmy == null) return;
  const army = state?.armies?.[selArmy];
  const units = (army?.units || []).map(uid => state?.units?.[uid]).filter(Boolean);
  const isAircraftArmy = units.length > 0 && units.every(unit => unit.kind === 'Aircraft');
  if (isAircraftArmy) {
    if (!army?.air_mission && !army?.repeat_air_strike_target) return;
    orderMode = 'idle';
    routeWaypoints = [];
    clearOrderPreview();
    send({ type: 'CancelArmyMove', army: selArmy });
    return;
  }
  orderMode = orderMode === 'retreat' ? 'idle' : 'retreat';
  routeWaypoints = [];
  render();
};
$('btnAirRecon').onclick = () => {
  if (selArmy == null) return;
  orderMode = orderMode === 'air_recon' ? 'idle' : 'air_recon';
  routeWaypoints = [];
  render();
};
$('btnSpyIntel').onclick = () => {
  if (selProv == null) return;
  send({ type: 'DeploySpy', target_province: selProv, mission: 'Intel' });
};
$('btnSpySabotage').onclick = () => {
  if (selProv == null) return;
  send({ type: 'DeploySpy', target_province: selProv, mission: 'Sabotage' });
};
$('btnArmyMissile').onclick = () => {
  const army = state?.armies?.[selArmy];
  if (!canOrderArmyMissile(army)) return;
  orderMode = orderMode === 'missile' ? 'idle' : 'missile';
  missileFromProv = orderMode === 'missile' ? army.location : null;
  guidedMissileHover = null;
  clearOrderPreview();
  render();
};
$('btnMissileMode').onclick = () => {
  if (orderMode === 'missile') {
    orderMode = 'idle';
    missileFromProv = null;
    clearOrderPreview();
  } else if (selProv != null) {
    selArmy = null;
    orderMode = 'missile';
    missileFromProv = selProv;
  }
  render();
};
$('btnClearSel').onclick = () => {
  selArmy = null;
  selProv = null;
  selCountryIso = null;
  orderMode = 'idle';
  missileFromProv = null;
  routeWaypoints = [];
  checkedUnits.clear();
  render();
};

$('chatChan').onchange = () => { $('chatChanLabel').textContent = $('chatChan').value === 'allies' ? t('chanAllies') : t('chanGlobal'); };
$('chatForm').onsubmit = ev => {
  ev.preventDefault();
  const txt = $('chatInput').value.trim();
  if (!txt) return;
  send({ type: 'Chat', channel: $('chatChan').value, text: txt });
  $('chatInput').value = '';
};

$('btnAccount').onclick = () => openCommander('profile');
$('btnLogin').onclick = async () => {
  try {
    const res = await api('/api/auth/login', {
      method: 'POST',
      body: JSON.stringify({ username: $('accUser').value, password: $('accPass').value }),
    });
    accountToken = res.token;
    localStorage.setItem('gw_acc_token', accountToken);
    await Promise.all([refreshAccount(), loadRanking()]);
    $('accPass').value = '';
    renderCommander();
    logMsg(t('evLoginOk', { u: res.profile.username }));
  } catch (e) { $('accMsg').textContent = e.message; }
};
$('btnRegister').onclick = async () => {
  try {
    const res = await api('/api/auth/register', {
      method: 'POST',
      body: JSON.stringify({ username: $('accUser').value, password: $('accPass').value }),
    });
    accountToken = res.token;
    localStorage.setItem('gw_acc_token', accountToken);
    await Promise.all([refreshAccount(), loadRanking()]);
    $('accPass').value = '';
    renderCommander();
    logMsg(t('evRegisterOk', { u: res.profile.username }));
  } catch (e) { $('accMsg').textContent = e.message; }
};
$('btnLogout').onclick = async () => {
  if (accountToken) {
    await api('/api/auth/logout', { method: 'POST' }).catch(() => {});
  }
  accountToken = '';
  localStorage.removeItem('gw_acc_token');
  await Promise.all([refreshAccount(), loadRanking()]);
  renderCommander();
};

$('btnRanking').onclick = () => openCommander('ranking');


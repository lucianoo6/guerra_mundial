// ---------- Relevo suave cartográfico e grade marítima (sem pixel art, 100% local) ----------
function makeSmoothReliefImage() {
  const S = 256;
  const c = document.createElement('canvas');
  c.width = S;
  c.height = S;
  const ctx = c.getContext('2d');
  const img = ctx.createImageData(S, S);
  const d = img.data;
  // Ruído de valor suave periódico (tileável sem emendas) para simular relevo sutil
  const hash = (x, y, p) => {
    const xi = ((x % p) + p) % p;
    const yi = ((y % p) + p) % p;
    const n = Math.sin(xi * 127.1 + yi * 311.7) * 43758.5453;
    return n - Math.floor(n);
  };
  const vnoise = (u, v, freq) => {
    const fx = u * freq, fy = v * freq;
    const ix = Math.floor(fx), iy = Math.floor(fy);
    const tx = fx - ix, ty = fy - iy;
    const sx = tx * tx * (3 - 2 * tx);
    const sy = ty * ty * (3 - 2 * ty);
    const a = hash(ix, iy, freq), b = hash(ix + 1, iy, freq);
    const e = hash(ix, iy + 1, freq), f = hash(ix + 1, iy + 1, freq);
    return (a + (b - a) * sx) * (1 - sy) + (e + (f - e) * sx) * sy;
  };
  for (let y = 0; y < S; y++) {
    for (let x = 0; x < S; x++) {
      const u = x / S, v = y / S;
      const h0 = vnoise(u, v, 8) * 0.55 + vnoise(u, v, 16) * 0.30 + vnoise(u, v, 32) * 0.15;
      const hx = vnoise(u + 1 / S, v, 8) * 0.55 + vnoise(u + 1 / S, v, 16) * 0.30 + vnoise(u + 1 / S, v, 32) * 0.15;
      const hy = vnoise(u, v + 1 / S, 8) * 0.55 + vnoise(u, v + 1 / S, 16) * 0.30 + vnoise(u, v + 1 / S, 32) * 0.15;
      // Sombreamento direcional NW -> SE (relevo cartográfico destacado sem poluição de cor)
      const slope = (hx - h0) * 7.5 + (hy - h0) * 7.5;
      const shade = Math.max(0, Math.min(255, Math.round(128 + slope * 135)));
      const idx = (y * S + x) * 4;
      d[idx] = shade;
      d[idx + 1] = shade;
      d[idx + 2] = Math.min(255, shade + 6);
      d[idx + 3] = 68;
    }
  }
  return { width: S, height: S, data: new Uint8Array(d.buffer) };
}

function makeOceanGridImage() {
  const S = 128;
  const c = document.createElement('canvas');
  c.width = S;
  c.height = S;
  const ctx = c.getContext('2d');
  ctx.fillStyle = '#091420';
  ctx.fillRect(0, 0, S, S);
  ctx.strokeStyle = 'rgba(56, 189, 248, 0.05)';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(0.5, 0); ctx.lineTo(0.5, S);
  ctx.moveTo(0, 0.5); ctx.lineTo(S, 0.5);
  ctx.stroke();
  const img = ctx.getImageData(0, 0, S, S);
  return { width: S, height: S, data: new Uint8Array(img.data.buffer) };
}

let map, ws = null, mapReady = false;
let state = null;
let matchesList = [];
let currentMatchId = sessionStorage.getItem('gw_match') || 'default';
let matchToken = sessionStorage.getItem('gw_token') || '';
let accountToken = localStorage.getItem('gw_acc_token') || '';
let accountProfile = null;
let selArmy = null, selProv = null, selCountryIso = null;
let selArmyGroup = [];
let orderMode = 'idle'; // 'idle' | 'move' | 'retreat' | 'attack' | 'route' | 'air_recon' | 'missile'
let missileFromProv = null;
let routeWaypoints = [];
let checkedUnits = new Set();
let matchTickMs = 1000;
let matchPaused = false;
let lastTickAt = performance.now();
let moveRafId = null;
let lastRosterSig = '';
let lastBldgSig = '';
let lastProdSig = '';
let lastTechSig = '';
let lastIntelSig = '';
let lastVpSig = '';
let lastDipSig = '';
let wsReconnectTimer = null;
let wsReconnectDelay = 1000;
let wsClosingIntentional = false;
let countryOwnerMap = new Map();
let lastRouteGeoAt = 0;
let lastFilterProv = null;
let lastFilterSea = null;
let lastFilterCountry = null;
let mapLayerMode = 'political'; // 'political' | 'terrain' | 'supply' | 'diplomacy'
let selectedWarTechId = 'field_logistics';
let selectedWarNationId = null;
let warDipActiveTab = 'overview';
let lastAlertsSig = '';
let shortcutToastTimer = null;
let lastAttackAlertTick = 0;
let attackToastTimer = null;
let browserAlertsEnabled = false;
// S9: preferências do comandante, salvas em localStorage('gw_settings').
const SETTINGS_DEFAULTS = Object.freeze({ attackToast: true, browserAlerts: false, sound: true, volume: 60, unitScale: 1 });
const UNIT_SCALE_STEPS = [0.75, 1, 1.25, 1.5];
function loadSettings() {
  let raw = {};
  try { raw = JSON.parse(localStorage.getItem('gw_settings') || '{}') || {}; } catch { raw = {}; }
  const vol = Number(raw.volume);
  const scale = Number(raw.unitScale);
  return {
    attackToast: typeof raw.attackToast === 'boolean' ? raw.attackToast : SETTINGS_DEFAULTS.attackToast,
    browserAlerts: raw.browserAlerts === true,
    sound: typeof raw.sound === 'boolean' ? raw.sound : SETTINGS_DEFAULTS.sound,
    volume: Number.isFinite(vol) ? Math.max(0, Math.min(100, Math.round(vol))) : SETTINGS_DEFAULTS.volume,
    unitScale: UNIT_SCALE_STEPS.includes(scale) ? scale : SETTINGS_DEFAULTS.unitScale,
  };
}
let settings = loadSettings();
const ALERT_SOUND_MAX_AGE_TICKS = 3; // só toca para alertas recentes, não ao carregar histórico antigo
let hasCenteredOnMatch = false;
let activeTab = 'province';
let mobileDrawerOpen = false;
let eventFilter = 'all';
let unifiedEvents = [];
let unreadEvents = 0;
let seenIntelKeys = new Set();
let prevResearchedSet = null;
let prevOwnedProvs = null;
let prevProductionKeys = null;
let prevConstructionKeys = null;
let onboardState = { produced: false, moved: false, researched: false };
let onboardDismissed = localStorage.getItem('gw_onboard_dismissed') === '1';
const ONBOARD_AUTO_HIDE_MS = 6000;
let onboardAutoHide = null;

const centroids = {};        // province id -> [lon, lat]
const provMeta = {};         // province id -> { name, country, terrain }
const provVertices = {};     // province id -> [[lon, lat], ...] (anéis externos, para pontos de litoral)
const provCoast = {};        // província costeira -> { seaId: { land: [lon, lat], water: [lon, lat] } } (gerado por tools/build_world.py)
let worldGraph = {};         // province id -> [neighbor ids]
let hoverProvId = null;
let hoverPoint = null;
let countryMeta = [];        // [{ iso, name, cx, cy, area }]
const armyMarkers = new Map(); // armyId -> { wrap, badge, symSpan, countEl, stateEl, hpFill, etaEl, lastKind, marker, ... }
const appliedVisual = new Map();

const $ = id => document.getElementById(id);
const me = () => (state ? state.viewer : null);
const isMobileViewport = () => window.matchMedia('(max-width: 900px)').matches;

function setActiveTab(tab, openMobile = true) {
  if (!['province', 'army', 'research', 'diplomacy', 'events'].includes(tab)) return;
  activeTab = tab;
  document.querySelectorAll('#sideTabs .side-tab').forEach(b => {
    b.classList.toggle('active', b.dataset.tab === tab);
  });
  document.querySelectorAll('.tab-pane').forEach(p => {
    p.classList.toggle('active', p.id === `pane-${tab}`);
  });
  if (tab === 'events') {
    unreadEvents = 0;
    updateEventBadges();
  }
  const titleKey = {
    province: 'tabProvince',
    army: 'tabArmy',
    research: 'tabResearch',
    diplomacy: 'tabDiplomacy',
    events: 'tabEvents',
  }[tab];
  if ($('drawerTitle')) $('drawerTitle').textContent = t(titleKey);
  if (isMobileViewport() && openMobile) {
    mobileDrawerOpen = true;
    $('sideDrawer').classList.add('mob-open');
  }
  syncMobileNavActive();
  if (state) {
    if (tab === 'province') { renderBuildings(); renderProductionButtons(); }
    else if (tab === 'army') { renderRoster(); }
    else if (tab === 'research') { lastTechSig = ''; renderResearch(); }
    else if (tab === 'diplomacy') { renderVpBoard(); renderDiplomacy(); }
  }
  if (tab === 'events') renderEventsFeed();
}

function closeMobileDrawer() {
  mobileDrawerOpen = false;
  $('sideDrawer')?.classList.remove('mob-open');
  syncMobileNavActive();
}

function syncMobileNavActive() {
  document.querySelectorAll('#mobileNav .mob-nav-btn').forEach(b => {
    const target = b.dataset.mobTab;
    const isActive = (!mobileDrawerOpen && target === 'map') || (mobileDrawerOpen && target === activeTab);
    b.classList.toggle('active', isActive);
  });
}

function updateEventBadges() {
  for (const id of ['eventsBadge', 'mobEventsBadge']) {
    const el = $(id);
    if (!el) continue;
    el.textContent = unreadEvents > 99 ? '99+' : String(unreadEvents);
    el.classList.toggle('show', unreadEvents > 0);
  }
}

function pushEvent(ev) {
  const item = {
    kind: ev.kind || 'system', // 'attack' | 'progress' | 'intel' | 'system' | 'err'
    tick: ev.tick ?? (state ? state.tick : 0),
    category: ev.category || '',
    text: ev.text || '',
    province: ev.province ?? null,
  };
  unifiedEvents.unshift(item);
  if (unifiedEvents.length > 150) unifiedEvents.length = 150;
  if (activeTab !== 'events' && (item.kind === 'attack' || item.kind === 'progress')) {
    unreadEvents++;
    updateEventBadges();
  }
  renderEventsFeed();
  if ($('modalTurnLog')?.classList.contains('open')) renderTurnDrawer();
}

function renderEventsFeed() {
  const box = $('eventsFeed');
  if (!box) return;
  const filtered = unifiedEvents.filter(ev => {
    if (eventFilter === 'all') return true;
    if (eventFilter === 'attack') return ev.kind === 'attack' || ev.kind === 'intel';
    if (eventFilter === 'progress') return ev.kind === 'progress';
    return ev.kind === 'system' || ev.kind === 'err';
  });
  box.replaceChildren();
  if (!filtered.length) {
    const empty = document.createElement('div');
    empty.className = 'muted';
    empty.textContent = t('noEvents');
    box.appendChild(empty);
    return;
  }
  filtered.slice(0, 80).forEach(ev => {
    const row = document.createElement('div');
    row.className = 'ev-item ' + ev.kind;
    const left = document.createElement('div');
    left.style.minWidth = '0';
    const meta = document.createElement('div');
    meta.className = 'ev-meta';
    meta.textContent = `T:${ev.tick}${ev.category ? ' · ' + ev.category : ''}`;
    const txt = document.createElement('div');
    txt.textContent = ev.text;
    left.appendChild(meta);
    left.appendChild(txt);
    row.appendChild(left);
    if (ev.province != null && centroids[ev.province]) {
      const goBtn = document.createElement('button');
      goBtn.className = 'sm';
      goBtn.type = 'button';
      goBtn.textContent = t('btnGo');
      goBtn.onclick = () => {
        selProv = ev.province;
        selCountryIso = provMeta[ev.province]?.country || null;
        if (mapReady) map.easeTo({ center: centroids[ev.province], zoom: Math.max(map.getZoom(), 3.6), duration: 400 });
        if (isMobileViewport()) closeMobileDrawer();
        render();
      };
      row.appendChild(goBtn);
    }
    box.appendChild(row);
  });
}

function logMsg(text, isErr = false) {
  pushEvent({
    kind: isErr ? 'err' : 'system',
    category: isErr ? '!' : t('evSystem'),
    text,
  });
}

function commandErrorText(code) {
  const pt = {
    InvalidTarget: 'Esta unidade não pode cumprir essa ordem no estado atual.',
    NotEnoughResources: 'Recursos insuficientes para cumprir a ordem.',
    NotEnoughAviationFuel: 'Combustível de aviação (QAV) insuficiente para esta missão.',
    AircraftRefueling: 'A aeronave está reabastecendo na base.',
    AircraftOnMission: 'A aeronave já está em missão.',
    AirbaseRequired: 'A aeronave precisa de uma base aérea operacional para decolar.',
    AirTargetIsBase: 'Escolha um destino diferente da base atual.',
    BuildingRequired: 'É necessária uma construção operacional para cumprir a ordem.',
    OutOfRange: 'O destino está fora do alcance da unidade.',
    NoPath: 'Não existe uma rota válida até o destino.',
    AirUnitRequired: 'Esta ordem exige uma unidade aérea.',
    NavalUnitRequired: 'Esta ordem exige uma unidade naval.',
    NotAdjacent: 'O destino precisa ser adjacente.',
    DestinationHostile: 'O destino está ocupado por uma força hostil.',
    GameFinished: 'A partida já terminou.',
  };
  const en = {
    InvalidTarget: 'This unit cannot execute that order in its current state.',
    NotEnoughResources: 'Not enough resources to execute the order.',
    NotEnoughAviationFuel: 'Insufficient aviation fuel for this mission.',
    AircraftRefueling: 'The aircraft is refueling at base.',
    AircraftOnMission: 'The aircraft is already on a mission.',
    AirbaseRequired: 'The aircraft needs an operational airbase to take off.',
    AirTargetIsBase: 'Choose a destination other than the current base.',
    AirUnitRequired: 'This order requires an aircraft.',
    BuildingRequired: 'An operational building is required for this order.',
    OutOfRange: 'The destination is outside this unit’s range.',
    NoPath: 'There is no valid route to the destination.',
  };
  return (currentLang === 'en' ? en[code] : pt[code]) || code;
}

function addChat(m) {
  const d = document.createElement('div');
  const tag = m.channel === 'allies' ? `[${t('chanAllies').toUpperCase()}]` : `[${t('chanGlobal').toUpperCase()}]`;
  d.style.color = m.channel === 'allies' ? '#4ade80' : '#e2e8f0';
  d.textContent = `${tag} ${m.from_name}: ${m.text}`;
  $('chatBox').appendChild(d);
  $('chatBox').scrollTop = $('chatBox').scrollHeight;
  recordComms(m);
}

let modalTopZ = 1000;
function openModal(id) {
  const el = $(id);
  if (!el) return;
  modalTopZ += 1;
  el.style.zIndex = String(modalTopZ);
  el.classList.add('open');
}
function closeModal(id) {
  const el = $(id);
  if (!el) return;
  el.classList.remove('open');
}

function computeEconomyRates() {
  const zero = {
    prod: { money: 0, metal: 0, oil: 0 },
    upkeep: { money: 0, metal: 0, oil: 0 },
    netPerCycle: { money: 0, metal: 0, oil: 0 },
    netPerTick: { money: 0, metal: 0, oil: 0 },
    interval: 10,
  };
  if (!state) return zero;
  const myId = me();
  const cfg = state.config || {};
  const interval = Math.max(1, cfg.income_interval || 10);
  const prod = { money: 0, metal: 0, oil: 0 };
  const upkeep = { money: 0, metal: 0, oil: 0 };

  Object.values(state.provinces || {}).forEach(p => {
    if (p.is_sea || p.owner !== myId || !p.income) return;
    let m = p.income.money || 0, meVal = p.income.metal || 0, o = p.income.oil || 0;
    Object.values(p.buildings || {}).forEach(b => {
      if (b.hp > 0 && cfg.buildings?.[b.kind]?.income_bonus) {
        const ib = cfg.buildings[b.kind].income_bonus;
        m += ib.money || 0;
        meVal += ib.metal || 0;
        o += ib.oil || 0;
      }
    });
    const moralePct = Math.max(10, p.morale ?? 100);
    const div = (p.occupation_ticks || 0) > 0 ? 200 : 100;
    prod.money += Math.trunc((m * moralePct) / div);
    prod.metal += Math.trunc((meVal * moralePct) / div);
    prod.oil += Math.trunc((o * moralePct) / div) * 1000;
  });

  const armyUnitIds = new Set();
  const movingFuelPerTick = new Map();
  Object.values(state.armies || {}).forEach(army => {
    (army.units || []).forEach(uid => {
      armyUnitIds.add(uid);
      if (army.movement && !army.air_mission) {
        const next = army.movement.path?.[0];
        const edge = state.provinces?.[army.location]?.neighbors?.find(n => n.id === next);
        const unit = state.units?.[uid];
        const litersPerKm = cfg.units?.[unit?.kind]?.fuel_liters_per_km || cfg.units?.[unit?.kind]?.upkeep?.oil || 0;
        movingFuelPerTick.set(uid, edge ? (edge.km * litersPerKm) / Math.max(1, army.movement.ticks_total || 1) : 0);
      }
    });
  });

  Object.values(state.units || {}).forEach(u => {
    if (u.owner !== myId) return;
    const up = cfg.units?.[u.kind]?.upkeep;
    if (!up) return;
    upkeep.money += up.money || 0;
    upkeep.metal += up.metal || 0;
    if (movingFuelPerTick.has(u.id)) {
      upkeep.oil += movingFuelPerTick.get(u.id) * interval;
    } else if (!armyUnitIds.has(u.id) && u.movement) {
      const next = u.movement.path?.[0];
      const edge = state.provinces?.[u.location]?.neighbors?.find(n => n.id === next);
      const litersPerKm = cfg.units?.[u.kind]?.fuel_liters_per_km || up.oil || 0;
      upkeep.oil += (edge ? (edge.km * litersPerKm) / Math.max(1, u.movement.ticks_total || 1) : 0) * interval;
    }
  });

  const netPerCycle = {
    money: prod.money - upkeep.money,
    metal: prod.metal - upkeep.metal,
    oil: prod.oil - upkeep.oil,
  };
  const netPerTick = {
    money: netPerCycle.money / interval,
    metal: netPerCycle.metal / interval,
    oil: netPerCycle.oil / interval,
  };
  return { prod, upkeep, netPerCycle, netPerTick, interval };
}

function formatRate(valPerTick) {
  const perHour = Math.round(valPerTick * 3600);
  if (perHour > 0) return { text: `+${perHour}/h`, cls: 'res-rate pos' };
  if (perHour < 0) return { text: `${perHour}/h`, cls: 'res-rate neg' };
  return { text: '0/h', cls: 'res-rate zero' };
}

function fmtNum(v) {
  const n = Number(v);
  if (!Number.isFinite(n)) return '0';
  return Math.round(n).toLocaleString('en-US');
}

function renderTopResourceBar() {
  if (!state) return;
  const myId = me();
  const myPlayer = state.players[myId];
  const facEl = $('myFaction');
  if (myPlayer) {
    const fl = flagHtmlForPlayer(myId, 'md');
    facEl.innerHTML = `${fl}<span>${escHtml(myPlayer.name)}</span>`;
  } else {
    facEl.textContent = '---';
  }
  if (myPlayer && myPlayer.resources) {
    const caps = myPlayer.refining_caps || {
      can_aviation: false,
      can_byproducts: false,
      liters_per_barrel: state.config?.refining?.liters_per_barrel || 159,
      ground_pct: state.config?.refining?.ground_fuel_pct || 72,
      aviation_pct: state.config?.refining?.aviation_fuel_pct || 10,
      byproducts_pct: state.config?.refining?.byproducts_pct || 18,
      byproduct_bonus_pct: 0,
    };
    const lpb = Math.max(1, caps.liters_per_barrel || 159);
    $('rMoney').textContent = fmtNum(myPlayer.resources.money);
    $('rMetal').textContent = fmtNum(myPlayer.resources.metal);
    $('rOil').textContent = `${fmtNum(Math.floor(myPlayer.resources.oil / lpb))} bbl`;
    if ($('rFuelGround')) $('rFuelGround').textContent = `${fmtNum(myPlayer.fuel_ground || 0)} L`;
    if ($('rFuelAir')) $('rFuelAir').textContent = `${fmtNum(myPlayer.fuel_aviation || 0)} L`;
    $('resFuelAirPill')?.classList.toggle('dimmed', !caps.can_aviation && !(myPlayer.fuel_aviation > 0));
  }
  const econ = computeEconomyRates();
  const pairs = [
    ['Money', 'money', $('rMoneyRate'), $('resMoneyPill')],
    ['Metal', 'metal', $('rMetalRate'), $('resMetalPill')],
    ['Oil', 'oil', $('rOilRate'), $('resOilPill')],
  ];
  const myCaps = myPlayer?.refining_caps || {
    can_aviation: false,
    can_byproducts: false,
    liters_per_barrel: state.config?.refining?.liters_per_barrel || 159,
    ground_pct: state.config?.refining?.ground_fuel_pct || 72,
    aviation_pct: state.config?.refining?.aviation_fuel_pct || 10,
    byproducts_pct: state.config?.refining?.byproducts_pct || 18,
    byproduct_bonus_pct: 0,
  };
  const myRef = myPlayer?.refining || { auto_ground: true, auto_aviation: false, auto_byproducts: false, ground_rate_pct: 100, aviation_rate_pct: 0, byproducts_rate_pct: 0 };
  const effG = myRef.auto_ground ? Number(myRef.ground_rate_pct ?? 100) : 0;
  const effA = (myRef.auto_aviation && myCaps.can_aviation) ? Number(myRef.aviation_rate_pct ?? 100) : 0;
  const effB = (myRef.auto_byproducts && myCaps.can_byproducts) ? Number(myRef.byproducts_rate_pct ?? 100) : 0;
  const maxRate = Math.max(effG, effA, effB);
  const crudePerTick = econ.prod.oil / Math.max(1, econ.interval);
  const lpb = Math.max(1, myCaps.liters_per_barrel || 159);
  const barrelsPerCycle = Math.max(1, Number(state.config?.refining?.barrels_per_cycle || 50));
  const maxBatchPerCycle = barrelsPerCycle * lpb;
  const desiredRefinedPerCycle = maxRate > 0 ? (maxBatchPerCycle * maxRate) / 100 : 0;
  const availOil = (myPlayer?.resources?.oil || 0) + econ.prod.oil;
  const strategicReserve = 10 * lpb;
  const refinableOil = Math.max(0, availOil - strategicReserve);
  const actualRefinedPerCycle = Math.min(desiredRefinedPerCycle, refinableOil);
  const refinedPerTick = actualRefinedPerCycle / Math.max(1, econ.interval);
  pairs.forEach(([labelKey, field, rateEl, pillEl]) => {
    const netTick = field === 'oil'
      ? (crudePerTick - refinedPerTick) / lpb
      : econ.netPerTick[field];
    const f = formatRate(netTick);
    if (rateEl) { rateEl.textContent = f.text; rateEl.className = f.cls; }
    if (pillEl) {
      if (field === 'oil') {
        const extH = Math.round((crudePerTick / lpb) * 3600);
        const refH = Math.round((refinedPerTick / lpb) * 3600);
        pillEl.title = `Petróleo Bruto (clique para configurar refino)\nExtração: +${extH} bbl/h · Refinado: -${refH} bbl/h · Líquido: ${f.text}`;
      } else {
        pillEl.title = t('rateTip', {
          name: t(field),
          prod: fmtNum(econ.prod[field]),
          upkeep: fmtNum(econ.upkeep[field]),
          iv: formatEta(econ.interval),
          net: f.text.replace('/h', ''),
        });
      }
    }
  });
  const groundUpkeepTick = econ.upkeep.oil / Math.max(1, econ.interval);
  const groundProdTick = maxRate > 0 && effG > 0 ? (refinedPerTick * myCaps.ground_pct * effG) / (100 * maxRate) : 0;
  const airProdTick = maxRate > 0 && effA > 0 ? (refinedPerTick * myCaps.aviation_pct * effA) / (100 * maxRate) : 0;
  const fgRate = formatRate(groundProdTick - groundUpkeepTick);
  if ($('rFuelGroundRate')) { $('rFuelGroundRate').textContent = fgRate.text; $('rFuelGroundRate').className = fgRate.cls; }
  const faRate = formatRate(airProdTick);
  if ($('rFuelAirRate')) { $('rFuelAirRate').textContent = faRate.text; $('rFuelAirRate').className = faRate.cls; }
  renderRefiningPopover();
}

let refiningDragging = false;
let refiningLockUntil = 0;

function syncRangeFill(el, pct) {
  if (el) el.style.setProperty('--val', `${Math.max(0, Math.min(100, Number(pct) || 0))}%`);
}

function renderRefiningPopover() {
  const pop = $('refiningPopover');
  if (!pop || !pop.classList.contains('open') || !state) return;
  const pl = state.players?.[me()];
  if (!pl) return;
  const caps = pl.refining_caps || {
    can_aviation: false,
    can_byproducts: false,
    liters_per_barrel: state.config?.refining?.liters_per_barrel || 159,
    ground_pct: state.config?.refining?.ground_fuel_pct || 72,
    aviation_pct: state.config?.refining?.aviation_fuel_pct || 10,
    byproducts_pct: state.config?.refining?.byproducts_pct || 18,
    byproduct_bonus_pct: 0,
  };
  const ref = pl.refining || { auto_ground: true, auto_aviation: false, auto_byproducts: false, ground_rate_pct: 100, aviation_rate_pct: 0, byproducts_rate_pct: 0 };
  const lpb = Math.max(1, caps.liters_per_barrel || 159);
  const gL = Math.round((lpb * caps.ground_pct) / 100);
  const aL = Math.round((lpb * caps.aviation_pct) / 100);
  const bL = Math.round((lpb * caps.byproducts_pct) / 100);
  if ($('refBarrelInfo')) $('refBarrelInfo').textContent = `1 bbl = ${lpb} L`;
  if ($('refRatioSummary')) {
    $('refRatioSummary').textContent = `Rendimento por barril (${lpb} L bruto): Gasolina/Diesel ${caps.ground_pct}% (${gL} L) · QAV ${caps.aviation_pct}% (${aL} L) · Outros ${caps.byproducts_pct}% (${bL} L)${caps.byproduct_bonus_pct > 0 ? ` (+${caps.byproduct_bonus_pct}%)` : ''}`;
  }
  if ($('refDescGround')) $('refDescGround').textContent = `Terra e Mar · ${caps.ground_pct}% (${gL} L/bbl)`;
  if ($('refDescAviation')) $('refDescAviation').textContent = `Aeronaves · ${caps.aviation_pct}% (${aL} L/bbl)`;
  if ($('refDescByproducts')) $('refDescByproducts').textContent = `Converte ${caps.byproducts_pct}% (${bL} L/bbl) em receita ($)`;

  // Não sobrescreve os controles enquanto o jogador arrasta ou aguarda confirmação do servidor.
  if (refiningDragging || performance.now() < refiningLockUntil) return;

  const gPct = ref.auto_ground ? Number(ref.ground_rate_pct ?? 100) : 0;
  const aPct = (ref.auto_aviation && caps.can_aviation) ? Number(ref.aviation_rate_pct ?? 100) : 0;
  const bPct = (ref.auto_byproducts && caps.can_byproducts) ? Number(ref.byproducts_rate_pct ?? 100) : 0;

  $('chkRefGround').checked = Boolean(ref.auto_ground);
  if ($('rngRefGround')) { $('rngRefGround').value = String(gPct); syncRangeFill($('rngRefGround'), gPct); }
  if ($('outRefGround')) $('outRefGround').textContent = `${gPct}%`;

  $('chkRefAviation').checked = Boolean(ref.auto_aviation && caps.can_aviation);
  $('chkRefAviation').disabled = !caps.can_aviation;
  if ($('rngRefAviation')) { $('rngRefAviation').value = String(aPct); $('rngRefAviation').disabled = !caps.can_aviation; syncRangeFill($('rngRefAviation'), aPct); }
  if ($('outRefAviation')) $('outRefAviation').textContent = `${aPct}%`;
  $('refRowAviation')?.classList.toggle('disabled', !caps.can_aviation);
  if ($('refHintAviation')) $('refHintAviation').style.display = caps.can_aviation ? 'none' : 'block';

  $('chkRefByproducts').checked = Boolean(ref.auto_byproducts && caps.can_byproducts);
  $('chkRefByproducts').disabled = !caps.can_byproducts;
  if ($('rngRefByproducts')) { $('rngRefByproducts').value = String(bPct); $('rngRefByproducts').disabled = !caps.can_byproducts; syncRangeFill($('rngRefByproducts'), bPct); }
  if ($('outRefByproducts')) $('outRefByproducts').textContent = `${bPct}%`;
  $('refRowByproducts')?.classList.toggle('disabled', !caps.can_byproducts);
  if ($('refHintByproducts')) $('refHintByproducts').style.display = caps.can_byproducts ? 'none' : 'block';
}

function sendRefiningSettings(fromCheckbox = false) {
  refiningLockUntil = performance.now() + 700;
  let gRate = Number($('rngRefGround')?.value || 0);
  let aRate = $('rngRefAviation')?.disabled ? 0 : Number($('rngRefAviation')?.value || 0);
  let bRate = $('rngRefByproducts')?.disabled ? 0 : Number($('rngRefByproducts')?.value || 0);
  if (fromCheckbox) {
    gRate = $('chkRefGround')?.checked ? (gRate || 100) : 0;
    aRate = ($('chkRefAviation')?.checked && !$('chkRefAviation')?.disabled) ? (aRate || 100) : 0;
    bRate = ($('chkRefByproducts')?.checked && !$('chkRefByproducts')?.disabled) ? (bRate || 100) : 0;
  }
  if ($('chkRefGround')) $('chkRefGround').checked = gRate > 0;
  if ($('rngRefGround')) { $('rngRefGround').value = String(gRate); syncRangeFill($('rngRefGround'), gRate); }
  if ($('outRefGround')) $('outRefGround').textContent = `${gRate}%`;
  if ($('chkRefAviation') && !$('chkRefAviation').disabled) $('chkRefAviation').checked = aRate > 0;
  if ($('rngRefAviation')) { $('rngRefAviation').value = String(aRate); syncRangeFill($('rngRefAviation'), aRate); }
  if ($('outRefAviation')) $('outRefAviation').textContent = `${aRate}%`;
  if ($('chkRefByproducts') && !$('chkRefByproducts').disabled) $('chkRefByproducts').checked = bRate > 0;
  if ($('rngRefByproducts')) { $('rngRefByproducts').value = String(bRate); syncRangeFill($('rngRefByproducts'), bRate); }
  if ($('outRefByproducts')) $('outRefByproducts').textContent = `${bRate}%`;
  const nextRef = {
    auto_ground: gRate > 0,
    auto_aviation: aRate > 0,
    auto_byproducts: bRate > 0,
    ground_rate_pct: gRate,
    aviation_rate_pct: aRate,
    byproducts_rate_pct: bRate,
  };
  if (state?.players?.[me()]) state.players[me()].refining = nextRef;
  send({ type: 'SetRefining', ...nextRef });
}

function updateOnboarding() {
  const card = $('onboardingCard');
  if (!card) return;
  if (!state || onboardDismissed) {
    card.style.display = 'none';
    return;
  }
  const myId = me();
  const myPlayer = state.players?.[myId];
  if ((state.production || []).length > 0) onboardState.produced = true;
  if (Object.values(state.armies || {}).some(a => a.owner === myId && a.movement && a.movement.path && a.movement.path.length)) {
    onboardState.moved = true;
  }
  if (myPlayer && (myPlayer.active_research || (myPlayer.researched_techs && myPlayer.researched_techs.length > 0))) {
    onboardState.researched = true;
  }

  const allDone = onboardState.produced && onboardState.moved && onboardState.researched;
  card.style.display = 'block';
  card.classList.toggle('done', allDone);
  $('onboardTitleText').textContent = allDone ? t('onboardComplete') : t('onboardTitle');
  const steps = [
    ['obStepProduce', onboardState.produced],
    ['obStepMove', onboardState.moved],
    ['obStepResearch', onboardState.researched],
  ];
  $('onboardProgress').textContent = `${steps.filter(([, ok]) => ok).length}/${steps.length}`;
  const nextId = (steps.find(([, ok]) => !ok) || [])[0];
  steps.forEach(([id]) => $(id).classList.toggle('next', id === nextId));
  if (allDone && !onboardAutoHide) {
    onboardAutoHide = setTimeout(() => {
      onboardDismissed = true;
      localStorage.setItem('gw_onboard_dismissed', '1');
      updateOnboarding();
    }, ONBOARD_AUTO_HIDE_MS);
  }

  $('obStepProduce').classList.toggle('done', onboardState.produced);
  $('obProduceMark').textContent = onboardState.produced ? '✓' : '○';
  $('obStepMove').classList.toggle('done', onboardState.moved);
  $('obMoveMark').textContent = onboardState.moved ? '✓' : '○';
  $('obStepResearch').classList.toggle('done', onboardState.researched);
  $('obResearchMark').textContent = onboardState.researched ? '✓' : '○';
}

function showGameToast({ type = 'unit', title = '', message = '', province = null, openResearch = false }) {
  const stack = $('toastStack');
  if (!stack) return;
  const icons = { unit: '🛡', bldg: '🏗', research: '🔬', conquest: '⚑', casualty: '☠' };
  while (stack.children.length >= 4) {
    stack.firstElementChild?.remove();
  }
  const el = document.createElement('div');
  el.className = `gw-toast t-${type}`;
  el.innerHTML =
    `<div class="gw-toast-ico">${icons[type] || '★'}</div>` +
    `<div class="gw-toast-body"><span class="gw-toast-tag">${escHtml(title)}</span><span class="gw-toast-msg">${escHtml(message)}</span></div>` +
    `<button type="button" class="gw-toast-close" aria-label="Fechar">✕</button>` +
    `<div class="gw-toast-bar"><i></i></div>`;
  let timer = null;
  const dismiss = () => {
    if (timer) clearTimeout(timer);
    el.classList.add('out');
    setTimeout(() => el.remove(), 220);
  };
  el.querySelector('.gw-toast-close').onclick = ev => { ev.stopPropagation(); dismiss(); };
  el.onclick = () => {
    if (openResearch) {
      if (isMobileViewport()) setActiveTab('research', true);
      else { openModal('modalResearch'); renderWarResearchModal(); }
    } else if (province != null && mapReady && centroids[province]) {
      selArmy = null;
      selProv = province;
      selCountryIso = provMeta[province]?.isSea ? null : (provMeta[province]?.country || null);
      map.easeTo({ center: centroids[province], zoom: Math.max(map.getZoom(), 4.2), duration: 450 });
      render();
    }
    dismiss();
  };
  stack.appendChild(el);
  timer = setTimeout(dismiss, 5200);
  playAlertTone('progress');
}

function detectProgressEvents() {
  if (!state) return;
  const myId = me();
  const myPlayer = state.players?.[myId];
  const curRes = new Set(myPlayer?.researched_techs || []);
  if (prevResearchedSet !== null) {
    for (const tid of curRes) {
      if (!prevResearchedSet.has(tid)) {
        const td = state.config?.techs?.[tid];
        const tn = techName(td || { id: tid, name: tid });
        const msg = t('evResearchDone', { name: tn });
        pushEvent({
          kind: 'progress',
          tick: state.tick,
          category: t('tabResearch'),
          text: msg,
        });
        showGameToast({
          type: 'research',
          title: currentLang === 'en' ? 'Research Complete' : 'Pesquisa Concluída',
          message: tn,
          openResearch: true,
        });
      }
    }
  }
  prevResearchedSet = curRes;

  const curProd = new Map();
  (state.production || []).forEach(o => curProd.set(`${o.province}:${o.kind}:${o.ticks_left > 0}`, o));
  if (prevProductionKeys !== null) {
    for (const [k, prev] of prevProductionKeys) {
      if (!curProd.has(k) && prev.ticks_left <= 2) {
        const unitTxt = productionModelLabel(prev);
        const provTxt = state.provinces[prev.province]?.name || prev.province;
        const msg = t('evUnitReady', { unit: unitTxt, prov: provTxt });
        pushEvent({
          kind: 'progress',
          tick: state.tick,
          category: t('qUnit'),
          province: prev.province,
          text: msg,
        });
        showGameToast({
          type: 'unit',
          title: currentLang === 'en' ? 'Unit Ready' : 'Unidade Pronta',
          message: `${unitTxt} · ${provTxt}`,
          province: prev.province,
        });
      }
    }
  }
  prevProductionKeys = curProd;

  const curConst = new Map();
  (state.constructions || []).forEach(c => curConst.set(`${c.province}:${c.kind}`, c));
  if (prevConstructionKeys !== null) {
    for (const [k, prev] of prevConstructionKeys) {
      if (!curConst.has(k) && prev.ticks_left <= 2) {
        const bldgTxt = bldgLabel(prev.kind);
        const provTxt = state.provinces[prev.province]?.name || prev.province;
        const msg = t('evBldgDone', { bldg: bldgTxt, prov: provTxt });
        pushEvent({
          kind: 'progress',
          tick: state.tick,
          category: t('qBuilding'),
          province: prev.province,
          text: msg,
        });
        showGameToast({
          type: 'bldg',
          title: currentLang === 'en' ? 'Construction Complete' : 'Construção Concluída',
          message: `${bldgTxt} · ${provTxt}`,
          province: prev.province,
        });
      }
    }
  }
  prevConstructionKeys = curConst;

  const curOwned = new Set();
  for (const p of Object.values(state.provinces || {})) {
    if (!p.is_sea && p.owner === myId) curOwned.add(p.id);
  }
  if (prevOwnedProvs !== null) {
    for (const pid of curOwned) {
      if (!prevOwnedProvs.has(pid)) {
        const provTxt = state.provinces[pid]?.name || `#${pid}`;
        const msg = currentLang === 'en' ? `Territory conquered: ${provTxt}` : `Território conquistado: ${provTxt}`;
        pushEvent({
          kind: 'progress',
          tick: state.tick,
          category: currentLang === 'en' ? 'Conquest' : 'Conquista',
          province: pid,
          text: msg,
        });
        showGameToast({
          type: 'conquest',
          title: currentLang === 'en' ? 'Province Conquered' : 'Província Conquistada',
          message: provTxt,
          province: pid,
        });
      }
    }
  }
  prevOwnedProvs = curOwned;
}

function applyStaticI18n() {
  document.documentElement.lang = currentLang;
  document.title = t('pageTitle');
  document.querySelectorAll('[data-i18n]').forEach(el => {
    el.textContent = t(el.dataset.i18n);
  });
  document.querySelectorAll('[data-i18n-placeholder]').forEach(el => {
    el.placeholder = t(el.dataset.i18nPlaceholder);
  });
  document.querySelectorAll('[data-i18n-title]').forEach(el => {
    el.title = t(el.dataset.i18nTitle);
  });
  if ($('langSelect')) $('langSelect').value = currentLang;
  if ($('btnNotifyToggle')) $('btnNotifyToggle').textContent = browserAlertsEnabled ? t('alertsOn') : t('alertsOff');
  if ($('chatChanLabel')) $('chatChanLabel').textContent = $('chatChan').value === 'allies' ? t('chanAllies') : t('chanGlobal');
  if ($('status')) {
    const isOn = $('led')?.classList.contains('on');
    $('status').textContent = isOn ? t('online') : t('offline');
  }
  if (!accountProfile && $('accountBadge')) $('accountBadge').textContent = t('guest');
  buildTerrainLegend();
  fillSlotSelect();
  lastRosterSig = '';
  lastBldgSig = '';
  lastProdSig = '';
  lastTechSig = '';
  lastIntelSig = '';
  lastVpSig = '';
  setActiveTab(activeTab, false);
  renderEventsFeed();
  if (state) render();
}

async function api(url, opts = {}) {
  const headers = Object.assign({ 'Content-Type': 'application/json' }, opts.headers || {});
  if (accountToken) headers['Authorization'] = 'Bearer ' + accountToken;
  const r = await fetch(url, Object.assign({}, opts, { headers }));
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.error || ('HTTP ' + r.status));
  return data;
}


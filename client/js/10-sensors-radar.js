function sensorCircleFeature(center, radiusKm, sensor, id, extra = {}) {
  return {
    type: 'Feature',
    geometry: { type: 'Polygon', coordinates: [sensorRingCoords(center, radiusKm, 72, false)] },
    properties: { sensor, id, radiusKm, ...extra },
  };
}

function sensorGradientFeatures(center, radiusKm, sensor, id) {
  const out = [];
  if (sensor === 'air-range') {
    // Degradê suave da borda para o interior (mantém o centro do mapa limpo e destaca o limite de alcance)
    const bands = [
      { rOut: 1.00, rIn: 0.93, op: 0.12 },
      { rOut: 0.93, rIn: 0.84, op: 0.075 },
      { rOut: 0.84, rIn: 0.72, op: 0.04 },
      { rOut: 0.72, rIn: 0.56, op: 0.018 },
    ];
    bands.forEach((b, i) => {
      out.push({
        type: 'Feature',
        geometry: {
          type: 'Polygon',
          coordinates: [
            sensorRingCoords(center, radiusKm * b.rOut, 72, false),
            sensorRingCoords(center, radiusKm * b.rIn, 72, true),
          ],
        },
        properties: { sensor, id: `${id}-g${i}`, role: 'grad', fillOpacity: b.op },
      });
    });
    out.push(sensorCircleFeature(center, radiusKm, sensor, `${id}-rim`, { role: 'rim', fillOpacity: 0 }));
    return out;
  }

  // Degradê radial suave do centro para a borda para alcance visual / radar
  const stepOp = sensor === 'aircraft' ? 0.022 : (sensor === 'station' ? 0.026 : 0.030);
  const radii = [1.0, 0.82, 0.64, 0.46, 0.28];
  radii.forEach((frac, i) => {
    out.push(sensorCircleFeature(center, radiusKm * frac, sensor, `${id}-g${i}`, {
      role: 'grad',
      fillOpacity: stepOp,
    }));
  });
  out.push(sensorCircleFeature(center, radiusKm, sensor, `${id}-rim`, { role: 'rim', fillOpacity: 0 }));
  return out;
}

function destinationKm(center, radiusKm, bearingDeg) {
  const angularDistance = radiusKm / 6371;
  const lon1 = center[0] * Math.PI / 180;
  const lat1 = center[1] * Math.PI / 180;
  const bearing = bearingDeg * Math.PI / 180;
  const lat2 = Math.asin(Math.sin(lat1) * Math.cos(angularDistance) + Math.cos(lat1) * Math.sin(angularDistance) * Math.cos(bearing));
  const lon2 = lon1 + Math.atan2(Math.sin(bearing) * Math.sin(angularDistance) * Math.cos(lat1), Math.cos(angularDistance) - Math.sin(lat1) * Math.sin(lat2));
  return [lon2 * 180 / Math.PI, lat2 * 180 / Math.PI];
}

let activeAirRadarSensors = [];
let airRadarSweepRaf = null;
let airRadarSweepLast = 0;
function animateAirRadarSweep(now) {
  airRadarSweepRaf = null;
  if (!map || !mapReady || !activeAirRadarSensors.length) return;
  let patrolDirChanged = false;
  for (const sensor of activeAirRadarSensors) {
    const army = state?.armies?.[sensor.id];
    if (!airMissionLoiters(army?.air_mission) || army.air_mission.returning || army.movement?.path?.length) continue;
    const orbitPos = getArmyPosition(army, now);
    if (!orbitPos) continue;
    sensor.pos = orbitPos;
    const m = armyMarkers.get(army.id);
    if (m) {
      m.marker.setLngLat(orbitPos);
      const nextDir = armyScreenDirection(army, now);
      if (nextDir && nextDir !== m.spriteDir) patrolDirChanged = true;
    }
  }
  if (patrolDirChanged) scheduleArmyRender();
  if (now - airRadarSweepLast >= 55) {
    airRadarSweepLast = now;
    const angle = (now * 0.055) % 360;
    const trails = [
      { behind: 0, width: 8, opacity: 0.34, lineOpacity: 0.9, lineWidth: 1.25 },
      { behind: 8, width: 12, opacity: 0.14, lineOpacity: 0.28, lineWidth: 0.8 },
      { behind: 20, width: 18, opacity: 0.055, lineOpacity: 0.12, lineWidth: 0.6 },
    ];
    const features = activeAirRadarSensors.flatMap(sensor => trails.map((trail, index) => {
      const ring = [sensor.pos];
      const start = angle - trail.behind - trail.width;
      const end = angle - trail.behind;
      for (let bearing = start; bearing <= end; bearing += 3) ring.push(destinationKm(sensor.pos, sensor.radiusKm, bearing));
      ring.push(destinationKm(sensor.pos, sensor.radiusKm, end), sensor.pos);
      return {
        type:'Feature',
        geometry:{ type:'Polygon', coordinates:[ring] },
        properties:{ id:`${sensor.id}-${index}`, opacity:trail.opacity, lineOpacity:trail.lineOpacity, lineWidth:trail.lineWidth },
      };
    }));
    map.getSource('air-radar-sweep')?.setData({ type:'FeatureCollection', features });
  }
  airRadarSweepRaf = requestAnimationFrame(animateAirRadarSweep);
}
function ensureAirRadarSweep() {
  if (activeAirRadarSensors.length && airRadarSweepRaf == null) airRadarSweepRaf = requestAnimationFrame(animateAirRadarSweep);
}

function renderArmies() {
  if (salvoFrame == null) renderSalvoTraces(performance.now());
  const armies = Object.values(state.armies || {}).sort((a, b) => a.id - b.id);
  const now = performance.now();
  const viewport = tacticalViewport();

  // Detecta combate por província (facções hostis presentes na mesma província)
  const ownersByProv = {};
  for (const a of armies) {
    if (a.air_mission || a.movement?.path?.length) continue;
    (ownersByProv[a.location] ||= new Set()).add(a.owner);
  }
  const combatProvs = new Set();
  for (const pid in ownersByProv) {
    const owners = Array.from(ownersByProv[pid]);
    if (owners.length >= 2 && owners.some(a => owners.some(b =>
      a !== b && !state.alliances.some(([x, y]) => (x === a && y === b) || (x === b && y === a))
    ))) {
      combatProvs.add(Number(pid));
    }
  }

  // Agrupa visualmente exércitos do MESMO dono na mesma província (parados) ou no mesmo trecho/comboio (em movimento),
  // evitando dezenas de marcadores duplicados ou filas gigantes cruzando o mapa.
  const posById = new Map();
  const radarFeatures = [];
  const unitSensorByPosition = new Map();
  // A área das Estações de Radar vem pronta do servidor (`province.radar`, camadas *-radar).
  const techVisionBonusFor = (ownerId, kind) => {
    const researched = state?.players?.[ownerId]?.researched_techs;
    const techs = state?.config?.techs;
    if (!Array.isArray(researched) || !techs) return 0;
    let bonus = 0;
    for (const tid of researched) {
      const tech = Array.isArray(techs) ? techs.find(x => x.id === tid) : techs[tid];
      for (const eff of (tech?.effects || [])) {
        if (eff?.VisionBonus && (eff.VisionBonus.unit == null || eff.VisionBonus.unit === kind)) {
          bonus += Number(eff.VisionBonus.bonus || 0);
        } else if (eff?.kind === 'VisionBonus' && (eff.unit == null || eff.unit === kind)) {
          bonus += Number(eff.bonus || 0);
        }
      }
    }
    return bonus;
  };
  const groupBuckets = new Map(); // groupKey -> { key, slotKey, moving, owner, armies: [] }
  for (const a of armies) {
    const units = (a.units || []).map(uid => state.units[uid]).filter(Boolean);
    if (!units.length) continue;
    const pos = getArmyPosition(a, now);
    if (!pos) continue;
    const markerInView = viewport.point(pos);
    if (markerInView) posById.set(a.id, pos);
    const moving = Boolean(a.movement && a.movement.path && a.movement.path.length);
    const aircraftInFlight = Boolean(a.air_mission) || moving;
    if (isAlliedOrSelf(a.owner)) {
      const visionRange = units.reduce((range, unit) => {
        const definitionId = state.unit_definitions?.[unit.id];
        const stats = state.config?.unit_definitions?.[definitionId]?.stats ?? state.config?.units?.[unit.kind] ?? {};
        const base = (stats.radar_range_km > 0 ? stats.radar_range_km : ((stats.vision_range ?? 0) * VISION_KM_PER_LEVEL));
        const techExtra = techVisionBonusFor(a.owner, unit.kind) * VISION_KM_PER_LEVEL;
        return Math.max(range, base + techExtra);
      }, 0);
      const radiusKm = Math.max(1, visionRange);
      const aircraft = units.every(unit => unit.kind === 'Aircraft');
      if ((!aircraft || aircraftInFlight) && viewport.circle(pos, radiusKm)) {
        const sensorType = aircraft ? 'aircraft' : 'unit';
        const sensorPos = pos;
        const sensorKey = `${sensorType}|${sensorPos[0].toFixed(3)}|${sensorPos[1].toFixed(3)}`;
        const current = unitSensorByPosition.get(sensorKey);
        if (!current || current.radiusKm < radiusKm) {
          unitSensorByPosition.set(sensorKey, { pos: sensorPos, radiusKm, id: a.id, sensor: sensorType });
        }
      }
      if (aircraft && a.id === selArmy) {
        const base = armyAnchor(a.air_mission?.home_base ?? a.location, null, false);
        const range = armyAirMissionRangeKm(a, true);
        if (base && viewport.circle(base, range)) radarFeatures.push(...sensorGradientFeatures(base, range, 'air-range', a.id));
      }
      const interceptKm = state.config?.air_intercept_radius_km ?? 0;
      const interceptor = a.air_mission?.kind === 'Intercept' || (a.air_mission?.kind === 'Patrol' && !moving);
      if (aircraft && interceptKm > 0 && interceptor && !a.air_mission.returning) {
        const ready = !(a.air_mission.intercept_cooldown_ticks > 0);
        const center = a.air_mission.point?.map(n => n / 1e6) ?? centroids[a.air_mission.target];
        if (center && viewport.circle(center, interceptKm)) radarFeatures.push(sensorCircleFeature(center, interceptKm, 'intercept', `${a.id}-intercept`, { role: 'intercept', fillOpacity: 0, ready }));
      }
    }
    if (!markerInView) continue;
    let slotKey, groupKey;
    if (!moving) {
      slotKey = `S:${a.location}`;
      groupKey = `${slotKey}|O:${a.owner}|D:${armyDomain(a)}`;
    } else {
      const to = a.movement.path[0];
      const frac = 1 - (a.movement.ticks_left || 0) / Math.max(1, a.movement.ticks_total || 1);
      // Só forma comboio quando os exércitos estão praticamente no mesmo ponto (precisão de 0,1%).
      const bucket = Math.round(frac * 1000);
      slotKey = `M:${a.location}->${to}:${bucket}`;
      groupKey = `${slotKey}|O:${a.owner}|D:${armyDomain(a)}`;
    }
    if (armyUsesTransport(a)) groupKey += '|transport';
    if (a.owner === me() && a.keep_separate) groupKey += `|A:${a.id}`;
    let g = groupBuckets.get(groupKey);
    if (!g) {
      g = { key: groupKey, slotKey, moving, owner: a.owner, armies: [] };
      groupBuckets.set(groupKey, g);
    }
    g.armies.push(a);
  }
  for (const sensor of unitSensorByPosition.values()) {
    if (sensor.sensor === 'aircraft') {
      // A área de radar real vem do servidor por província; aqui fica só o anel de visão
      // (a varredura animada continua como indicação de radar ativo).
      radarFeatures.push(sensorCircleFeature(sensor.pos, sensor.radiusKm, 'unit', `${sensor.id}-sight`, { role: 'rim', fillOpacity: 0 }));
      continue;
    }
    radarFeatures.push(...sensorGradientFeatures(sensor.pos, sensor.radiusKm, sensor.sensor, sensor.id));
  }
  activeAirRadarSensors = Array.from(unitSensorByPosition.values()).filter(sensor => sensor.sensor === 'aircraft');
  if (!activeAirRadarSensors.length) map.getSource('air-radar-sweep')?.setData({ type:'FeatureCollection', features:[] });
  ensureAirRadarSweep();

  // Agrupa os grupos por slot para separar facções diferentes lado a lado (máximo compacto, sem vazar da província)
  const groupsBySlot = new Map();
  for (const g of groupBuckets.values()) {
    let arr = groupsBySlot.get(g.slotKey);
    if (!arr) { arr = []; groupsBySlot.set(g.slotKey, arr); }
    arr.push(g);
  }

  const seen = new Set();
  const scale = getUnitScale();
  const spriteZoom = Boolean(map && map.getZoom() >= SPRITE_MIN_ZOOM);
  const spritePx = spriteDisplayPx();
  const sideStep = Math.round((spriteZoom ? spritePx * 0.78 : 36) * scale);
  const offsetById = new Map();
  const displayEntries = [];

  for (const slotGroups of groupsBySlot.values()) {
    const n = slotGroups.length;
    slotGroups.forEach((g, idx) => {
      // Escolhe o representante (exército selecionado se estiver no grupo, senão o primeiro)
      const rep = g.armies.find(x => x.id === selArmy) || g.armies[0];
      let ox = 0, oy = 0;
      if (n > 1) {
        const clampedStep = Math.min(sideStep, 44);
        const lane = idx - (n - 1) / 2;
        if (!g.moving) {
          ox = Math.round(lane * clampedStep);
        } else {
          const cFrom = centroids[rep.location];
          const cTo = centroids[rep.movement.path[0]];
          let nx = 1, ny = 0;
          if (map && cFrom && cTo) {
            const pA = map.project(cFrom);
            const pB = map.project(cTo);
            const len = Math.hypot(pB.x - pA.x, pB.y - pA.y);
            if (len > 1) { nx = -(pB.y - pA.y) / len; ny = (pB.x - pA.x) / len; }
          }
          ox = Math.round(nx * lane * clampedStep);
          oy = Math.round(ny * lane * clampedStep);
        }
      }
      offsetById.set(rep.id, [ox, oy]);
      displayEntries.push({ rep, groupArmies: g.armies });
    });
  }

  // Se frentes hostis se sobrepõem na tela, dê a cada marcador uma área clicável.
  const markerGap = Math.max(48, Math.round(spriteZoom ? spritePx * scale : 48));
  const screenEntries = displayEntries.map(({ rep }) => ({
    rep,
    point: map.project(posById.get(rep.id)),
  })).sort((a, b) => a.point.x - b.point.x || a.rep.id - b.rep.id);
  for (let i = 0; i < screenEntries.length; i++) {
    const { rep: first, point: a } = screenEntries[i];
    const firstOffset = offsetById.get(first.id);
    for (let j = i + 1; j < screenEntries.length; j++) {
      const { rep: second, point: b } = screenEntries[j];
      if (b.x - a.x >= markerGap) break;
      if (Math.abs(b.y - a.y) >= markerGap || first.owner === second.owner ||
          state.alliances.some(([x, y]) => (x === first.owner && y === second.owner) ||
            (x === second.owner && y === first.owner))) continue;

      const secondOffset = offsetById.get(second.id);
      const gap = b.x + secondOffset[0] - a.x - firstOffset[0];
      if (Math.abs(gap) >= markerGap) continue;
      const shift = Math.ceil((markerGap - Math.abs(gap)) / 2) * (gap < 0 ? -1 : 1);
      firstOffset[0] -= shift;
      secondOffset[0] += shift;
    }
  }

  for (const { rep: army, groupArmies } of displayEntries) {
    const units = [];
    for (const ga of groupArmies) {
      for (const uid of (ga.units || [])) {
        const u = state.units[uid];
        if (u) units.push(u);
      }
    }
    if (!units.length) continue;
    const pos = posById.get(army.id);
    if (!pos) continue;

    seen.add(army.id);
    const primary = units.slice().sort((a, b) => (UNIT_POWER_RANK[b.kind] || 0) - (UNIT_POWER_RANK[a.kind] || 0))[0];
    const fac = factionOf(army.owner) || FACTIONS[0];
    const moving = Boolean(army.movement && army.movement.path && army.movement.path.length);
    const retreating = Boolean(moving && army.movement.retreating);
    const firingAtRange = groupArmies.some(member => member.bombard_target != null);
    const inCombat = firingAtRange || (combatProvs.has(army.location) && !moving && !army.air_mission);
    const unsupplied = groupArmies.some(ga => !ga.supplied);
    const isSel = groupArmies.some(ga => ga.id === selArmy);

    let hpSum = 0, hpMaxSum = 0;
    for (const u of units) {
      hpSum += u.hp;
      hpMaxSum += state.config?.units?.[u.kind]?.max_hp || 100;
    }

    let m = armyMarkers.get(army.id);
    if (!m) {
      const wrap = document.createElement('div');
      wrap.className = 'army-marker';
      const inner = document.createElement('div');
      inner.className = 'army-inner';
      const badgeWrap = document.createElement('div');
      badgeWrap.className = 'army-badge-wrap';
      const badge = document.createElement('div');
      badge.className = 'army-badge';
      const symSpan = document.createElement('span');
      symSpan.style.display = 'inline-flex';
      const countEl = document.createElement('span');
      countEl.className = 'army-count';
      const stateEl = document.createElement('span');
      stateEl.className = 'army-state';
      badge.appendChild(symSpan);
      const spriteEl = document.createElement('div');
      spriteEl.className = 'army-sprite';
      const spriteLift = document.createElement('div');
      spriteLift.className = 'army-sprite-lift';
      const spriteCanvas = document.createElement('canvas');
      spriteLift.appendChild(spriteCanvas);
      spriteEl.appendChild(spriteLift);
      badgeWrap.appendChild(badge);
      badgeWrap.appendChild(spriteEl);
      badgeWrap.appendChild(countEl);
      badgeWrap.appendChild(stateEl);
      const hpBar = document.createElement('div');
      hpBar.className = 'army-hp';
      const hpFill = document.createElement('div');
      hpFill.className = 'army-hp-fill';
      hpBar.appendChild(hpFill);
      const etaEl = document.createElement('div');
      etaEl.className = 'army-eta';
      etaEl.style.display = 'none';
      const flagEl = document.createElement('span');
      flagEl.className = 'army-flag';
      inner.appendChild(badgeWrap);
      inner.appendChild(flagEl);
      inner.appendChild(hpBar);
      inner.appendChild(etaEl);
      wrap.appendChild(inner);
      const aid = army.id;
      wrap.addEventListener('pointerenter', event => updateGuidedMissileHover(aid, event));
      wrap.addEventListener('pointermove', event => {
        if (guidedMissileMode() && guidedMissileHover?.id !== aid) updateGuidedMissileHover(aid, event);
      });
      wrap.addEventListener('pointerleave', () => {
        if (guidedMissileHover?.id !== aid) return;
        guidedMissileHover = null;
        if (guidedMissileMode()) clearOrderPreview();
      });
      wrap.addEventListener('click', ev => {
        const selected = state?.armies?.[selArmy];
        if (selected?.owner === me()) {
          // Deixa o mapa receber as coordenadas originais do clique.
          if (orderMode === 'move' || orderMode === 'attack' || orderMode === 'air_recon' ||
              (orderMode === 'route' && armyIsPureAir(selected))) return;
          if (orderMode === 'idle') {
            const rect = map.getCanvas().getBoundingClientRect();
            const point = [ev.clientX - rect.left, ev.clientY - rect.top];
            if (map.queryRenderedFeatures(point, { layers: ['preview-free-hit', 'route-hit'] }).length) return;
          }
        }
        ev.stopPropagation();
        const ids = (wrap.dataset.groupArmyIds || String(aid)).split(',').map(Number).filter(Number.isFinite);
        onArmyClick(aid, ids);
      });
      m = {
        wrap, badge, symSpan, countEl, stateEl, flagEl, hpFill, etaEl, lastKind: null, lastOwner: null,
        spriteEl, spriteCanvas, spriteKey: null, spriteTransform: '', spriteDir: null,
        marker: new maplibregl.Marker({ element: wrap, anchor: 'center' }).setLngLat(pos).addTo(map),
      };
      armyMarkers.set(army.id, m);
    }

    const transporting = armyUsesTransport(army);
    const displayKind = transporting ? 'Navy' : primary.kind;
    if (m.lastKind !== displayKind) {
      m.symSpan.innerHTML = UNIT_SYMBOLS[displayKind] || '';
      m.lastKind = displayKind;
    }
    if (m.lastOwner !== army.owner) {
      const fHtml = flagHtmlForIso3(playerIso3(army.owner), 'xs');
      m.flagEl.innerHTML = fHtml;
      m.flagEl.style.display = fHtml ? 'inline-flex' : 'none';
      m.lastOwner = army.owner;
    }

    const offset = offsetById.get(army.id) || [0, 0];
    m.marker.setLngLat(pos).setOffset(offset);
    m.badge.className = `army-badge ${fac.shape}` +
      (isSel ? ' selected' : '') +
      (inCombat ? ' combat' : '');
    m.badge.style.background = fac.color;
    m.badge.style.borderColor = isSel ? '#f59e0b' : fac.light;

    const isAir = primary.kind === 'Aircraft';
    m.wrap.dataset.groupArmyIds = groupArmies.map(a => a.id).join(',');
    const isAirborne = isAir && (moving || Boolean(army.air_mission));
    const sprite = spriteZoom || transporting ? resolveArmySprite(army, fac, m, scale, spritePx) : null;
    m.wrap.classList.toggle('sprite-mode', Boolean(sprite));
    m.wrap.classList.toggle('is-air', isAir);
    if (sprite) {
      applyArmySprite(m, sprite);
      m.spriteEl.className = 'army-sprite' +
        (isAir ? ' air' : '') +
        (isAirborne ? ' airborne' : '') +
        (isSel ? ' selected' : '') +
        (inCombat ? ' combat' : '');
      m.spriteEl.style.setProperty('--sprite-px', sprite.size.toFixed(2) + 'px');
      m.spriteEl.style.setProperty('--fac-color', fac.color);
      m.spriteEl.style.setProperty('--fac-light', fac.light);
    }

    if (units.length > 1) {
      m.countEl.style.display = 'flex';
      m.countEl.textContent = String(units.length);
    } else {
      m.countEl.style.display = 'none';
    }

    const STATE_ICONS = {
      fight: '<svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="square"><path d="M3 13 13 3M10 3h3v3M13 13 3 3M3 6V3h3"/></svg>',
      warn: '<svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="square"><path d="M8 3v6M8 12.2v.6"/></svg>',
      pause: '<svg width="10" height="10" viewBox="0 0 16 16" fill="currentColor"><rect x="3.5" y="3" width="3" height="10"/><rect x="9.5" y="3" width="3" height="10"/></svg>',
      air: '<svg width="11" height="11" viewBox="0 0 16 16" fill="currentColor"><path d="M8 1.5 9.6 6l4.9 2.6v1.4L9.6 8.8l-.4 3.4 1.8 1.3v1L8 13.7l-3 .8v-1l1.8-1.3-.4-3.4-4.9 1.2V8.6L6.4 6Z"/></svg>',
      fort: '<svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="miter"><path d="M8 2 13 4v4c0 3.2-2.1 5.2-5 6.2C5.1 13.2 3 11.2 3 8V4Z"/></svg>',
      retreat: '<svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="square"><path d="M6 4 3 7l3 3"/><path d="M3.5 7H10a3 3 0 0 1 0 6H7"/></svg>',
      assault: '<svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="square"><circle cx="8" cy="8" r="4.8"/><circle cx="8" cy="8" r="1.2" fill="currentColor" stroke="none"/><path d="M8 1.2v2.4M8 12.4v2.4M1.2 8h2.4M12.4 8h2.4"/></svg>',
      move: '<svg width="10" height="10" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="square"><path d="m5 3 5 5-5 5"/></svg>',
    };
    let stateKind = '';
    if (inCombat) stateKind = 'fight';
    else if (unsupplied) stateKind = 'warn';
    else if (army.paused) stateKind = 'pause';
    else if (army.air_mission) stateKind = 'air';
    else if (army.stance === 'Fortified' && !moving) stateKind = 'fort';
    else if (retreating) stateKind = 'retreat';
    else if (moving && army.attack_target != null) stateKind = 'assault';
    else if (moving) stateKind = 'move';

    if (stateKind) {
      m.stateEl.style.display = 'flex';
      if (m.stateKind !== stateKind) {
        m.stateKind = stateKind;
        m.stateEl.className = `army-state ${stateKind}`;
        m.stateEl.innerHTML = STATE_ICONS[stateKind];
      }
    } else {
      m.stateKind = '';
      m.stateEl.style.display = 'none';
    }

    const etaTicks = moving ? estimateArmyEtaTicks(army) : 0;
    const loading = ['Embarking', 'Disembarking'].includes(army.amphibious?.state);
    if (loading) {
      const remaining = army.amphibious.total_ticks - army.amphibious.progress_ticks;
      const phase = army.amphibious.state === 'Embarking' ? 'transportEmbarking' : 'transportDisembarking';
      m.etaEl.style.display = 'block';
      m.etaEl.textContent = `${t(phase)} · ${formatEta(remaining)}`;
    } else if (moving) {
      m.etaEl.style.display = 'block';
      m.etaEl.textContent = firingAtRange && army.paused ? t('inCombat') :
        army.paused ? `${t('paused').toUpperCase()} (${formatEta(etaTicks)})` : formatEta(etaTicks);
    } else {
      m.etaEl.style.display = 'none';
    }

    const pct = Math.max(0, Math.min(100, Math.round((hpSum / Math.max(1, hpMaxSum)) * 100)));
    m.hpFill.style.width = pct + '%';
    m.hpFill.style.background = pct > 55 ? '#22c55e' : pct > 25 ? '#f59e0b' : '#ef4444';
    const ownerName = state.players[army.owner]?.name || `J${army.owner}`;
    const destName = moving ? (state.provinces[army.movement.path[army.movement.path.length - 1]]?.name || '') : '';
    const convoyTxt = groupArmies.length > 1 ? ` · ${groupArmies.length} exércitos` : '';
    m.wrap.title = `${t('armyWord')} #${army.id} (${ownerName}) · ${units.length} ${t('unitsShort')}${convoyTxt} (${unitLabel(primary.kind)}) · HP ${pct}%` +
      (moving ? ` · → ${destName} (${formatEta(etaTicks)})` : '') +
      (inCombat ? ` · ${t('inCombat')}` : '') +
      (unsupplied ? ` · ${t('noSupplyCap')}` : '');
  }

  for (const [aid, m] of armyMarkers) {
    if (!seen.has(aid)) {
      m.marker.remove();
      armyMarkers.delete(aid);
    }
  }

  const radarSource = map?.getSource('unit-radar');
  if (radarSource) {
    radarSource.setData({ type: 'FeatureCollection', features: radarFeatures });
  }
  renderRadarBlips(viewport);

  const anyMoving = updateRoutesAndPositions(now);
  if (anyMoving) ensureMoveAnimation();
}

const radarBlipMarkers = new Map();
let activeRadarContact = null;
function radarBlipPosition(c) {
  if (c.next_province != null && c.progress_milli != null) {
    const leg = armyLeg(c.province, c.next_province, c.signature === 'NavalSonar');
    if (leg && leg.length >= 2) {
      const t = Math.max(0, Math.min(1, c.progress_milli / 1000));
      return wrapLonLat(alongLine(leg, t).pos);
    }
  }
  return centroids[c.province] || null;
}
function openRadarContactCard(c, pos) {
  activeRadarContact = { contact: c, pos };
  const sigNames = {
    GroundRadar: currentLang === 'en' ? '● Ground signature' : '● Assinatura Terrestre',
    NavalSonar:  currentLang === 'en' ? '◆ Naval signature' : '◆ Assinatura Naval',
    AirRadar:    currentLang === 'en' ? '▲ Air signature' : '▲ Assinatura Aérea',
  };
  const provName = state?.provinces?.[c.province]?.name || `#${c.province}`;
  const nextName = c.next_province != null ? (state?.provinces?.[c.next_province]?.name || `#${c.next_province}`) : null;
  $('rcTitle').textContent = currentLang === 'en' ? 'Unidentified Radar Contact' : 'Contato de Radar Desconhecido';
  $('rcSig').textContent = sigNames[c.signature] || sigNames.GroundRadar;
  $('rcProv').textContent = nextName ? `${provName} → ${nextName}` : provName;
  $('rcMove').textContent = nextName
    ? (currentLang === 'en' ? 'Moving' : 'Em movimento')
    : (currentLang === 'en' ? 'Stationary' : 'Estacionário');
  const interceptBtn = $('btnRcIntercept');
  if (interceptBtn) {
    const interceptor = c.signature === 'AirRadar' ? pickInterceptor(c) : null;
    interceptBtn.hidden = c.signature !== 'AirRadar';
    interceptBtn.disabled = !interceptor;
    interceptBtn.textContent = currentLang === 'en' ? 'Intercept' : 'Interceptar';
    interceptBtn.title = interceptor
      ? (currentLang === 'en' ? `Scramble squadron #${interceptor.id}` : `Decolar esquadrão #${interceptor.id}`)
      : (currentLang === 'en' ? 'No ready aircraft at an airbase' : 'Nenhuma aeronave pronta em base aérea');
  }
  $('radarContactCard')?.classList.add('open');
}

/** Província para onde o contato aéreo vai (ou onde está), usada como alvo da interceptação. */
function interceptTargetFor(contact) {
  return contact.next_province ?? contact.province;
}

/** Esquadrão selecionado, se puder decolar; senão o esquadrão pronto mais próximo do contato. */
function pickInterceptor(contact) {
  const target = interceptTargetFor(contact);
  const selected = selArmy != null ? state?.armies?.[selArmy] : null;
  if (selected?.owner === me() && armyCanLaunchAirMission(selected, target)) return selected;
  const targetPos = centroids[target];
  let best = null;
  for (const army of Object.values(state?.armies || {})) {
    if (army.owner !== me() || !armyCanLaunchAirMission(army, target)) continue;
    const pos = centroids[army.location];
    const d = pos && targetPos ? Math.hypot(pos[0] - targetPos[0], pos[1] - targetPos[1]) : Infinity;
    if (!best || d < best.d) best = { army, d };
  }
  return best?.army ?? null;
}
$('btnRcIntercept')?.addEventListener('click', () => {
  if (!activeRadarContact) return;
  const interceptor = pickInterceptor(activeRadarContact.contact);
  if (!interceptor) return;
  send({ type: 'LaunchAirMission', army: interceptor.id, target: interceptTargetFor(activeRadarContact.contact), mission: 'Intercept' });
  activeRadarContact = null;
  $('radarContactCard')?.classList.remove('open');
});
$('btnCloseRadarCard')?.addEventListener('click', () => {
  activeRadarContact = null;
  $('radarContactCard')?.classList.remove('open');
});
$('btnRcInspect')?.addEventListener('click', () => {
  if (!activeRadarContact) return;
  const pid = activeRadarContact.contact.province;
  $('radarContactCard')?.classList.remove('open');
  onProvince(pid);
});
$('btnRcCenter')?.addEventListener('click', () => {
  if (!activeRadarContact?.pos || !mapReady || !map) return;
  map.easeTo({ center: activeRadarContact.pos, zoom: Math.max(map.getZoom(), 3.6), duration: 400 });
});

function renderRadarBlips(viewport) {
  if (!mapReady || !map || !state) return;
  const contacts = Array.isArray(state.radar_contacts) ? state.radar_contacts : [];
  const seen = new Set();
  const sigMeta = {
    GroundRadar: { glyph: '●', label: currentLang === 'en' ? 'Ground' : 'Terrestre', offset: [0, 0] },
    NavalSonar:  { glyph: '◆', label: currentLang === 'en' ? 'Naval' : 'Naval', offset: [10, -8] },
    AirRadar:    { glyph: '▲', label: currentLang === 'en' ? 'Air' : 'Aérea', offset: [-10, -10] },
  };
  for (const c of contacts) {
    const pos = radarBlipPosition(c);
    if (!pos || !viewport.point(pos)) continue;
    if (c.air_only && !activeAirRadarSensors.some(sensor => haversineKm(sensor.pos, pos) <= sensor.radiusKm)) continue;
    const key = `${c.province}|${c.next_province ?? ''}|${c.signature}`;
    seen.add(key);
    const meta = sigMeta[c.signature] || sigMeta.GroundRadar;
    const provName = state.provinces?.[c.province]?.name || `#${c.province}`;
    const tip = currentLang === 'en'
      ? `RADAR CONTACT (${meta.label}) · ${provName} · Unidentified force (click for details)`
      : `CONTATO DE RADAR (${meta.label}) · ${provName} · Força não identificada (clique para detalhes)`;
    let rec = radarBlipMarkers.get(key);
    if (!rec) {
      const el = document.createElement('div');
      el.className = `radar-blip sig-${c.signature}`;
      el.innerHTML = `<span class="rb-ring"></span><span class="rb-core">${meta.glyph}</span>`;
      el.title = tip;
      el.addEventListener('click', ev => {
        ev.stopPropagation();
        const cur = rec.contact || c;
        const curPos = rec.pos || pos;
        if (selArmy != null && orderMode !== 'idle') {
          onProvince(cur.province);
        } else {
          openRadarContactCard(cur, curPos);
        }
      });
      const marker = new maplibregl.Marker({ element: el, anchor: 'center', offset: meta.offset })
        .setLngLat(pos)
        .addTo(map);
      rec = { marker, el, contact: c, pos };
      radarBlipMarkers.set(key, rec);
    } else {
      rec.contact = c;
      rec.pos = pos;
      rec.el.title = tip;
      rec.marker.setLngLat(pos);
    }
  }
  for (const [key, rec] of radarBlipMarkers) {
    if (!seen.has(key)) {
      rec.marker.remove();
      radarBlipMarkers.delete(key);
    }
  }
}

function onArmyClick(armyId, groupIds = [armyId]) {
  const army = state?.armies?.[armyId];
  if (!army) return;
  if (orderMode === 'missile' && missileFromProv != null) {
    if (selArmy == null) {
      onProvince(army.location);
      return;
    }
    if (isAlliedOrSelf(army.owner)) return;
    send({ type: 'LaunchGuidedMissile', army: selArmy, target_army: armyId });
    orderMode = 'idle';
    missileFromProv = null;
    clearOrderPreview();
    render();
    return;
  }
  if (army.owner !== me()) {
    if (selArmy != null && orderMode !== 'idle') { onProvince(army.location); return; }
    selArmy = army.id;
    selArmyGroup = [army.id];
    selProv = null;
    selCountryIso = null;
    orderMode = 'idle';
    routeWaypoints = [];
    checkedUnits.clear();
    if (!isMobileViewport()) setActiveTab('army', false);
    render();
    return;
  }
  selArmy = army.id;
  selArmyGroup = groupIds.filter(id => {
    const grouped = state?.armies?.[id];
    return grouped && grouped.owner === army.owner && armyDomain(grouped) === armyDomain(army);
  });
  selProv = null;
  selCountryIso = null;
  orderMode = 'idle';
  routeWaypoints = [];
  checkedUnits.clear();
  if (!isMobileViewport()) setActiveTab('army', false);
  render();
}

function renderDiplomacy() {
  const box = $('diplomacy');
  const myId = me();
  const query = ($('dipSearch')?.value || '').trim().toLowerCase();
  const others = Object.values(state.players).filter(p => p.id !== myId && (!query || p.name.toLowerCase().includes(query)));

  const isAllied = id => state.alliances.some(([a, b]) => (a === myId && b === id) || (b === myId && a === id));
  const incoming = id => state.alliance_proposals.some(([a, b]) => a === id && b === myId);
  const outgoing = id => state.alliance_proposals.some(([a, b]) => a === myId && b === id);

  // Ordena aliados e propostas no topo, seguidos pelas maiores potências em Pontos de Vitória.
  const rankDip = p => (isAllied(p.id) ? 0 : (incoming(p.id) || outgoing(p.id)) ? 1 : 2);
  others.sort((a, b) => rankDip(a) - rankDip(b) || (b.victory_points || 0) - (a.victory_points || 0) || a.id - b.id);

  const dipSig = JSON.stringify([
    currentLang,
    myId,
    query,
    others.map(p => [p.id, p.name, p.victory_points || 0, isAllied(p.id) ? 1 : 0, incoming(p.id) ? 1 : 0, outgoing(p.id) ? 1 : 0]),
  ]);
  if (dipSig === lastDipSig) return;
  lastDipSig = dipSig;

  box.replaceChildren();
  if (!others.length) { box.textContent = query ? t('noMatchingNation') : t('noOtherPlayers'); return; }

  others.forEach(p => {
    const row = document.createElement('div');
    row.className = 'dip-row';
    const left = document.createElement('span');
    left.className = 'row';
    const fl = flagHtmlForPlayer(p.id, 'sm');
    if (fl) left.innerHTML = fl;
    const nameEl = document.createElement('span');
    nameEl.textContent = p.name;
    const pill = document.createElement('span');
    if (isAllied(p.id)) { pill.className = 'pill ally'; pill.textContent = t('ally'); }
    else if (incoming(p.id) || outgoing(p.id)) { pill.className = 'pill prop'; pill.textContent = t('proposal'); }
    else { pill.className = 'pill war'; pill.textContent = t('war'); }
    left.appendChild(nameEl);
    left.appendChild(pill);
    row.appendChild(left);

    const actions = document.createElement('span');
    actions.className = 'row';
    if (isAllied(p.id)) {
      const b = document.createElement('button');
      b.className = 'danger sm'; b.textContent = t('btnBreak');
      b.onclick = () => send({ type: 'BreakAlliance', target: p.id });
      actions.appendChild(b);
    } else if (incoming(p.id)) {
      const b = document.createElement('button');
      b.className = 'primary sm'; b.textContent = t('btnAccept');
      b.onclick = () => send({ type: 'AcceptAlliance', from: p.id });
      actions.appendChild(b);
    } else if (outgoing(p.id)) {
      const b = document.createElement('button');
      b.className = 'sm'; b.textContent = t('btnCancel');
      b.onclick = () => send({ type: 'BreakAlliance', target: p.id });
      actions.appendChild(b);
    } else {
      const b = document.createElement('button');
      b.className = 'sm'; b.textContent = t('btnPropose');
      b.onclick = () => send({ type: 'ProposeAlliance', target: p.id });
      actions.appendChild(b);
    }
    row.appendChild(actions);
    box.appendChild(row);
  });
}


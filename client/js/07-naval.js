// ===== Navios: ancoragem no litoral =====
// A província costeira tem o centróide em terra; navios ancoram no ponto do litoral voltado
// para a zona de mar, para que não pareçam navegar por cima da terra.
const COAST_MAX_SEA_SAMPLES = 400;
// Vértice a menos disso (graus) de um vértice de província terrestre vizinha é divisa, não costa.
const COAST_BORDER_EPS_DEG = 0.1;
const coastPointCache = new Map();
const coastalVertexCache = new Map();

// Vértices da província que ficam na costa (longe de qualquer divisa com províncias terrestres).
function coastalVertices(landId) {
  if (coastalVertexCache.has(landId)) return coastalVertexCache.get(landId);
  const own = provVertices[landId] || [];
  const nbs = worldGraph[landId] || worldGraph[String(landId)] || [];
  const border = nbs.filter(n => !isSeaProvince(n)).flatMap(n => provVertices[n] || []);
  const eps2 = COAST_BORDER_EPS_DEG ** 2;
  const coastal = own.filter(v => !border.some(w => (v[0] - w[0]) ** 2 + (v[1] - w[1]) ** 2 <= eps2));
  const result = coastal.length ? coastal : own;
  coastalVertexCache.set(landId, result);
  return result;
}

function outerRingVertices(geometry) {
  if (!geometry) return [];
  const polys = geometry.type === 'Polygon' ? [geometry.coordinates]
    : geometry.type === 'MultiPolygon' ? geometry.coordinates : [];
  const out = [];
  for (const poly of polys) {
    if (poly && poly[0]) out.push(...poly[0]);
  }
  return out;
}

function isSeaProvince(pid) {
  return Boolean(state?.provinces?.[pid]?.is_sea || provMeta[pid]?.isSea);
}

function isNavyArmy(army) {
  const ids = army?.units || [];
  return ids.length > 0 && ids.every(uid => state?.units?.[uid]?.kind === 'Navy');
}

// Ponto de ancoragem do navio entre a província costeira e a zona de mar `seaId`.
function coastPoint(landId, seaId) {
  const key = `${landId}>${seaId}`;
  if (coastPointCache.has(key)) return coastPointCache.get(key);
  // Preferência: ponto na água junto à costa, calculado offline pelo gerador do mapa.
  const baked = provCoast[landId]?.[seaId]?.water;
  if (Array.isArray(baked) && baked.length === 2) {
    coastPointCache.set(key, baked);
    return baked;
  }
  const land = coastalVertices(landId);
  const sea = provVertices[seaId] || [];
  let best = centroids[landId] || null;
  if (land.length && sea.length) {
    const stride = Math.max(1, Math.ceil(sea.length / COAST_MAX_SEA_SAMPLES));
    let bestD = Infinity;
    for (const lv of land) {
      for (let j = 0; j < sea.length; j += stride) {
        const sv = sea[j];
        const d = (lv[0] - sv[0]) ** 2 + (lv[1] - sv[1]) ** 2;
        if (d < bestD) { bestD = d; best = lv; }
      }
    }
  }
  coastPointCache.set(key, best);
  return best;
}

function firstSeaNeighbor(pid) {
  const nbs = worldGraph[pid] || worldGraph[String(pid)] || [];
  return nbs.find(isSeaProvince) ?? null;
}

// Ponto do mapa onde o exército é desenhado em `pid`; `via` é a província vizinha do trecho.
function armyAnchor(pid, via, navy) {
  const c = centroids[pid];
  if (!navy || !c || isSeaProvince(pid)) return c;
  const sea = via != null && isSeaProvince(via) ? via : firstSeaNeighbor(pid);
  return sea != null ? coastPoint(pid, sea) : c;
}

// ===== Navios: traçados marítimos reais =====
// data/sea-routes.json (tools/sea_routes.py): "mar-vizinho" -> [[lon, lat], ...], orientado a
// partir da zona de mar; entre duas zonas de mar a chave começa pelo menor id.
let seaRoutes = {};
let landRoutes = {};
const navyLegCache = new Map();

function seaRouteBetween(a, b) {
  const aSea = isSeaProvince(a);
  const bSea = isSeaProvince(b);
  if (!aSea && !bSea) return null;
  const forward = aSea && (!bSea || a < b);
  const line = seaRoutes[forward ? `${a}-${b}` : `${b}-${a}`];
  if (!Array.isArray(line) || line.length < 2) return null;
  return forward ? line : line.slice().reverse();
}

// Longitudes contínuas ao longo da linha (sem o salto de 360° no antimeridiano).
function unwrapLine(line) {
  const out = [];
  for (const [x, y] of line) {
    let lon = x;
    const prev = out.length ? out[out.length - 1][0] : lon;
    while (lon - prev > 180) lon -= 360;
    while (prev - lon > 180) lon += 360;
    out.push([lon, y]);
  }
  return out;
}

function wrapLonLat([lon, lat]) {
  return [((lon + 540) % 360) - 180, lat];
}

// Traçado terrestre cadastrado em qualquer sentido.
function landRouteBetween(a, b) {
  const from = provMeta[a]?.iso, to = provMeta[b]?.iso;
  if (!from || !to) return null;
  return landRoutes[`${from}-${to}`] || landRoutes[`${to}-${from}`]?.slice().reverse() || null;
}

// Pontos do trecho entre as âncoras do mapa.
function armyLeg(a, b, navy) {
  const from = armyAnchor(a, b, navy);
  const to = armyAnchor(b, a, navy);
  if (!from || !to) return null;
  if (!navy) return landRouteBetween(a, b) || [from, to];
  const key = `${a}>${b}`;
  if (!navyLegCache.has(key)) {
    const route = seaRouteBetween(a, b);
    navyLegCache.set(key, unwrapLine(route ? [from, ...route.slice(1, -1), to] : [from, to]));
  }
  return navyLegCache.get(key);
}

// Linha de um caminho naval inteiro (trechos concatenados).
function navyPathLine(path) {
  if (path.length < 2) return [armyAnchor(path[0], null, true)].filter(Boolean);
  const out = [];
  for (let i = 1; i < path.length; i++) {
    const leg = armyLeg(path[i - 1], path[i], true);
    if (leg) out.push(...(out.length ? leg.slice(1) : leg));
  }
  return unwrapLine(out);
}

// Ponto a `frac` do comprimento da linha, o segmento em que cai e o resto da linha depois dele.
function alongLine(line, frac) {
  const cum = [0];
  for (let i = 1; i < line.length; i++) {
    const [x0, y0] = line[i - 1];
    const [x1, y1] = line[i];
    const k = Math.cos(((y0 + y1) / 2) * Math.PI / 180);
    cum.push(cum[i - 1] + Math.hypot((x1 - x0) * k, y1 - y0));
  }
  const target = cum[cum.length - 1] * Math.max(0, Math.min(1, frac));
  let i = 1;
  while (i < line.length - 1 && cum[i] < target) i++;
  const seg = cum[i] - cum[i - 1];
  const t = seg > 0 ? (target - cum[i - 1]) / seg : 0;
  const a = line[i - 1];
  const b = line[i];
  return { pos: [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], from: a, to: b, rest: line.slice(i) };
}

// Fração já percorrida do trecho atual (ticks do servidor + fração do tick em andamento).
function armyMoveFraction(army, now) {
  const mv = army.movement;
  const total = Math.max(1, mv.ticks_total || mv.ticks_left || 1);
  const left = Math.max(0, mv.ticks_left || 0);
  const elapsedTicks = Math.max(0, total - left);
  const loading = ['Embarking', 'Disembarking'].includes(army.amphibious?.state);
  const subTick = army.paused || matchPaused || loading ? 0 : Math.max(0, Math.min(0.98, (now - lastTickAt) / Math.max(50, matchTickMs)));
  return Math.max(0, Math.min(1, (elapsedTicks + subTick) / total));
}

function patrolOrbitBearing(army) {
  return ((Number(state?.tick || 0) % 120) * 3 + army.id * 47) % 360;
}

function getArmyPosition(army, now) {
  const mv = army.movement;
  const navy = usesSeaMovementLine(army);
  const next = mv && mv.path && mv.path.length ? mv.path[0] : null;
  if (army.amphibious?.state === 'Embarking') return armyAnchor(army.location, next, true);
  if (army.amphibious?.state === 'Disembarking') return armyAnchor(army.location, army.previous_location, true);
  const flightPoint = army.air_mission?.point?.map(n => n / 1e6);
  const from = (army.air_mission?.returning && flightPoint) || army.air_mission?.leg_origin?.map(n => n / 1e6) || armyAnchor(army.location, next, navy);
  if (airMissionLoiters(army.air_mission) && !army.air_mission.returning && next == null) {
    const center = flightPoint || centroids[army.air_mission.target] || from;
    if (!center) return from || null;
    const tankVision = state?.config?.units?.Tank?.vision_range ?? 2;
    const envelope = state?.config?.air_intercept_radius_km || Infinity;
    const base = centroids[army.air_mission.home_base];
    const roomKm = base ? Math.max(0, armyAirMissionRangeKm(army) - Math.ceil(haversineKm(base, center))) : Infinity;
    const orbitKm = Math.min(Math.max(1, tankVision) * 112, envelope, roomKm);
    return wrapLonLat(destinationKm(center, orbitKm, patrolOrbitBearing(army)));
  }
  if (next == null) return from || null;
  const to = (!army.air_mission?.returning && flightPoint) || armyAnchor(next, army.location, navy);
  if (!from || !to) return from || to || null;
  const frac = armyMoveFraction(army, now);
  if (navy || !armyHasOnlyAircraft(army)) {
    const leg = armyLeg(army.location, next, navy);
    const point = leg && alongLine(leg, frac);
    if (point) return wrapLonLat(point.pos);
  }
  return interpLonLat(from, to, frac);
}

// Navio de transporte de tropas definido pelo servidor (config.transport_ship_id).
function transportShipId() { return state?.config?.transport_ship_id; }

function armyUsesTransport(army) {
  return Boolean(army?.amphibious && army.amphibious.state !== 'OnLand');
}

function usesSeaMovementLine(army) {
  return isNavyArmy(army) || army.amphibious?.state === 'TransportShip';
}

function armyHasOnlyAircraft(army) {
  const units = (army?.units || []).map(uid => state?.units?.[uid]).filter(Boolean);
  return units.length > 0 && units.every(unit => unit.kind === 'Aircraft');
}

// Converte o ponto clicado na rota em trecho + progresso. O servidor mantém a
// unidade em movimento até esse ponto e então pausa sem alterar sua posição.
function routeStopAtPoint(army, lngLat) {
  const mv = army?.movement;
  if (!mv?.path?.length || !map) return null;
  const now = performance.now();
  const currentFraction = armyMoveFraction(army, now);
  const routePoints = [getArmyPosition(army, now)];
  for (const pid of mv.path) routePoints.push(armyAnchor(pid, null, false));
  if (routePoints.some(point => !point)) return null;

  const click = map.project([lngLat.lng, lngLat.lat]);
  let best = null;
  for (let i = 0; i < routePoints.length - 1; i++) {
    const a = map.project(routePoints[i]);
    const b = map.project(routePoints[i + 1]);
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const len2 = dx * dx + dy * dy;
    const local = len2 > 0
      ? Math.max(0, Math.min(1, ((click.x - a.x) * dx + (click.y - a.y) * dy) / len2))
      : 0;
    const px = a.x + dx * local;
    const py = a.y + dy * local;
    const distance2 = (click.x - px) ** 2 + (click.y - py) ** 2;
    if (!best || distance2 < best.distance2) best = { legIndex: i, local, distance2 };
  }
  if (!best) return null;
  const progress = best.legIndex === 0
    ? currentFraction + best.local * (1 - currentFraction)
    : best.local;
  const from = routePoints[best.legIndex];
  const to = routePoints[best.legIndex + 1];
  return { legIndex: best.legIndex, progress, coordinate: [from[0] + (to[0] - from[0]) * best.local, from[1] + (to[1] - from[1]) * best.local] };
}

function clearRouteStopPreview() {
  const src = map?.getSource('route-stop-preview');
  if (src) src.setData({ type: 'FeatureCollection', features: [] });
}

function currentRoadPoint(army, lngLat) {
  const next = army?.movement?.path?.[0];
  if (next == null || armyHasOnlyAircraft(army) || isNavyArmy(army)) return null;
  const point = pointOnRoad(army.location, next, lngLat);
  if (!point || point.distance2 > 100) return null;
  return { ...point, reverse: point.progress < armyMoveFraction(army, performance.now()) };
}

function orderCurrentRoadPoint(army, lngLat) {
  const point = currentRoadPoint(army, lngLat);
  if (!point) return false;
  const progress = Math.round(point.progress * 1000);
  send(point.reverse
    ? { type: 'ReverseArmyToPoint', army: army.id, progress_per_mille: progress }
    : { type: 'SetArmyRouteStop', army: army.id, leg_index: 0, progress_per_mille: progress });
  clearRouteStopPreview();
  return true;
}

function showRouteStopPreview(army, lngLat) {
  const target = routeStopAtPoint(army, lngLat);
  const src = map?.getSource('route-stop-preview');
  if (!target || !src) return null;
  src.setData({ type: 'FeatureCollection', features: [{ type: 'Feature', properties: {}, geometry: { type: 'Point', coordinates: target.coordinate } }] });
  return target;
}

function showCoordinateStopPreview(coordinate) {
  const src = map?.getSource('route-stop-preview');
  if (!src || !coordinate) return;
  src.setData({ type: 'FeatureCollection', features: [{ type: 'Feature', properties: {}, geometry: { type: 'Point', coordinates: coordinate } }] });
}

function previewRoutePoint(feature, lngLat) {
  const coords = feature?.geometry?.coordinates;
  if (!Array.isArray(coords) || coords.length < 2 || !map) return null;
  const click = map.project([lngLat.lng, lngLat.lat]);
  let best = null;
  for (let i = 0; i < coords.length - 1; i++) {
    const a = map.project(coords[i]);
    const b = map.project(coords[i + 1]);
    const dx = b.x - a.x, dy = b.y - a.y;
    const len2 = dx * dx + dy * dy;
    const local = len2 > 0 ? Math.max(0, Math.min(1, ((click.x - a.x) * dx + (click.y - a.y) * dy) / len2)) : 0;
    const distance2 = (click.x - (a.x + dx * local)) ** 2 + (click.y - (a.y + dy * local)) ** 2;
    if (!best || distance2 < best.distance2) best = { legIndex: i, local, distance2 };
  }
  if (!best) return null;
  const from = coords[best.legIndex], to = coords[best.legIndex + 1];
  return { legIndex: best.legIndex, progress: best.local, distance2: best.distance2,
    coordinate: [from[0] + (to[0] - from[0]) * best.local, from[1] + (to[1] - from[1]) * best.local] };
}

function scheduleRouteStop(army, lngLat) {
  const target = routeStopAtPoint(army, lngLat);
  if (!target) return;
  send({
    type: 'SetArmyRouteStop',
    army: army.id,
    leg_index: target.legIndex,
    progress_per_mille: Math.max(0, Math.min(1000, Math.round(target.progress * 1000))),
  });
  clearRouteStopPreview();
}

function isAlliedOrSelf(ownerId) {
  const myId = me();
  if (ownerId === myId) return true;
  return state.alliances.some(([a, b]) => (a === myId && b === ownerId) || (b === myId && a === ownerId));
}

const MAP_CURSOR_CLASSES = ['cursor-move', 'cursor-attack', 'cursor-retreat', 'cursor-recon', 'cursor-blocked'];
function setMapCursorClass(cls) {
  if (!map) return;
  const cv = map.getCanvas();
  if (!cv) return;
  for (const c of MAP_CURSOR_CLASSES) cv.classList.remove(c);
  if (cls) {
    cv.style.cursor = '';
    cv.classList.add(cls);
  }
}

let maritimePreviewArmyId = null;

function setMaritimePreviewArmy(id) {
  if (maritimePreviewArmyId === id) return;
  maritimePreviewArmyId = id;
  updateRoutesAndPositions(performance.now());
}

function clearOrderPreview() {
  setGuidedMissileReticle(null);
  setMaritimePreviewArmy(null);
  hoverProvId = null;
  hoverPoint = null;
  const tip = $('orderPreviewTip');
  if (tip) tip.style.display = 'none';
  setMapCursorClass('');
  if (map && mapReady) {
    map.getCanvas().style.cursor = '';
    const src = map.getSource('preview-route');
    if (src) src.setData({ type: 'FeatureCollection', features: [] });
  }
}

function armyHasKind(army, kind) {
  return (army.units || []).some(uid => state?.units?.[uid]?.kind === kind);
}
function armyDomain(army) {
  const units = (army?.units || []).map(uid => state?.units?.[uid]).filter(Boolean);
  if (units.length && units.every(u => u.kind === 'Aircraft')) return 'air';
  if (units.length && units.every(u => u.kind === 'Navy')) return 'naval';
  return 'land';
}
function selectedArmyIds() {
  const primary = state?.armies?.[selArmy];
  if (!primary) return [];
  const domain = armyDomain(primary);
  const ids = (selArmyGroup.length ? selArmyGroup : [selArmy])
    .filter(id => {
      const army = state?.armies?.[id];
      return army && army.owner === primary.owner && armyDomain(army) === domain;
    });
  return ids.includes(selArmy) ? ids : [selArmy];
}
function armyAirAttackRangeKm(army) {
  let maxRange = 0;
  for (const uid of (army?.units || [])) {
    const u = state?.units?.[uid];
    if (!u || u.kind !== 'Aircraft') continue;
    const defId = state?.unit_definitions?.[uid];
    const st = (defId && state?.config?.unit_definitions?.[defId]?.stats) || state?.config?.units?.[u.kind] || {};
    const rng = Number(st.attack_range_km || 0);
    if (rng > maxRange) maxRange = rng;
  }
  return maxRange;
}
function armyAirMissionRangeKm(army, _isStrike = false) {
  let flightRange = 0;
  for (const uid of (army?.units || [])) {
    const u = state?.units?.[uid];
    if (!u || u.kind !== 'Aircraft') continue;
    const defId = state?.unit_definitions?.[uid];
    const st = (defId && state?.config?.unit_definitions?.[defId]?.stats) || state?.config?.units?.[u.kind] || {};
    flightRange = Math.max(flightRange, Number(st.flight_range_km || 0));
  }
  if (flightRange > 0) return flightRange;
  // Compatibilidade com partidas e tropas anteriores ao campo de autonomia.
  const atk = armyAirAttackRangeKm(army);
  const cfgMax = Number(state?.config?.air_mission_max_km || 2500);
  return Math.max(atk, cfgMax);
}
function provinceHasAlliedAirbase(provinceId) {
  const p = state?.provinces?.[provinceId];
  return Boolean(p && !p.is_sea && p.owner != null && isAlliedOrSelf(p.owner) && p.buildings?.Airbase?.hp > 0);
}
function airTransferTarget(provinceId, lngLat) {
  if (state?.armies?.[selArmy]?.air_mission || !provinceHasAlliedAirbase(provinceId) || !centroids[provinceId]) return false;
  if (!lngLat) return true;
  const base = map.project(centroids[provinceId]);
  const cursor = map.project(lngLat);
  return Math.hypot(base.x - cursor.x, base.y - cursor.y) <= 14;
}
function armyCanLaunchAirMission(army, target) {
  return !airMissionBlockReason(army, target);
}
function airMissionBlockReason(army, target) {
  if (!army || !armyIsPureAir(army)) return 'AirUnitRequired';
  if (Number(army.refuel_ticks_left || 0) > 0) return 'AircraftRefueling';
  if (army.air_mission) return army.air_mission.sortie ? null : 'AircraftOnMission';
  if (army.location === target) return 'AirTargetIsBase';
  if (!(state?.provinces?.[army.location]?.buildings?.Airbase?.hp > 0)) return 'AirbaseRequired';
  return null;
}
function armyIsPureNavy(army) {
  const us = (army.units || []).map(uid => state?.units?.[uid]).filter(Boolean);
  return us.length > 0 && us.every(u => u.kind === 'Navy');
}
// Patrulha e Interceptação permanecem em órbita sobre o alvo (mesmo combustível de órbita no servidor).
function airMissionLoiters(mission) {
  return mission?.kind === 'Patrol' || mission?.kind === 'Intercept';
}
/** Estado de interceptação de uma patrulha/interceptador em missão, ou `null`. */
function airInterceptStatus(army) {
  const mission = army?.air_mission;
  const radiusKm = state?.config?.air_intercept_radius_km ?? 0;
  if (!airMissionLoiters(mission) || mission.returning || radiusKm <= 0) return null;
  const cooldown = Number(mission.intercept_cooldown_ticks || 0);
  return {
    ready: cooldown === 0,
    label: cooldown === 0 ? t('interceptReady') : t('interceptCooldown', { n: cooldown }),
    detail: `${fmtNum(radiusKm)} km · ${t('orbitFuel', { n: Number(mission.patrol_fuel_ticks || 0) })}`,
  };
}
function paintAirInterceptStatus(el, status) {
  el.classList.toggle('cooldown', !status.ready);
  el.replaceChildren();
  const label = document.createElement('span');
  label.textContent = status.label;
  const detail = document.createElement('span');
  detail.className = 'muted';
  detail.textContent = status.detail;
  el.append(label, detail);
}
function armyBombingRadiusKm(army) {
  if (!armyIsPureAir(army)) return 0;
  const radii = army.units.map(id => state.config?.unit_definitions?.[state.unit_definitions?.[id]]?.stats?.bombing_radius_km
    ?? state.config?.units?.Aircraft?.bombing_radius_km ?? 0);
  return radii.every(radius => radius > 0) ? Math.max(...radii) : 0;
}

function armyIsPureAir(army) {
  const us = (army.units || []).map(uid => state?.units?.[uid]).filter(Boolean);
  return us.length > 0 && us.every(u => u.kind === 'Aircraft');
}
function armyIsInCombatClient(army) {
  if (!state?.armies) return false;
  return Object.values(state.armies).some(o =>
    o.id !== army.id && o.location === army.location && o.owner !== army.owner && !isAlliedOrSelf(o.owner)
  );
}

function bfsGraphDist(startId, targetId, maxHops = 12) {
  if (startId === targetId) return 0;
  const seen = new Set([startId]);
  const q = [[startId, 0]];
  let head = 0;
  while (head < q.length) {
    const [u, d] = q[head++];
    if (d >= maxHops) continue;
    const nbs = worldGraph[u] || worldGraph[String(u)] || [];
    for (const v of nbs) {
      if (v === targetId) return d + 1;
      if (!seen.has(v)) { seen.add(v); q.push([v, d + 1]); }
    }
  }
  return Infinity;
}

function computePreviewPath(army, fromId, toId) {
  if (fromId === toId) return { path: [fromId], ticks: 0, score: 0, amphibious: false };
  const pureNavy = armyIsPureNavy(army);
  const pureAir = armyIsPureAir(army);
  const targetIsSea = Boolean(state?.provinces?.[toId]?.is_sea || provMeta[toId]?.isSea);
  if (pureNavy && !targetIsSea) return null;

  const speed = Math.max(1, armySpeedKmPerHour(army));
  const ignoreTerrain = armyAllAirOrNavy(army);
  const terrainsCfg = state?.config?.terrains || {};
  const timeScale = Math.max(1, state?.config?.travel_time_scale || 1);
  const embarkCost = Math.max(1, state?.config?.embark_ticks ?? 1800);
  const waterCostPct = !pureNavy && !pureAir ? Math.max(100, state?.config?.land_route_water_cost_pct ?? 300) : 100;

  // Dijkstra ponderado pelo tempo real em ticks (igual ao game-core)
  const dist = new Map([[fromId, 0]]);
  const travel = new Map([[fromId, 0]]);
  const prev = new Map();
  const visited = new Set();
  const pq = [[0, fromId]];

  while (pq.length) {
    let bestIdx = 0;
    for (let i = 1; i < pq.length; i++) if (pq[i][0] < pq[bestIdx][0]) bestIdx = i;
    const [d, u] = pq[bestIdx];
    pq[bestIdx] = pq[pq.length - 1];
    pq.pop();
    if (visited.has(u)) continue;
    visited.add(u);
    if (u === toId) break;

    const uSea = Boolean(state?.provinces?.[u]?.is_sea || provMeta[u]?.isSea);
    const nbs = worldGraph[u] || worldGraph[String(u)] || [];
    for (const v of nbs) {
      if (visited.has(v)) continue;
      const vSea = Boolean(state?.provinces?.[v]?.is_sea || provMeta[v]?.isSea);
      if (pureNavy && !vSea) continue;
      const cA = centroids[u], cB = centroids[v];
      let step = 1;
      if (cA && cB) {
        const km = haversineKm(cA, cB);
        const tKey = state?.provinces?.[v]?.terrain || provMeta[v]?.terrain || 'Plains';
        const mult = (ignoreTerrain || vSea) ? 100 : (terrainsCfg[tKey]?.move_cost_percent || 100);
        const effKm = Math.ceil((km * mult) / 100);
        step = Math.max(1, Math.ceil((effKm * timeScale) / speed));
      }
      if (!pureNavy && !pureAir && uSea !== vSea) {
        step += embarkCost;
      }
      const nd = d + (uSea || vSea ? Math.ceil(step * waterCostPct / 100) : step);
      if (nd < (dist.get(v) ?? Infinity)) {
        dist.set(v, nd);
        travel.set(v, travel.get(u) + step);
        prev.set(v, u);
        pq.push([nd, v]);
      }
    }
  }
  if (!dist.has(toId)) return null;
  const path = [];
  let cur = toId;
  let amphibious = false;
  while (cur != null) {
    path.push(cur);
    if (!pureNavy && !pureAir && (state?.provinces?.[cur]?.is_sea || provMeta[cur]?.isSea)) amphibious = true;
    cur = prev.get(cur);
  }
  path.reverse();
  return { path, ticks: travel.get(toId), score: dist.get(toId), amphibious };
}

function buildReticleFeatures(coord, color) {
  if (!coord || !map) return [];
  const scale = Math.pow(2, 3 - map.getZoom());
  const inner = 0.22 * scale;
  const outer = 0.62 * scale;
  const [x, y] = coord;
  const segs = [
    [[x, y + inner], [x, y + outer]],
    [[x, y - inner], [x, y - outer]],
    [[x + inner, y], [x + outer, y]],
    [[x - inner, y], [x - outer, y]],
  ];
  return segs.map(coordinates => ({
    type: 'Feature',
    properties: { role: 'reticle', color },
    geometry: { type: 'LineString', coordinates },
  }));
}

function localRoadDestination(army, pt) {
  const from = centroids[army.location];
  if (!from || !pt) return null;
  const cursor = map.unproject(pt);
  let nearest = null;
  for (const id of worldGraph[army.location] || []) {
    const to = centroids[id];
    if (!to || isSeaProvince(id)) continue;
    const point = previewRoutePoint({ geometry: { coordinates: [from, to] } }, cursor);
    if (!point || point.progress <= 0.001 || point.progress >= 1 || point.distance2 > 144) continue;
    if (!nearest || point.distance2 < nearest.distance2) nearest = { id, distance2: point.distance2 };
  }
  if (!nearest) return null;
  const path = computePreviewPath(army, army.location, nearest.id);
  return path?.path.length === 2 ? nearest.id : null;
}

function pointOnRoad(from, to, cursor) {
  const coords = armyLeg(from, to, false);
  const point = previewRoutePoint({ geometry: { coordinates: coords } }, cursor);
  if (!point || coords.length <= 2) return point;
  const distances = coords.slice(1).map(([x, y], index) => {
    const [x0, y0] = coords[index];
    return Math.hypot((x - x0) * Math.cos((y + y0) * Math.PI / 360), y - y0);
  });
  const total = distances.reduce((sum, km) => sum + km, 0);
  const before = distances.slice(0, point.legIndex).reduce((sum, km) => sum + km, 0);
  return { ...point, progress: total ? (before + distances[point.legIndex] * point.progress) / total : 0 };
}

function roadSection(from, to, start, end) {
  const line = armyLeg(from, to, false);
  if (!line) return [];
  const first = alongLine(line, Math.min(start, end));
  const last = alongLine(line, Math.max(start, end));
  const points = [first.pos, ...first.rest.slice(0, first.rest.length - last.rest.length), last.pos];
  return start <= end ? points : points.reverse();
}

function roadUnderCursor(pt) {
  if (!pt || !map.getLayer('net-land-line')) return null;
  const radius = 12;
  const cursor = map.unproject(pt);
  const edges = map.queryRenderedFeatures([[pt.x - radius, pt.y - radius], [pt.x + radius, pt.y + radius]], { layers: ['net-land-line'] });
  let nearest = null;
  for (const edge of edges) {
    const from = Number(edge.properties.from), to = Number(edge.properties.to);
    if (!centroids[from] || !centroids[to]) continue;
    const point = pointOnRoad(from, to, cursor);
    if (!point || point.distance2 > radius * radius) continue;
    if (point.progress <= 0.05) {
      point.progress = 0;
      point.coordinate = centroids[from];
    } else if (point.progress >= 0.95) {
      point.progress = 1;
      point.coordinate = centroids[to];
    }
    if (!nearest || point.distance2 < nearest.distance2) nearest = { from, to, ...point };
  }
  return nearest;
}

function previewRoadFromArmy(army, road) {
  const now = performance.now();
  const start = getArmyPosition(army, now);
  if (!start) return null;
  const next = army.movement?.path?.[0];
  const current = army.location;
  const fraction = next == null ? 0 : armyMoveFraction(army, now);
  if ((road.from === current && road.to === next) || (road.to === current && road.from === next)) {
    const stop = road.from === current ? road.progress : 1 - road.progress;
    return { coords: roadSection(current, next, fraction, stop), ticks: Math.abs(fraction - stop) * army.movement.ticks_total };
  }
  if (next != null && isSeaProvince(next)) return null;
  const starts = next == null ? [[current, 0]] : [
    [next, (1 - fraction) * army.movement.ticks_total],
    [current, fraction * army.movement.ticks_total],
  ];
  let best = null;
  for (const [anchor, remaining] of starts) {
    for (const [entry, exit, partial] of [[road.from, road.to, road.progress], [road.to, road.from, 1 - road.progress]]) {
      const path = computePreviewPath(army, anchor, entry);
      if (!path) continue;
      const approach = remaining + estimateArmyLegTicks(army, entry, exit) * partial;
      const score = approach + path.score;
      if (best && best.score <= score) continue;
      const leg = next == null ? [start] : roadSection(current, next, fraction, anchor === next ? 1 : 0);
      best = { score, ticks: approach + path.ticks, coords: [...leg, ...amphibiousPathLine(path.path).slice(1), ...roadSection(entry, exit, 0, partial).slice(1)] };
    }
  }
  return best;
}

function amphibiousPathLine(path) {
  const coords = [centroids[path[0]]];
  for (let i = 1; i < path.length; i++) {
    const from = path[i - 1], to = path[i];
    const bySea = isSeaProvince(from) || isSeaProvince(to);
    const leg = armyLeg(from, to, bySea);
    if (leg) coords.push(...(bySea ? leg : leg.slice(1)));
    if (bySea && !isSeaProvince(to)) coords.push(centroids[to]);
  }
  return unwrapLine(coords.filter(Boolean));
}

function activeAmphibiousLine(army, position, now) {
  const movement = army.movement;
  const coords = [position];
  let from = army.location;
  for (const [index, to] of movement.path.entries()) {
    const bySea = isSeaProvince(from) || isSeaProvince(to);
    const leg = armyLeg(from, to, bySea);
    if (!leg) break;
    const at = index === 0 ? armyMoveFraction(army, now) : 0;
    const current = alongLine(leg, at);
    const stop = movement.stop;
    if (stop?.from === from && stop.to === to) {
      const end = alongLine(leg, stop.progress_per_mille / 1000);
      if (end && current) coords.push(...leg.slice(leg.length - current.rest.length, leg.length - end.rest.length), end.pos);
      break;
    }
    const remaining = index === 0 ? current?.rest : leg;
    if (remaining) coords.push(...remaining);
    if (bySea && !isSeaProvince(to) && centroids[to]) coords.push(centroids[to]);
    from = to;
  }
  return unwrapLine(coords);
}

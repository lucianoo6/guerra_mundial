function getUnitScale() {
  if (!map) return 1;
  const z = map.getZoom();
  // Três níveis legíveis: mapa-múndi (~0.62), continente (~0.88), regional (~1.12)
  return Math.max(0.58, Math.min(1.15, 0.42 + z * 0.15)) * (settings.unitScale || 1);
}

function updateUnitZoom() {
  const s = getUnitScale();
  $('map').style.setProperty('--u-scale', s.toFixed(3));
  if (state && mapReady) renderArmies();
}

function haversineKm(a, b) {
  const toRad = d => (d * Math.PI) / 180;
  const dLat = toRad(b[1] - a[1]);
  const dLon = toRad(b[0] - a[0]);
  const lat1 = toRad(a[1]), lat2 = toRad(b[1]);
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(lat1) * Math.cos(lat2) * Math.sin(dLon / 2) ** 2;
  return Math.max(1, Math.round(6371 * 2 * Math.atan2(Math.sqrt(h), Math.sqrt(Math.max(0, 1 - h)))));
}

function armySpeedKmPerHour(army) {
  let minSpeed = Infinity;
  const unitsCfg = state?.config?.units || {};
  for (const uid of army.units || []) {
    const u = state.units[uid];
    if (!u) continue;
    const sp = unitsCfg[u.kind]?.speed_km_per_hour || unitsCfg[u.kind]?.speed_km_per_tick || 150;
    if (sp < minSpeed) minSpeed = sp;
  }
  return Number.isFinite(minSpeed) ? minSpeed : 150;
}

function armyAllAirOrNavy(army) {
  const units = (army.units || []).map(uid => state.units[uid]).filter(Boolean);
  return units.length > 0 && units.every(u => u.kind === 'Aircraft' || u.kind === 'Navy');
}

function estimateArmyEtaTicks(army) {
  const mv = army?.movement;
  if (!mv || !mv.path || !mv.path.length) return 0;
  if (mv.stop) {
    let stopLeg = -1;
    if (mv.stop.from === army.location && mv.path[0] === mv.stop.to) stopLeg = 0;
    else {
      for (let i = 1; i < mv.path.length; i++) {
        if (mv.path[i - 1] === mv.stop.from && mv.path[i] === mv.stop.to) { stopLeg = i; break; }
      }
    }
    if (stopLeg === 0) {
      const total = Math.max(1, mv.ticks_total || mv.ticks_left || 1);
      const elapsed = Math.max(0, total - (mv.ticks_left || 0));
      const targetElapsed = Math.ceil(total * Math.max(0, Math.min(1, (mv.stop.progress_per_mille || 0) / 1000)));
      return Math.max(0, targetElapsed - elapsed);
    }
    if (stopLeg > 0) {
      let untilStop = Math.max(0, mv.ticks_left || 0);
      for (let leg = 1; leg < stopLeg; leg++) untilStop += estimateArmyLegTicks(army, mv.path[leg - 1], mv.path[leg]);
      const stopLegTicks = estimateArmyLegTicks(army, mv.path[stopLeg - 1], mv.path[stopLeg]);
      return untilStop + Math.ceil(stopLegTicks * Math.max(0, Math.min(1, (mv.stop.progress_per_mille || 0) / 1000)));
    }
  }
  let total = Math.max(0, mv.ticks_left || 0);
  for (let i = 0; i + 1 < mv.path.length; i++) {
    total += estimateArmyLegTicks(army, mv.path[i], mv.path[i + 1]);
  }
  return total;
}

function estimateArmyLegTicks(army, from, to) {
  const cA = centroids[from], cB = centroids[to];
  if (!cA || !cB) return 1;
  const speed = Math.max(1, armySpeedKmPerHour(army));
  const ignoreTerrain = armyAllAirOrNavy(army);
  const terrainsCfg = state?.config?.terrains || {};
  const timeScale = Math.max(1, state?.config?.travel_time_scale || 1);
  const km = haversineKm(cA, cB);
  const tKey = state.provinces[to]?.terrain || provMeta[to]?.terrain || 'Plains';
  const mult = ignoreTerrain ? 100 : (terrainsCfg[tKey]?.move_cost_percent || 100);
  return Math.max(1, Math.ceil((Math.ceil((km * mult) / 100) * timeScale) / speed));
}

function formatEta(ticks) {
  if (!ticks || ticks <= 0) return '0s';
  const secs = Math.max(1, Math.ceil((ticks * matchTickMs) / 1000));
  if (secs < 60) return `${secs}s`;
  if (secs < 3600) {
    const m = Math.floor(secs / 60);
    const s = secs % 60;
    return s > 0 ? `${m}m ${String(s).padStart(2, '0')}s` : `${m}m`;
  }
  if (secs < 86400) {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return m > 0 ? `${h}h ${String(m).padStart(2, '0')}m` : `${h}h`;
  }
  const d = Math.floor(secs / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  return h > 0 ? `${d}d ${String(h).padStart(2, '0')}h` : `${d}d`;
}

function interpLonLat(from, to, frac) {
  let dlon = to[0] - from[0];
  if (dlon > 180) dlon -= 360;
  else if (dlon < -180) dlon += 360;
  let lon = from[0] + dlon * frac;
  if (lon > 180) lon -= 360;
  else if (lon < -180) lon += 360;
  return [lon, from[1] + (to[1] - from[1]) * frac];
}

let salvoFrame = null;
const visibleSalvoFlights = new Map();

function salvoCoordinates([from, to, progress]) {
  const start = centroids[from], end = centroids[to];
  return start && end ? interpLonLat(start, end, progress / 1000) : null;
}

function renderSalvoTraces(now) {
  salvoFrame = null;
  const source = map?.getSource('salvo-traces');
  if (!source) return;
  const features = [];
  const confirmedTick = state?.tick ?? 0;
  const tick = confirmedTick + (matchPaused ? 0 : Math.max(0, now - lastTickAt) / matchTickMs);
  if (!state) visibleSalvoFlights.clear();
  for (const salvo of state?.salvos || []) {
    const key = JSON.stringify(salvo);
    if (!visibleSalvoFlights.has(key)) visibleSalvoFlights.set(key, { salvo, tick: confirmedTick });
  }
  for (const [key, flight] of visibleSalvoFlights) {
    const { salvo } = flight;
    if (confirmedTick >= salvo.impact_tick) {
      visibleSalvoFlights.delete(key);
      continue;
    }
    const [from, to] = salvo.coordinates?.map(point => point.map(value => value / 1e6))
      ?? [salvoCoordinates(salvo.from), salvoCoordinates(salvo.to)];
    // Um pacote atrasado não faz o projétil voltar nem sumir antes do impacto confirmado.
    flight.tick = Math.min(salvo.impact_tick - 0.1, Math.max(flight.tick, tick));
    const progress = Math.max(0, (flight.tick - salvo.launch_tick) / Math.max(1, salvo.impact_tick - salvo.launch_tick));
    if (!from || !to) continue;
    const start = map.project(from), end = map.project(to);
    const dx = end.x - start.x, dy = end.y - start.y;
    const distance = Math.hypot(dx, dy);
    if (distance < 2) continue;
    const ux = dx / distance, uy = dy / distance;
    const length = Math.min(18, distance / 3);
    const front = length + progress * (distance - length);
    // A rajada inteira viaja com traços de tamanho fixo em pixels.
    for (const lane of [-1, 0, 1]) {
      const lateral = lane * 3;
      const head = front - Math.abs(lane) * length / 3;
      const point = along => map.unproject([
        start.x + along * ux - lateral * uy,
        start.y + along * uy + lateral * ux,
      ]).toArray();
      features.push({ type: 'Feature', properties: {}, geometry: { type: 'LineString',
        coordinates: [point(head - length * (lane === 0 ? 1 : 2 / 3)), point(head)],
      } });
    }
  }
  source.setData({ type: 'FeatureCollection', features });
  if (!matchPaused && visibleSalvoFlights.size > 0) {
    salvoFrame = requestAnimationFrame(renderSalvoTraces);
  }
}


// Folga para os sprites nas bordas e pequenas mudanças da câmera entre atualizações.
const TACTICAL_VIEW_MARGIN = 0.12;
const TACTICAL_EARTH_RADIUS_KM = 6371;

function tacticalViewport() {
  const bounds = map.getBounds();
  const west = bounds.getWest();
  const east = bounds.getEast();
  const width = east >= west ? east - west : east + 360 - west;
  const center = west + width / 2;
  const halfWidth = width * (0.5 + TACTICAL_VIEW_MARGIN);
  const south = bounds.getSouth();
  const north = bounds.getNorth();
  const padding = (north - south) * TACTICAL_VIEW_MARGIN;
  const relativeLon = lon => ((lon - center + 180) % 360 + 360) % 360 - 180;

  const intersects = (midLon, lonRadius, minLat, maxLat) =>
    maxLat >= south - padding && minLat <= north + padding
      && Math.abs(relativeLon(midLon)) <= halfWidth + lonRadius;

  return {
    point: ([lon, lat]) => intersects(lon, 0, lat, lat),
    circle: ([lon, lat], km) => {
      const angular = Math.max(0, km) / TACTICAL_EARTH_RADIUS_KM;
      const latRadius = angular * 180 / Math.PI;
      const lonRadius = Math.abs(lat) + latRadius >= 90
        ? 180 : Math.asin(Math.min(1, Math.sin(angular) / Math.cos(lat * Math.PI / 180))) * 180 / Math.PI;
      return intersects(lon, lonRadius, lat - latRadius, lat + latRadius);
    },
    line: coords => coords.some(([lon, lat], i) => {
      if (i === 0) return false;
      const [prevLon, prevLat] = coords[i - 1];
      const span = relativeLon(lon - prevLon + center);
      return intersects(prevLon + span / 2, Math.abs(span) / 2,
        Math.min(prevLat, lat), Math.max(prevLat, lat));
    }),
  };
}

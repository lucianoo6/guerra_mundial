function buildTerrainLegend() {
  const el = $('terrainLegend');
  el.replaceChildren();
  Object.entries(TERRAIN_INFO).forEach(([key, info]) => {
    const lblText = terrainLabel(key);
    const item = document.createElement('div');
    item.className = 'leg-item';
    item.title = `${lblText}: ${t('defShort')} ${info.def}, ${t('movShort')} ${info.mov}`;
    const sw = document.createElement('span');
    sw.className = 'leg-swatch';
    sw.style.background = info.color;
    const lbl = document.createElement('span');
    lbl.textContent = `${lblText} (${info.def})`;
    item.appendChild(sw);
    item.appendChild(lbl);
    el.appendChild(item);
  });
}

async function init() {
  $('icoMoney').innerHTML = RESOURCE_ICONS.Money;
  $('icoMetal').innerHTML = RESOURCE_ICONS.Metal;
  $('icoOil').innerHTML = RESOURCE_ICONS.Oil;
  applyStaticI18n();

  const [geo, countriesGeo, graphData, landRoutesData, routesData] = await Promise.all([
    fetch('/world.geojson').then(r => r.json()),
    fetch('/countries.geojson').then(r => r.json()).catch(() => ({ type: 'FeatureCollection', features: [] })),
    fetch('/world-graph.json').then(r => r.json()).catch(() => ({})),
    fetch('/land-routes.json').then(r => r.json()).catch(() => ({})),
    fetch('/sea-routes.json').then(r => r.json()).catch(err => {
      console.warn('traçados marítimos indisponíveis; navios em linha reta', err);
      return {};
    }),
  ]);
  worldGraph = graphData || {};
  landRoutes = landRoutesData || {};
  seaRoutes = routesData && typeof routesData === 'object' ? routesData : {};

  const landGeo = { type: 'FeatureCollection', features: [] };
  const seaGeo = { type: 'FeatureCollection', features: [] };
  geo.features.forEach(f => {
    const p = f.properties;
    centroids[p.id] = [p.cx, p.cy];
    provVertices[p.id] = outerRingVertices(f.geometry);
    if (p.coast && typeof p.coast === 'object') provCoast[p.id] = p.coast;
    const isSea = Boolean(p.is_sea || p.terrain === 'Sea');
    provMeta[p.id] = {
      name: p.name,
      iso: p.iso,
      country: p.country || p.iso,
      terrain: p.terrain || 'Plains',
      isSea,
      isRoadJunction: Boolean(p.road_junction),
      seaKind: isSea ? (p.sea_kind || 'ocean') : null,
    };
    if (p.road_junction) return;
    if (isSea) seaGeo.features.push(f);
    else landGeo.features.push(f);
  });
  countryMeta = (countriesGeo.features || []).map(f => ({
    iso: f.properties.iso,
    name: f.properties.name,
    cx: f.properties.cx,
    cy: f.properties.cy,
    area: f.properties.area || 0,
  })).sort((a, b) => b.area - a.area);

  if (typeof maplibregl === 'undefined') {
    $('mapHud').textContent = t('mapLibError');
    await refreshAccount();
    await refreshMatches();
    return;
  }

  map = new maplibregl.Map({
    container: 'map',
    style: {
      version: 8,
      sources: {},
      layers: [{ id: 'bg', type: 'background', paint: { 'background-color': '#091420' } }],
    },
    center: [-56, -24],
    zoom: 3.0,
    minZoom: 1.2,
    maxZoom: 8,
    renderWorldCopies: false,
    attributionControl: false,
  });

  map.on('load', () => {
    const ocean = makeOceanGridImage();
    map.addImage('ocean-grid', ocean, { pixelRatio: 1 });
    map.setPaintProperty('bg', 'background-pattern', 'ocean-grid');

    const relief = makeSmoothReliefImage();
    map.addImage('land-relief', relief, { pixelRatio: 2 });

    map.addSource('satellite-lowres', {
      type: 'raster',
      tiles: ['https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}'],
      tileSize: 256,
      maxzoom: 5,
      attribution: 'Tiles © Esri — World Imagery (Low-Res)',
    });
    map.addLayer({
      id: 'satellite-base',
      type: 'raster',
      source: 'satellite-lowres',
      paint: {
        'raster-resampling': 'linear',
        'raster-saturation': -0.20,
        'raster-brightness-max': 0.88,
        'raster-contrast': 0.10,
      },
    });

    map.addSource('sea', { type: 'geojson', data: seaGeo, promoteId: 'id' });
    map.addSource('prov', { type: 'geojson', data: landGeo, promoteId: 'id' });
    map.addSource('countries', { type: 'geojson', data: countriesGeo });

    // 0) Waypoints marítimos (Abordagem C — nós costeiros, estreitos e alto-mar)
    map.addLayer({
      id: 'sea-fill',
      type: 'fill',
      source: 'sea',
      paint: {
        'fill-color': ['case', ['boolean', ['feature-state', 'visible'], false], '#0ea5e9', '#0a1c30'],
        'fill-opacity': ['case', ['boolean', ['feature-state', 'visible'], false], 0.14, 0.24],
      },
    });
    map.addLayer({
      id: 'sea-line',
      type: 'line',
      source: 'sea',
      paint: {
        'line-color': [
          'match', ['get', 'sea_kind'],
          'choke', 'rgba(250, 204, 21, 0.55)',
          'coastal', 'rgba(56, 189, 248, 0.34)',
          'rgba(56, 189, 248, 0.20)',
        ],
        'line-width': ['match', ['get', 'sea_kind'], 'choke', 1.2, 0.75],
        'line-dasharray': [2.5, 2.5],
      },
    });
    map.addLayer({
      id: 'sea-sel',
      type: 'line',
      source: 'sea',
      paint: { 'line-color': '#38bdf8', 'line-width': 2.0 },
      filter: ['==', ['get', 'id'], -1],
    });

    // 1) Camada de terreno transparente para exibir o relevo real (hillshade) por baixo
    map.addLayer({
      id: 'prov-terrain',
      type: 'fill',
      source: 'prov',
      paint: {
        'fill-color': [
          'match', ['get', 'terrain'],
          'Forest',   TERRAIN_INFO.Forest.color,
          'Jungle',   TERRAIN_INFO.Jungle.color,
          'Desert',   TERRAIN_INFO.Desert.color,
          'Mountain', TERRAIN_INFO.Mountain.color,
          'Tundra',   TERRAIN_INFO.Tundra.color,
          TERRAIN_INFO.Plains.color,
        ],
        'fill-opacity': 0.0,
      },
    });
    // 2) Relevo procedural desligado (substituído pelo hillshade topográfico real)
    map.addLayer({
      id: 'prov-relief',
      type: 'fill',
      source: 'prov',
      paint: { 'fill-pattern': 'land-relief', 'fill-opacity': 0.0 },
    });
    // 3) Sobreposição tática (próprio, conquista, aliado, inimigo) preservando o satélite por baixo
    map.addLayer({
      id: 'prov-fill',
      type: 'fill',
      source: 'prov',
      paint: {
        'fill-color': ['coalesce', ['feature-state', 'color'], '#000000'],
        'fill-opacity': ['coalesce', ['feature-state', 'ownerOpacity'], 0.0],
      },
    });
    // 4) Fog of War limpo sobre territórios fora de visão
    map.addLayer({
      id: 'prov-fog',
      type: 'fill',
      source: 'prov',
      paint: {
        'fill-color': '#010308',
        'fill-opacity': ['coalesce', ['feature-state', 'fogOpacity'], 0.0],
      },
    });
    // 4b) Cobertura real de radar enviada pelo servidor (`province.radar`), província a província.
    const radarCoverageOpacity = 0.12;
    for (const radarSource of ['prov', 'sea']) {
      map.addLayer({
        id: `${radarSource}-radar`,
        type: 'fill',
        source: radarSource,
        paint: {
          'fill-color': '#34d399',
          'fill-opacity': ['case', ['>', ['coalesce', ['feature-state', 'radar'], 0], 0], radarCoverageOpacity, 0],
        },
      });
    }

    // Halo de visão das tropas que avançam em território hostil/desconhecido (com degradê radial + brilho suave).
    map.addSource('unit-radar', { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
    map.addLayer({
      id: 'unit-radar-glow',
      type: 'fill',
      source: 'unit-radar',
      filter: ['!=', ['get', 'role'], 'rim'],
      paint: {
        'fill-color': ['match', ['get', 'sensor'], 'station', '#fde68a', 'aircraft', '#34d399', 'aircraft-ring', '#34d399', 'air-range', '#7dd3fc', '#7dd3fc'],
        'fill-opacity': ['coalesce', ['get', 'fillOpacity'], 0.04],
      },
    });
    map.addLayer({
      id: 'unit-radar-halo',
      type: 'line',
      source: 'unit-radar',
      filter: ['==', ['get', 'role'], 'rim'],
      paint: {
        'line-color': ['match', ['get', 'sensor'], 'station', '#fbbf24', 'aircraft', '#4ade80', 'air-range', '#38bdf8', '#38bdf8'],
        'line-width': ['match', ['get', 'sensor'], 'air-range', 9.0, 'station', 7.0, 6.0],
        'line-blur': ['match', ['get', 'sensor'], 'air-range', 7.0, 5.0],
        'line-opacity': ['match', ['get', 'sensor'], 'air-range', 0.42, 'aircraft', 0.36, 0.28],
      },
    });
    map.addLayer({
      id: 'unit-radar-line',
      type: 'line',
      source: 'unit-radar',
      filter: ['any',
        ['all', ['==', ['get', 'role'], 'rim'], ['!=', ['get', 'sensor'], 'station']],
        ['==', ['get', 'sensor'], 'aircraft-ring'],
      ],
      paint: {
        'line-color': ['match', ['get', 'sensor'], 'aircraft', '#86efac', 'aircraft-ring', '#86efac', 'air-range', '#e0f2fe', '#bae6fd'],
        'line-width': ['match', ['get', 'sensor'], 'air-range', 1.8, 'aircraft-ring', 0.8, 1.3],
        'line-opacity': ['match', ['get', 'sensor'], 'air-range', 0.88, 'aircraft-ring', 0.34, 'aircraft', 0.88, 0.78],
      },
    });
    // Estação de Radar: anel dourado tracejado (distingue claramente zona de blips de radar vs. visão visual sólida)
    map.addLayer({
      id: 'unit-radar-station-line',
      type: 'line',
      source: 'unit-radar',
      filter: ['any',
        ['all', ['==', ['get', 'role'], 'rim'], ['==', ['get', 'sensor'], 'station']],
        ['==', ['get', 'sensor'], 'station-ring'],
      ],
      paint: {
        'line-color': '#fde68a',
        'line-width': ['match', ['get', 'sensor'], 'station-ring', 0.8, 1.5],
        'line-dasharray': [5, 4],
        'line-opacity': ['match', ['get', 'sensor'], 'station-ring', 0.36, 0.85],
      },
    });
    // Raio de interceptação das patrulhas aéreas (vermelho tracejado; esmaece durante a recarga).
    map.addLayer({
      id: 'air-intercept-line',
      type: 'line',
      source: 'unit-radar',
      filter: ['==', ['get', 'role'], 'intercept'],
      paint: {
        'line-color': '#f87171',
        'line-width': 1.4,
        'line-dasharray': [2, 3],
        'line-opacity': ['case', ['boolean', ['get', 'ready'], true], 0.85, 0.35],
      },
    });
    map.addSource('air-radar-sweep', { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
    map.addLayer({
      id: 'air-radar-sweep-fill',
      type: 'fill',
      source: 'air-radar-sweep',
      paint: { 'fill-color': '#22c55e', 'fill-opacity': ['coalesce', ['get', 'opacity'], 0.2] },
    });
    map.addLayer({
      id: 'air-radar-sweep-edge',
      type: 'line',
      source: 'air-radar-sweep',
      paint: { 'line-color': '#86efac', 'line-width': ['coalesce', ['get', 'lineWidth'], 1.0], 'line-opacity': ['coalesce', ['get', 'lineOpacity'], 0.6] },
    });
    // 5) Fronteiras finas de províncias (legíveis sobre vegetação e deserto)
    map.addLayer({
      id: 'prov-line',
      type: 'line',
      source: 'prov',
      paint: { 'line-color': 'rgba(226, 232, 240, 0.22)', 'line-width': 0.8 },
    });
    // 6) Fronteiras grossas de países (casing escuro + linha clara nítida)
    map.addLayer({
      id: 'country-casing',
      type: 'line',
      source: 'countries',
      paint: { 'line-color': 'rgba(4, 9, 15, 0.85)', 'line-width': ['interpolate', ['linear'], ['zoom'], 1.2, 1.5, 5, 3.0] },
    });
    map.addLayer({
      id: 'country-line',
      type: 'line',
      source: 'countries',
      paint: { 'line-color': 'rgba(226, 232, 240, 0.62)', 'line-width': ['interpolate', ['linear'], ['zoom'], 1.2, 0.8, 5, 1.4] },
    });
    // 6.5) Silhueta da malha de rotas terrestres, costeiras (anfíbias) e rotas oceânicas reais (marnet)
    const netFeatures = [];
    const seenEdges = new Set();
    const pushSplitLine = (pts, props) => {
      let seg = [];
      for (let i = 0; i < pts.length; i++) {
        const pt = wrapLonLat(pts[i]);
        if (seg.length && Math.abs(pt[0] - seg[seg.length - 1][0]) > 180) {
          if (seg.length >= 2) {
            netFeatures.push({ type: 'Feature', properties: props, geometry: { type: 'LineString', coordinates: seg } });
          }
          seg = [pt];
        } else {
          seg.push(pt);
        }
      }
      if (seg.length >= 2) {
        netFeatures.push({ type: 'Feature', properties: props, geometry: { type: 'LineString', coordinates: seg } });
      }
    };
    for (const rawId in worldGraph) {
      const a = Number(rawId);
      const cA = centroids[a];
      if (!cA) continue;
      const aSea = Boolean(provMeta[a]?.isSea);
      netFeatures.push({
        type: 'Feature',
        properties: { role: 'node', kind: aSea ? 'sea' : (provMeta[a]?.isRoadJunction ? 'junction' : 'land'), seaKind: provMeta[a]?.seaKind || '' },
        geometry: { type: 'Point', coordinates: cA },
      });
      const nbs = worldGraph[rawId] || [];
      for (const b of nbs) {
        if (a >= b) continue;
        const cB = centroids[b];
        if (!cB) continue;
        const key = `${a}-${b}`;
        if (seenEdges.has(key)) continue;
        seenEdges.add(key);
        const bSea = Boolean(provMeta[b]?.isSea);
        const kind = (aSea && bSea) ? 'sea' : ((aSea || bSea) ? 'amphib' : 'land');
        if (kind === 'sea' || kind === 'amphib') {
          const routed = seaRouteBetween(a, b);
          if (routed && routed.length >= 2) {
            const isCoastalLane = kind === 'sea' && (
              provMeta[a]?.seaKind !== 'ocean' || provMeta[b]?.seaKind !== 'ocean'
            );
            pushSplitLine(routed, { role: 'edge', kind, lane: isCoastalLane ? 'coastal' : 'ocean' });
            continue;
          }
          if (kind === 'amphib') {
            const landId = aSea ? b : a;
            const seaId = aSea ? a : b;
            const cp = coastPoint(landId, seaId);
            if (cp && Math.abs(cp[0] - centroids[seaId][0]) <= 180) {
              pushSplitLine([cp, centroids[seaId]], { role: 'edge', kind, lane: 'coastal' });
              continue;
            }
          }
        }
        if (kind === 'land') {
          const road = landRouteBetween(a, b);
          if (road) {
            pushSplitLine(road, { role: 'edge', kind, lane: 'ocean', from: a, to: b });
            continue;
          }
        }
        // Evita linhas retas cruzando o globo no antimeridiano (±180°)
        if (Math.abs(cA[0] - cB[0]) > 180) continue;
        netFeatures.push({
          type: 'Feature',
          properties: { role: 'edge', kind, lane: 'ocean', from: a, to: b },
          geometry: { type: 'LineString', coordinates: [cA, cB] },
        });
      }
    }
    map.addSource('world-network', {
      type: 'geojson',
      data: { type: 'FeatureCollection', features: netFeatures },
    });
    // Rotas terrestres (casing escuro + silhueta clara sutil)
    map.addLayer({
      id: 'net-land-casing',
      type: 'line',
      source: 'world-network',
      filter: ['all', ['==', ['get', 'role'], 'edge'], ['==', ['get', 'kind'], 'land']],
      paint: {
        'line-color': 'rgba(4, 9, 15, 0.48)',
        'line-width': ['interpolate', ['linear'], ['zoom'], 1.8, 1.2, 5, 2.8],
        'line-opacity': ['interpolate', ['linear'], ['zoom'], 1.5, 0.0, 2.5, 0.55, 4.5, 0.85],
      },
    });
    map.addLayer({
      id: 'net-land-line',
      type: 'line',
      source: 'world-network',
      filter: ['all', ['==', ['get', 'role'], 'edge'], ['==', ['get', 'kind'], 'land']],
      paint: {
        'line-color': 'rgba(226, 232, 240, 0.26)',
        'line-width': ['interpolate', ['linear'], ['zoom'], 1.8, 0.7, 5, 1.4],
        'line-opacity': ['interpolate', ['linear'], ['zoom'], 1.5, 0.0, 2.5, 0.65, 4.5, 0.95],
      },
    });
    // Rotas anfíbias / embarque costeiro (tracejado âmbar sutil)
    map.addLayer({
      id: 'net-amphib-line',
      type: 'line',
      source: 'world-network',
      filter: ['all', ['==', ['get', 'role'], 'edge'], ['==', ['get', 'kind'], 'amphib']],
      paint: {
        'line-color': 'rgba(245, 158, 11, 0.34)',
        'line-width': ['interpolate', ['linear'], ['zoom'], 1.5, 0.8, 5, 1.5],
        'line-dasharray': [2, 2.5],
        'line-opacity': ['interpolate', ['linear'], ['zoom'], 1.4, 0.15, 2.6, 0.7, 4.5, 0.95],
      },
    });
    // Rotas oceânicas / corredores marítimos costeiros e oceânicos (marnet)
    map.addLayer({
      id: 'net-sea-line',
      type: 'line',
      source: 'world-network',
      filter: ['all', ['==', ['get', 'role'], 'edge'], ['==', ['get', 'kind'], 'sea']],
      paint: {
        'line-color': [
          'case',
          ['==', ['get', 'lane'], 'coastal'], 'rgba(56, 189, 248, 0.44)',
          'rgba(56, 189, 248, 0.24)',
        ],
        'line-width': [
          'interpolate', ['linear'], ['zoom'],
          1.2, ['case', ['==', ['get', 'lane'], 'coastal'], 1.1, 0.8],
          5, ['case', ['==', ['get', 'lane'], 'coastal'], 2.0, 1.4],
        ],
        'line-dasharray': [4, 3.5],
        'line-opacity': ['interpolate', ['linear'], ['zoom'], 1.2, 0.42, 2.8, 0.82, 5, 0.98],
      },
    });
    // Nós sutis de entroncamento (estradas, rotas costeiras, estreitos e alto-mar)
    map.addLayer({
      id: 'net-nodes',
      type: 'circle',
      source: 'world-network',
      filter: ['==', ['get', 'role'], 'node'],
      paint: {
        'circle-radius': [
          'case',
          ['==', ['get', 'seaKind'], 'choke'], 3.8,
          ['==', ['get', 'seaKind'], 'coastal'], 2.8,
          ['==', ['get', 'kind'], 'sea'], 2.4,
          ['==', ['get', 'kind'], 'junction'], 2.8,
          1.8,
        ],
        'circle-color': [
          'case',
          ['==', ['get', 'seaKind'], 'choke'], 'rgba(250, 204, 21, 0.85)',
          ['==', ['get', 'seaKind'], 'coastal'], 'rgba(56, 189, 248, 0.72)',
          ['==', ['get', 'kind'], 'sea'], 'rgba(56, 189, 248, 0.48)',
          ['==', ['get', 'kind'], 'junction'], 'rgba(226, 232, 240, 0.85)',
          'rgba(226, 232, 240, 0.36)',
        ],
        'circle-stroke-color': 'rgba(4, 9, 15, 0.75)',
        'circle-stroke-width': 0.9,
        'circle-opacity': ['interpolate', ['linear'], ['zoom'], 1.6, ['case', ['==', ['get', 'kind'], 'sea'], 0.55, 0.0], 2.8, 0.85, 5, 0.98],
      },
    });
    // 7) Destaque do país selecionado e da província selecionada
    map.addLayer({
      id: 'country-sel',
      type: 'line',
      source: 'countries',
      paint: { 'line-color': '#38bdf8', 'line-width': 2.4, 'line-opacity': 0.9 },
      filter: ['==', ['get', 'iso'], ''],
    });
    map.addLayer({
      id: 'prov-sel-fill',
      type: 'fill',
      source: 'prov',
      paint: { 'fill-color': '#f59e0b', 'fill-opacity': 0.16 },
      filter: ['==', ['get', 'id'], -1],
    });
    map.addLayer({
      id: 'prov-sel',
      type: 'line',
      source: 'prov',
      paint: { 'line-color': '#f59e0b', 'line-width': 2.2 },
      filter: ['==', ['get', 'id'], -1],
    });
    // 8) Rotas pontilhadas de movimento visível (J1)
    map.addSource('routes', { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
    map.addLayer({
      id: 'route-casing',
      type: 'line',
      source: 'routes',
      filter: ['==', ['geometry-type'], 'LineString'],
      paint: {
        'line-color': 'rgba(4, 9, 15, 0.85)',
        'line-width': ['case', ['boolean', ['get', 'selected'], false], 5.0, 3.6],
      },
    });
    map.addLayer({
      id: 'route-lines',
      type: 'line',
      source: 'routes',
      filter: ['==', ['geometry-type'], 'LineString'],
      paint: {
        'line-color': ['get', 'color'],
        'line-width': ['case', ['boolean', ['get', 'selected'], false], 2.8, 2.0],
        'line-dasharray': [2.2, 1.8],
        'line-opacity': 0.95,
      },
    });
    map.addLayer({
      id: 'route-hit',
      type: 'line',
      source: 'routes',
      filter: ['all', ['==', ['geometry-type'], 'LineString'], ['==', ['get', 'selected'], true]],
      paint: { 'line-color': 'rgba(0,0,0,0.01)', 'line-width': 20 },
    });
    map.addLayer({
      id: 'route-dest',
      type: 'circle',
      source: 'routes',
      filter: ['==', ['geometry-type'], 'Point'],
      paint: {
        'circle-radius': ['case', ['boolean', ['get', 'selected'], false], 5, 3.6],
        'circle-color': ['get', 'color'],
        'circle-stroke-color': '#080e16',
        'circle-stroke-width': 1.5,
      },
    });
    map.addSource('route-stop-preview', { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
    map.addSource('salvo-traces', { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
    const salvoColor = getComputedStyle(document.documentElement).getPropertyValue('--salvo-trace').trim();
    map.addLayer({
      id: 'salvo-traces-glow', type: 'line', source: 'salvo-traces',
      layout: { 'line-cap': 'round' },
      paint: { 'line-color': salvoColor, 'line-width': 8, 'line-blur': 4, 'line-opacity': 0.65 },
    });
    map.addLayer({
      id: 'salvo-traces', type: 'line', source: 'salvo-traces',
      layout: { 'line-cap': 'round' },
      paint: { 'line-color': salvoColor, 'line-width': 3 },
    });
    map.addLayer({
      id: 'route-stop-preview-ring', type: 'circle', source: 'route-stop-preview',
      paint: { 'circle-radius': 10, 'circle-color': 'rgba(251,191,36,0.22)', 'circle-stroke-color': '#fbbf24', 'circle-stroke-width': 2.5 },
    });
    map.addLayer({
      id: 'route-stop-preview-dot', type: 'circle', source: 'route-stop-preview',
      paint: { 'circle-radius': 3.5, 'circle-color': '#fff7cc', 'circle-stroke-color': '#111827', 'circle-stroke-width': 1.5 },
    });
    // 9) Prévia interativa do trajeto e mira no hover antes de clicar
    map.addSource('preview-route', { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
    map.addLayer({
      id: 'preview-casing',
      type: 'line',
      source: 'preview-route',
      filter: ['==', ['get', 'role'], 'path'],
      paint: {
        'line-color': 'rgba(4, 9, 15, 0.85)',
        'line-width': 5.2,
      },
    });
    map.addLayer({
      id: 'preview-line',
      type: 'line',
      source: 'preview-route',
      filter: ['==', ['get', 'role'], 'path'],
      paint: {
        'line-color': ['get', 'color'],
        'line-width': 3.4,
        'line-dasharray': [2.8, 1.6],
        'line-opacity': 1,
      },
    });
    map.addLayer({
      id: 'preview-free-hit',
      type: 'line',
      source: 'preview-route',
      filter: ['all', ['==', ['get', 'role'], 'path'], ['==', ['get', 'freeStop'], true]],
      paint: { 'line-color': 'rgba(0,0,0,0.01)', 'line-width': 22 },
    });
    map.addLayer({
      id: 'preview-reticle-casing',
      type: 'line',
      source: 'preview-route',
      filter: ['==', ['get', 'role'], 'reticle'],
      paint: {
        'line-color': 'rgba(4, 9, 15, 0.9)',
        'line-width': 3.6,
      },
    });
    map.addLayer({
      id: 'preview-reticle',
      type: 'line',
      source: 'preview-route',
      filter: ['==', ['get', 'role'], 'reticle'],
      paint: {
        'line-color': ['get', 'color'],
        'line-width': 1.8,
        'line-opacity': 0.95,
      },
    });
    map.addLayer({
      id: 'preview-target-ring',
      type: 'circle',
      source: 'preview-route',
      filter: ['==', ['get', 'role'], 'target'],
      paint: {
        'circle-radius': ['case', ['boolean', ['get', 'isAttack'], false], 11, 7],
        'circle-color': ['get', 'color'],
        'circle-opacity': 0.14,
        'circle-stroke-color': ['get', 'color'],
        'circle-stroke-width': 2.0,
      },
    });
    map.addLayer({
      id: 'preview-target-dot',
      type: 'circle',
      source: 'preview-route',
      filter: ['==', ['get', 'role'], 'target'],
      paint: {
        'circle-radius': 3.0,
        'circle-color': ['get', 'color'],
        'circle-stroke-color': '#040910',
        'circle-stroke-width': 1.2,
      },
    });

    map.on('click', 'route-hit', e => {
      if (map.queryRenderedFeatures(e.point, { layers: ['preview-free-hit'] }).length) return;
      const armyId = Number(e.features?.[0]?.properties?.armyId);
      const army = state?.armies?.[armyId];
      if (!army || army.owner !== me() || armyId !== selArmy || !army.movement?.path?.length || armyHasOnlyAircraft(army)) return;
      if (e.originalEvent) e.originalEvent.__routeStopHandled = true;
      if (orderCurrentRoadPoint(army, e.lngLat)) return;
      if (e.features?.[0]?.properties?.reverse) {
        const target = previewRoutePoint(e.features[0], e.lngLat);
        const currentProgress = Math.max(0, Math.min(1, Number(e.features[0].properties.currentProgress) || 0));
        if (target) send({ type: 'ReverseArmyToPoint', army: armyId, progress_per_mille: Math.round(target.progress * currentProgress * 1000) });
        clearRouteStopPreview();
        return;
      }
      scheduleRouteStop(army, e.lngLat);
    });
    map.on('mousemove', 'preview-free-hit', e => {
      const feature = e.features?.[0];
      if (feature?.properties?.roadFrom != null) return;
      const target = previewRoutePoint(feature, e.lngLat);
      if (!target) return;
      map.getCanvas().style.cursor = 'crosshair';
      showCoordinateStopPreview(target.coordinate);
      $('mapHud').textContent = 'Clique na linha para mandar a tropa parar neste ponto.';
    });
    map.on('mouseleave', 'preview-free-hit', () => { clearRouteStopPreview(); });
    map.on('click', 'preview-free-hit', e => {
      const feature = e.features?.[0];
      const road = feature?.properties;
      if (road?.roadFrom != null) {
        if (e.originalEvent) e.originalEvent.__routeStopHandled = true;
        const armyId = Number(road.armyId);
        const point = roadUnderCursor(e.point);
        const from = point?.from ?? Number(road.roadFrom);
        const to = point?.to ?? Number(road.roadTo);
        const progress = point ? Math.round(point.progress * 1000) : Number(road.roadProgress);
        const ids = selectedArmyIds().includes(armyId) ? selectedArmyIds() : [armyId];
        ids.forEach(army => send({ type: 'MoveArmyToRoadPoint', army, from, to, progress_per_mille: progress }));
        orderMode = 'idle';
        clearOrderPreview();
        clearRouteStopPreview();
        render();
        return;
      }
      const target = previewRoutePoint(feature, e.lngLat);
      const armyId = Number(feature?.properties?.armyId);
      const targetProvince = Number(feature?.properties?.targetId);
      if (!target || !Number.isFinite(armyId) || !Number.isFinite(targetProvince)) return;
      if (e.originalEvent) e.originalEvent.__routeStopHandled = true;
      if (feature?.properties?.seaDestination) {
        const ids = selectedArmyIds().includes(armyId) ? selectedArmyIds() : [armyId];
        ids.forEach(army => send({ type: 'MoveArmy', army, to: targetProvince }));
        orderMode = 'idle';
        clearOrderPreview();
        clearRouteStopPreview();
        render();
        return;
      }
      const roadArmy = state?.armies?.[armyId];
      const roadPoint = currentRoadPoint(roadArmy, e.lngLat);
      if (roadArmy?.owner === me() && roadPoint && roadPoint.progress > 0.005 && roadPoint.progress < 0.995
          && orderCurrentRoadPoint(roadArmy, e.lngLat)) {
        clearOrderPreview();
        return;
      }
      if (feature?.properties?.reversePreview) {
        const rawProgress = Math.max(0, Math.min(1, Number(feature.properties.rawCurrentProgress) || 0));
        const clickedOriginalProgress = rawProgress * (1 - target.progress);
        const armyIds = selectedArmyIds().includes(armyId) ? selectedArmyIds() : [armyId];
        armyIds.forEach(id => send({ type: 'ReverseArmyToPoint', army: id, progress_per_mille: Math.round(clickedOriginalProgress * 1000) }));
        orderMode = 'idle';
        clearOrderPreview();
        clearRouteStopPreview();
        render();
        return;
      }
      const isFinalAttack = Boolean(feature?.properties?.isAttack)
        && target.legIndex >= feature.geometry.coordinates.length - 2
        && target.progress >= 0.985;
      if (isFinalAttack) {
        const armyIds = selectedArmyIds().includes(armyId) ? selectedArmyIds() : [armyId];
        armyIds.forEach(id => send({ type: 'AttackProvince', army: id, target: targetProvince }));
      } else {
      const currentProgress = Math.max(0, Math.min(1, Number(feature?.properties?.currentProgress) || 0));
      const absoluteProgress = target.legIndex === 0
        ? currentProgress + target.progress * (1 - currentProgress)
        : target.progress;
      const armyIds = selectedArmyIds().includes(armyId) ? selectedArmyIds() : [armyId];
      armyIds.forEach(id => send({ type: 'MoveArmyToRoutePoint', army: id, to: targetProvince, leg_index: target.legIndex, progress_per_mille: Math.round(absoluteProgress * 1000) }));
      }
      orderMode = 'idle';
      clearOrderPreview();
      clearRouteStopPreview();
      render();
    });
    map.on('mousemove', 'route-hit', e => {
      if (map.queryRenderedFeatures(e.point, { layers: ['preview-free-hit'] }).length) return;
      const armyId = Number(e.features?.[0]?.properties?.armyId);
      const army = state?.armies?.[armyId];
      if (!army || army.owner !== me() || armyId !== selArmy || armyHasOnlyAircraft(army)) return;
      const roadPoint = currentRoadPoint(army, e.lngLat);
      if (roadPoint) {
        map.getCanvas().style.cursor = 'crosshair';
        showCoordinateStopPreview(roadPoint.coordinate);
        $('mapHud').textContent = t(roadPoint.reverse ? 'routeClickReverse' : 'routeClickForward');
        return;
      }
      if (orderMode === 'move') {
        const province = map.queryRenderedFeatures(e.point, { layers: ['prov-fill', 'sea-fill'] })[0];
        const targetId = Number(province?.properties?.id);
        if (Number.isFinite(targetId)) {
          hoverProvId = targetId;
          hoverPoint = e.point;
          updateOrderPreview(targetId, e.point);
          return;
        }
      }
      map.getCanvas().style.cursor = 'crosshair';
      if (e.features?.[0]?.properties?.reverse) {
        const target = previewRoutePoint(e.features[0], e.lngLat);
        if (target) showCoordinateStopPreview(target.coordinate);
        $('mapHud').textContent = 'Clique atrás da tropa para inverter e recuar até este ponto.';
        return;
      }
      showRouteStopPreview(army, e.lngLat);
      $('mapHud').textContent = 'Clique no marcador amarelo para parar a tropa aqui e preparar uma emboscada.';
    });
    map.on('mouseleave', 'route-hit', () => { map.getCanvas().style.cursor = ''; clearRouteStopPreview(); });
    map.on('click', 'prov-fill', e => {
      if (e.originalEvent?.__routeStopHandled || e.originalEvent?.__propHandled || map.queryRenderedFeatures(e.point, { layers: ['route-hit', 'preview-free-hit'] }).length) return;
      selBldgKind = null;
      onProvince(Number(e.features[0].properties.id), e.lngLat);
    });
    map.on('click', 'sea-fill', e => {
      if (e.originalEvent?.__routeStopHandled || map.queryRenderedFeatures(e.point, { layers: ['route-hit', 'preview-free-hit'] }).length) return;
      if (map.queryRenderedFeatures(e.point, { layers: ['prov-fill'] }).length) return;
      onProvince(Number(e.features[0].properties.id), e.lngLat);
    });
    map.on('click', e => {
      if (e.originalEvent?.__routeStopHandled ||
          map.queryRenderedFeatures(e.point, { layers: ['prov-fill', 'sea-fill'] }).length) return;
      if (['idle', 'move', 'air_recon', 'route'].includes(orderMode) && armyIsPureAir(state?.armies?.[selArmy])) {
        onProvince(null, e.lngLat);
      }
    });
    map.on('mousemove', 'prov-fill', e => {
      const props = e.features[0].properties;
      const id = Number(props.id);
      const pv = state && state.provinces[id];
      const terrainKey = (pv && pv.terrain) || props.terrain || 'Plains';
      const ti = TERRAIN_INFO[terrainKey] || TERRAIN_INFO.Plains;
      const vis = pv ? (pv.visible ? t('visible') : t('fog')) : '---';
      const owner = pv && pv.owner && state.players[pv.owner] ? state.players[pv.owner].name : t('neutral');
      const moraleTxt = pv && pv.morale != null ? ` · ${t('morale')} ${pv.morale}%` : '';
      const coastTxt = pv && pv.coastal ? ` · ${t('coastal')}` : '';
      const vpTxt = pv && pv.victory_points ? (pv.is_key_province ? ` · ★ ${t('keyShort')} ${pv.victory_points} VP` : ` · ${pv.victory_points} VP`) : '';
      $('mapHud').textContent = `${props.name} (${props.country || props.iso}) · ${owner} · ${terrainLabel(terrainKey)} (${t('defShort')} ${ti.def}, ${t('movShort')} ${ti.mov})${coastTxt}${moraleTxt}${vpTxt} · ${vis}`;
      hoverProvId = id;
      hoverPoint = e.point;
      if (!updateOrderPreview(id, e.point)) {
        setMapCursorClass('');
        map.getCanvas().style.cursor = 'pointer';
      }
    });
    map.on('mousemove', 'sea-fill', e => {
      if (map.queryRenderedFeatures(e.point, { layers: ['prov-fill'] }).length) return;
      const props = e.features[0].properties;
      const id = Number(props.id);
      const pv = state && state.provinces[id];
      const vis = pv ? (pv.visible ? t('visible') : t('fog')) : '---';
      $('mapHud').textContent = `${props.name} · ${t('seaHint')} · ${vis}`;
      hoverProvId = id;
      hoverPoint = e.point;
      if (!updateOrderPreview(id, e.point)) {
        setMapCursorClass('');
        map.getCanvas().style.cursor = 'pointer';
      }
    });
    map.on('mouseleave', 'prov-fill', () => {
      $('mapHud').textContent = t('mapIdleHint');
      clearOrderPreview();
    });
    map.on('mouseleave', 'sea-fill', () => {
      $('mapHud').textContent = t('mapIdleHint');
      clearOrderPreview();
    });

    map.on('zoom', updateUnitZoom);
    loadTroopCatalog();
    map.on('move', renderLabels);
    map.on('move', updateMiniViewport);
    map.on('mousemove', e => {
      const el = $('mapCoords');
      if (!el || !e?.lngLat) return;
      const lat = e.lngLat.lat, lon = e.lngLat.lng;
      const fmtDeg = (v, pos, neg) => {
        const a = Math.abs(v);
        const d = Math.floor(a);
        const m = Math.floor((a - d) * 60);
        return `${d}°${String(m).padStart(2, '0')}' ${v >= 0 ? pos : neg}`;
      };
      el.textContent = `${fmtDeg(lat, 'N', 'S')}   ${fmtDeg(lon, 'E', 'W')}`;
    });

    mapReady = true;
    $('mapHud').textContent = t('mapStartHint');
    updateUnitZoom();
    renderLabels();
    render();
  });

  await refreshAccount();
  await refreshMatches();
  updateLobbyButton();
  if (matchToken && currentMatchId) connectWs();
  else if (!isMobileViewport()) openLobby();
}

function rebuildCountryOwners() {
  countryOwnerMap = new Map();
  if (!state) return;
  const byCountry = new Map();
  for (const pid in state.provinces) {
    const meta = provMeta[pid];
    if (!meta || !meta.country) continue;
    const o = state.provinces[pid].owner;
    if (o == null) continue;
    let counts = byCountry.get(meta.country);
    if (!counts) { counts = {}; byCountry.set(meta.country, counts); }
    counts[o] = (counts[o] || 0) + 1;
  }
  for (const [iso, counts] of byCountry.entries()) {
    let best = null, bestN = 0;
    for (const o in counts) {
      if (counts[o] > bestN) { bestN = counts[o]; best = Number(o); }
    }
    if (best != null) countryOwnerMap.set(iso, best);
  }
}

function getCountryOwner(iso) {
  return countryOwnerMap.has(iso) ? countryOwnerMap.get(iso) : null;
}

function renderLabels() {
  if (!mapReady) return;
  const layer = $('labelLayer');
  const z = map.getZoom();
  const bounds = map.getBounds();
  const frag = document.createDocumentFragment();

  // Rótulos de países (pré-ordenados por área + detecção de colisão para não sobrepor)
  const minArea = z < 2.1 ? 30 : z < 3.2 ? 10 : z < 4.4 ? 3 : 0.8;
  const placedBoxes = [];
  const fits = (x, y, w, h) => {
    for (const b of placedBoxes) {
      if (Math.abs(x - b.x) < (w + b.w) * 0.5 && Math.abs(y - b.y) < (h + b.h) * 0.5) return false;
    }
    placedBoxes.push({ x, y, w, h });
    return true;
  };
  if (z < 5.4) {
    for (const c of countryMeta) {
      if (c.area < minArea) continue;
      if (c.cx < bounds.getWest() - 8 || c.cx > bounds.getEast() + 8 ||
          c.cy < bounds.getSouth() - 6 || c.cy > bounds.getNorth() + 6) continue;
      const pt = map.project([c.cx, c.cy]);
      const estW = c.name.length * 7.8 + 26;
      if (!fits(pt.x, pt.y, estW, 18)) continue;
      const el = document.createElement('div');
      const owner = getCountryOwner(c.iso);
      el.className = 'map-label country' + (owner != null ? ' owned' : '');
      el.style.left = pt.x.toFixed(1) + 'px';
      el.style.top = pt.y.toFixed(1) + 'px';
      const flagHtml = owner != null ? flagHtmlForPlayer(owner, 'sm') : flagHtmlForIso3(c.iso, 'sm');
      if (flagHtml) el.innerHTML = flagHtml;
      const txt = document.createElement('span');
      txt.textContent = c.name;
      el.appendChild(txt);
      frag.appendChild(el);
    }
  }

  // Rótulos de províncias quando com zoom regional
  if (z >= 4.0) {
    let shown = 0;
    for (const pid in centroids) {
      if (shown >= 80) break;
      const [lon, lat] = centroids[pid];
      if (lon < bounds.getWest() || lon > bounds.getEast() ||
          lat < bounds.getSouth() || lat > bounds.getNorth()) continue;
      const meta = provMeta[pid];
      if (!meta || meta.isRoadJunction) continue;
      const pt = map.project([lon, lat]);
      const el = document.createElement('div');
      el.className = 'map-label province';
      el.style.left = pt.x.toFixed(1) + 'px';
      el.style.top = (pt.y + 18).toFixed(1) + 'px';
      el.textContent = meta.name;
      frag.appendChild(el);
      shown++;
    }
  }

  layer.replaceChildren(frag);
}

async function refreshAccount() {
  if (!accountToken) {
    accountProfile = null;
    $('accountBadge').textContent = t('guest');
    return;
  }
  try {
    accountProfile = await api('/api/auth/me');
    $('accountBadge').textContent = `${accountProfile.username} (${accountProfile.rating} pts)`;
  } catch {
    accountToken = '';
    localStorage.removeItem('gw_acc_token');
    accountProfile = null;
    $('accountBadge').textContent = t('guest');
  }
}


let routeEditor = null;
const ROUTE_EDIT_SOURCE = 'route-editor';
const ROUTE_EDIT_LIMIT = 128;
const ROUTE_SNAP_PIXELS = 28;

function editableLandRoute(army) {
  const mv = army?.movement;
  return army?.owner === me() && mv?.path?.length && !mv.stop && !mv.retreating
    && !mv.direct_km && !army.air_mission && !armyHasOnlyAircraft(army) && !isNavyArmy(army)
    && !isSeaProvince(army.location) && !mv.path.some(isSeaProvince);
}

function syncRouteEditor(army) {
  if (routeEditor && (orderMode !== 'idle' || !editableLandRoute(army) || army.id !== routeEditor.army
      || army.location !== routeEditor.from || army.movement.path.join() !== routeEditor.original.join())) {
    closeRouteEditor();
  }
  $('btnEditRoute').disabled = !mapReady || !editableLandRoute(army);
}

function closeRouteEditor() {
  if (routeEditor?.drag?.restorePan) map.dragPan.enable();
  routeEditor = null;
  $('routeEditorControls').hidden = true;
  map?.getSource(ROUTE_EDIT_SOURCE)?.setData({ type: 'FeatureCollection', features: [] });
  if (map) map.getCanvas().style.cursor = '';
}

function initRouteEditorLayers() {
  if (map.getSource(ROUTE_EDIT_SOURCE)) return;
  map.addSource(ROUTE_EDIT_SOURCE, { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
  map.addLayer({
    id: 'route-editor-line', source: ROUTE_EDIT_SOURCE, type: 'line',
    filter: ['==', '$type', 'LineString'],
    paint: { 'line-color': '#67e8f9', 'line-width': 3, 'line-dasharray': [2, 1] },
  });
  map.addLayer({
    id: 'route-editor-hit', source: ROUTE_EDIT_SOURCE, type: 'line',
    filter: ['==', '$type', 'LineString'],
    paint: { 'line-width': 20, 'line-opacity': 0 },
  });
  map.addLayer({
    id: 'route-editor-point', source: ROUTE_EDIT_SOURCE, type: 'circle',
    filter: ['==', '$type', 'Point'],
    paint: {
      'circle-radius': 6, 'circle-stroke-width': 2,
      'circle-color': ['case', ['get', 'final'], '#fbbf24', '#101b29'],
      'circle-stroke-color': ['case', ['get', 'final'], '#101b29', '#e2f7ff'],
    },
  });

  const canvas = map.getCanvas();
  const pointerPosition = e => {
    const rect = canvas.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top];
  };
  canvas.addEventListener('pointerdown', e => {
    if (!routeEditor || e.button !== 0) return;
    const point = pointerPosition(e);
    const markers = map.queryRenderedFeatures(point, { layers: ['route-editor-point'] });
    const marker = markers[0]?.properties;
    if (marker && marker.index < 0) return;
    const segment = map.queryRenderedFeatures(point, { layers: ['route-editor-hit'] })[0]?.properties;
    const index = marker?.index ?? segment?.index;
    if (index == null) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    const restorePan = map.dragPan.isEnabled();
    map.dragPan.disable();
    canvas.setPointerCapture(e.pointerId);
    routeEditor.drag = { index, replace: Boolean(marker), restorePan, origin: map.unproject(point).toArray(), point };
    canvas.style.cursor = 'grabbing';
  }, true);
  canvas.addEventListener('pointermove', e => {
    if (!routeEditor?.drag) return;
    routeEditor.drag.point = pointerPosition(e);
    refreshRouteEditorDrawing();
  });
  const endDrag = e => {
    const drag = routeEditor?.drag;
    if (!drag) return;
    routeEditor.drag = null;
    if (drag.restorePan) map.dragPan.enable();
    canvas.style.cursor = 'grab';
    if (e.type === 'pointerup') stageRouteEditorPoint(pointerPosition(e), drag);
    refreshRouteEditorDrawing();
  };
  canvas.addEventListener('pointerup', endDrag);
  canvas.addEventListener('pointercancel', endDrag);
  canvas.addEventListener('lostpointercapture', endDrag);
}

function stageRouteEditorPoint(point, drag) {
  const editor = routeEditor;
  const army = state?.armies?.[editor.army];
  syncRouteEditor(army);
  if (!routeEditor) return;
  const status = $('routeEditorStatus');
  let nearest = null;
  let distance = ROUTE_SNAP_PIXELS;
  for (const [id, coord] of Object.entries(centroids)) {
    if (!coord || !worldGraph[id]?.length || isSeaProvince(Number(id))) continue;
    const p = map.project(coord);
    const d = Math.hypot(p.x - point[0], p.y - point[1]);
    if (d < distance) {
      nearest = Number(id);
      distance = d;
    }
  }
  if (nearest == null) {
    status.textContent = t('routeEditSnap');
    return;
  }
  const draft = editor.draft.slice();
  if (nearest === (draft[drag.index - 1] ?? editor.original[0])
      || nearest === draft[drag.index + (drag.replace ? 1 : 0)]) return;
  draft.splice(drag.index, drag.replace ? 1 : 0, nearest);
  if (draft.length > ROUTE_EDIT_LIMIT) {
    status.textContent = t('routeEditLimit');
    return;
  }

  let previous = editor.original[0];
  let ticks = 0;
  let legs = 1;
  const segments = [];
  for (const [index, target] of draft.entries()) {
    const plan = computePreviewPath(army, previous, target);
    if (!plan || plan.amphibious) {
      status.textContent = t('routeEditNoPath');
      return;
    }
    legs += plan.path.length - 1;
    if (legs > ROUTE_EDIT_LIMIT) {
      status.textContent = t('routeEditLimit');
      return;
    }
    ticks += plan.ticks;
    segments.push({ index, path: plan.path });
    previous = target;
  }
  editor.draft = draft;
  editor.segments = segments;
  $('btnConfirmRouteEdit').disabled = false;
  status.textContent = t('routeEditEta', { eta: formatEta(ticks + army.movement.ticks_left) });
}

function refreshRouteEditorDrawing() {
  const army = state?.armies?.[routeEditor?.army];
  if (!army || !routeEditor) return;
  const now = performance.now();
  const pos = getArmyPosition(army, now);
  if (pos) drawRouteEditor(army, pos, now);
}

function drawRouteEditor(army, pos, now) {
  const editor = routeEditor;
  const anchor = id => armyAnchor(id, null, false);
  const first = editor.original[0];
  const features = [];
  const addLine = (coords, index) => {
    if (coords.length < 2 || coords.some(c => !c)) return;
    features.push({ type: 'Feature', properties: { index }, geometry: { type: 'LineString', coordinates: unwrapLine(coords) } });
  };
  const addPoint = (coordinates, index, final) => {
    if (!coordinates) return;
    features.push({ type: 'Feature', properties: { index, final }, geometry: { type: 'Point', coordinates } });
  };
  const firstLeg = armyLeg(army.location, first, false);
  const remaining = firstLeg && alongLine(firstLeg, armyMoveFraction(army, now));
  addLine(remaining ? [pos, ...remaining.rest] : [pos, anchor(first)], 0);
  if (editor.draft.length > 1 || first !== editor.draft[0]) addPoint(anchor(first), -1, false);
  for (const { index, path } of editor.segments) {
    const coords = [];
    for (let i = 1; i < path.length; i++) {
      if (path[i - 1] === path[i]) continue;
      const leg = armyLeg(path[i - 1], path[i], false) || [anchor(path[i - 1]), anchor(path[i])];
      coords.push(...(coords.length ? leg.slice(1) : leg));
    }
    addLine(coords, index);
    const final = index === editor.draft.length - 1;
    addPoint(anchor(editor.draft[index]), final ? -1 : index, final);
  }
  if (editor.drag) {
    const { index, point, origin } = editor.drag;
    if (origin) addLine([origin, map.unproject(point).toArray()], index);
  }
  map.getSource(ROUTE_EDIT_SOURCE)?.setData({ type: 'FeatureCollection', features });
}

$('btnEditRoute').onclick = () => {
  const army = state?.armies?.[selArmy];
  if (!editableLandRoute(army)) return;
  if (routeEditor) { closeRouteEditor(); return; }
  clearOrderPreview();
  clearRouteStopPreview();
  orderMode = 'idle';
  initRouteEditorLayers();
  const original = army.movement.path.slice();
  const draft = original.length > 1 ? original.slice(1) : original.slice();
  routeEditor = {
    army: army.id, from: army.location, original, draft,
    segments: draft.map((id, index) => ({ index, path: [original[index], id] })),
  };
  $('routeEditorControls').hidden = false;
  $('btnConfirmRouteEdit').disabled = true;
  $('routeEditorStatus').textContent = t('routeEditHint');
  updateArmyActionButtons();
  updateRoutesAndPositions(performance.now());
};
$('btnCancelRouteEdit').onclick = closeRouteEditor;
$('btnConfirmRouteEdit').onclick = () => {
  const editor = routeEditor;
  if (!editor) return;
  syncRouteEditor(state?.armies?.[editor.army]);
  if (!routeEditor) return;
  send({ type: 'EditArmyRoute', army: editor.army, from: editor.from, expected_path: editor.original, waypoints: editor.draft });
  closeRouteEditor();
};

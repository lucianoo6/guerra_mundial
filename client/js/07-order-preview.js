// Pré-visualização de ordens no mapa e atualização das rotas/posições das tropas em movimento.

let guidedMissileHover = null;
let guidedReticleMarker = null;

function setGuidedMissileReticle(marker, blocked = false) {
  if (guidedReticleMarker !== marker) {
    guidedReticleMarker?.classList.remove('guided-target', 'guided-target-blocked');
    guidedReticleMarker = marker;
  }
  marker?.classList.add('guided-target');
  marker?.classList.toggle('guided-target-blocked', blocked);
}

function guidedMissileMode() {
  return orderMode === 'missile' && missileFromProv != null && selArmy != null;
}

function updateGuidedMissileHover(id, event) {
  if (!guidedMissileMode()) return;
  const rect = map.getCanvas().getBoundingClientRect();
  guidedMissileHover = { id, point: { x: event.clientX - rect.left, y: event.clientY - rect.top } };
  refreshGuidedMissileAim();
}

function refreshGuidedMissileAim() {
  if (!updateOrderPreview(null, null)) clearOrderPreview();
}

function updateOrderPreview(targetId, pt) {
  const tip = $('orderPreviewTip');
  const src = map && mapReady ? map.getSource('preview-route') : null;
  if (!state || !mapReady || !src) return false;
  const guided = guidedMissileMode();
  const target = guided ? state.armies?.[guidedMissileHover?.id] : null;
  const targetPosition = target && !isAlliedOrSelf(target.owner)
    ? getArmyPosition(target, performance.now()) : null;
  if (guided) {
    if (!targetPosition) return false;
    targetId = target.location;
    pt = guidedMissileHover.point;
  }
  if (targetId == null) return false;

  const isMissile = orderMode === 'missile' && missileFromProv != null;
  const army = !isMissile && selArmy != null ? state.armies?.[selArmy] : null;
  const freeMovePreview = army && army.owner === me() && orderMode === 'idle' && !armyHasOnlyAircraft(army) && !isNavyArmy(army);
  const activeFriendly = army && army.owner === me() && (orderMode !== 'idle' || freeMovePreview);
  if (!isMissile && !activeFriendly) {
    setMaritimePreviewArmy(null);
    if (tip) tip.style.display = 'none';
    src.setData({ type: 'FeatureCollection', features: [] });
    return false;
  }

  if (army && !armyHasOnlyAircraft(army) && !isNavyArmy(army) && !isSeaProvince(army.location)
      && (freeMovePreview || orderMode === 'move' || orderMode === 'attack')) {
    const road = roadUnderCursor(pt);
    const plan = road && previewRoadFromArmy(army, road);
    if (plan) {
      setMaritimePreviewArmy(null);
      if (tip) tip.style.display = 'none';
      src.setData({ type: 'FeatureCollection', features: [{
        type: 'Feature',
        properties: { role: 'path', color: '#f8fafc', freeStop: true, armyId: army.id,
          roadFrom: road.from, roadTo: road.to, roadProgress: Math.round(road.progress * 1000) },
        geometry: { type: 'LineString', coordinates: plan.coords },
      }] });
      showCoordinateStopPreview(road.coordinate);
      setMapCursorClass('cursor-move');
      $('mapHud').textContent = t('roadPointEta', { eta: formatEta(plan.ticks) });
      return true;
    }
  }

  const localRoad = army && targetId === army.location && !army.movement?.path?.length
    && (freeMovePreview || orderMode === 'move') && state.provinces?.[targetId]?.owner === me()
    && !armyHasOnlyAircraft(army) && !isNavyArmy(army)
    ? localRoadDestination(army, pt) : null;
  if (localRoad != null) targetId = localRoad;

  const pv = state.provinces?.[targetId];
  const meta = provMeta[targetId] || {};
  const dstName = guided ? t('guidedMissileTarget', { id: target.id }) : (pv?.name || meta.name || `#${targetId}`);
  const dstTerrain = guided ? '' : (pv?.is_sea || meta.isSea ? t('seaHint') : terrainLabel(pv?.terrain || meta.terrain || 'Plains'));
  let dstCoord = targetPosition || centroids[targetId];
  const hasEnemyUnit = Object.values(state.armies || {}).some(a => a.location === targetId && !isAlliedOrSelf(a.owner));
  const isEnemyProv = Boolean((pv?.owner != null && !isAlliedOrSelf(pv.owner)) || hasEnemyUnit);

  let modeKey = freeMovePreview ? 'free_move' : orderMode;
  let actionLabel = '➔ MOVER';
  let tipCls = 'is-move';
  let cursorCls = 'cursor-move';
  let color = '#38bdf8';
  let isAttack = false;
  let coords = [];
  let metaText = '';
  let blockedReason = '';
  let currentNext = null;
  let reverseCurrent = false;
  let maritimeOrder = false;

  if (isMissile) {
    modeKey = 'missile';
    actionLabel = t('btnMissile');
    tipCls = 'is-attack';
    cursorCls = 'cursor-attack';
    color = '#ef4444';
    isAttack = true;
    const launcher = state.armies?.[selArmy];
    const fromC = launcher ? getArmyPosition(launcher, performance.now()) : centroids[missileFromProv];
    if (fromC && dstCoord) coords = [fromC, dstCoord];
    const reachKm = state.config?.missile_max_km;
    if (launcher && fromC && dstCoord && reachKm != null && haversineKm(fromC, dstCoord) > reachKm) {
      blockedReason = t('missileOutOfRange', { km: reachKm });
    }
  } else {
    currentNext = army.movement?.path?.length && orderMode !== 'route' ? army.movement.path[0] : null;
    reverseCurrent = currentNext != null && targetId === army.location;
    let maritimeReturn = false;
    let maritimePlan = null;
    if (currentNext != null && !army.movement.retreating && pv?.is_sea && !isSeaProvince(army.location) && !isSeaProvince(currentNext)
        && !armyHasOnlyAircraft(army) && !isNavyArmy(army) && (freeMovePreview || orderMode === 'move')) {
      const forward = computePreviewPath(army, currentNext, targetId);
      const back = computePreviewPath(army, army.location, targetId);
      const remaining = army.movement.ticks_left;
      const elapsed = army.movement.ticks_total - remaining;
      maritimeReturn = Boolean(back && (!forward || back.score + elapsed < forward.score + remaining));
      maritimePlan = maritimeReturn ? back : forward;
    }
    const startId = (orderMode === 'route' && routeWaypoints.length > 0)
      ? (routeWaypoints.at(-1).id ?? routeWaypoints.at(-1))
      : (reverseCurrent || maritimeReturn ? army.location : (currentNext ?? army.location));
    const startCoord = (orderMode === 'route' && routeWaypoints.length > 0)
      ? (routeWaypoints.at(-1).coord ?? centroids[startId])
      : (getArmyPosition(army, performance.now()) || centroids[army.location]);

    const previewUnits = (army.units || []).map(uid => state.units?.[uid]).filter(Boolean);
    const attackIsAir = orderMode === 'attack' && previewUnits.length > 0 && previewUnits.every(u => u.kind === 'Aircraft');
    const bombing = attackIsAir && Boolean(state.config?.ordnance);
    const attackIsNaval = orderMode === 'attack' && previewUnits.some(u => u.kind === 'Navy') && state.provinces?.[army.location]?.is_sea && !pv?.is_sea;

    const airFree = armyIsPureAir(army) && (bombing || orderMode === 'air_recon' || orderMode === 'route'
      || (orderMode === 'move' && !airTransferTarget(targetId, pt && map.unproject(pt))));
    if (airFree && pt) {
      const point = map.unproject(pt);
      dstCoord = [point.lng, point.lat];
    }
    if (airFree || attackIsAir) {
      isAttack = attackIsAir;
      actionLabel = attackIsAir ? (bombing ? t('btnBombard') : '✈ ATACAR') : orderMode === 'route' ? '✈ PONTO DA ROTA' : '👁 PATRULHAR AQUI';
      tipCls = attackIsAir ? 'is-attack' : 'is-recon';
      cursorCls = attackIsAir ? 'cursor-attack' : 'cursor-recon';
      color = attackIsAir ? '#ef4444' : '#22d3ee';
      const maxKm = armyAirMissionRangeKm(army, attackIsAir);
      const distanceKm = startCoord && dstCoord ? haversineKm(startCoord, dstCoord) : Infinity;
      const baseCoord = centroids[army.air_mission?.home_base ?? army.location];
      const fromBaseKm = baseCoord && dstCoord ? haversineKm(baseCoord, dstCoord) : Infinity;
      if (startCoord && dstCoord) coords = [startCoord, dstCoord];
      if (bombing && !armyBombingRadiusKm(army)) blockedReason = t('BombardmentUnavailable');
      else if (bombing && !myResearchedSet().has(state.config.ordnance.bomb_research)) blockedReason = t('TechRequired');
      else if (bombing && (state.players?.[me()]?.ordnance?.bombs ?? 0) < army.units.length) blockedReason = t('NotEnoughOrdnance');
      else if (!armyHasKind(army, 'Aircraft')) blockedReason = 'Exército sem aeronaves';
      else if (army.air_mission && !army.air_mission.sortie) blockedReason = 'Aeronave já está em missão aérea';
      else if (Number(army.refuel_ticks_left || 0) > 0) blockedReason = `Reabastecendo na base (${formatEta(army.refuel_ticks_left)})`;
      else if (!army.air_mission && !provinceHasAlliedAirbase(army.location)) blockedReason = 'Precisa de Base Aérea operacional na origem';
      else if (fromBaseKm > maxKm || (!army.air_mission && !airFree && targetId === army.location)) blockedReason = `Fora de alcance aéreo (máx ${maxKm} km da base)`;
      else metaText = bombing ? t('bombRadiusHint', { radius: armyBombingRadiusKm(army) }) : `Distância ${Math.round(distanceKm)} km / alcance ${maxKm} km`;
    } else if (armyIsPureAir(army) && (orderMode === 'move' || orderMode === 'route')) {
      actionLabel = orderMode === 'route' ? '✈ ROTA (BASE AÉREA)' : '✈ TRANSFERIR BASE';
      tipCls = 'is-move';
      cursorCls = 'cursor-move';
      color = '#38bdf8';
      const distanceKm = startCoord && dstCoord ? haversineKm(startCoord, dstCoord) : Infinity;
      if (startCoord && dstCoord) coords = [startCoord, dstCoord];
      if (targetId === startId) {
        if (tip) tip.style.display = 'none';
        src.setData({ type: 'FeatureCollection', features: [] });
        setMapCursorClass(cursorCls);
        return true;
      } else if (!provinceHasAlliedAirbase(targetId)) {
        blockedReason = 'Aeronaves só transferem para Base Aérea aliada (use Atacar ou Recon Aéreo)';
      } else {
        metaText = orderMode === 'route'
          ? `Base Aérea válida · clique em "Enviar Rota" na aba Exército`
          : `Transferência direta · ${Math.round(distanceKm)} km`;
      }
    } else if (attackIsNaval) {
      isAttack = true;
      actionLabel = '⚓ ATACAR';
      tipCls = 'is-attack';
      cursorCls = 'cursor-attack';
      color = '#ef4444';
      const nbs = worldGraph[army.location] || worldGraph[String(army.location)] || [];
      if (startCoord && dstCoord) coords = [startCoord, dstCoord];
      if (!nbs.includes(targetId)) blockedReason = 'Alvo precisa ser costa adjacente';
      else metaText = 'Costa ao alcance do canhão naval';
    } else if (orderMode === 'retreat') {
      actionLabel = '↩ RECUAR';
      tipCls = 'is-retreat';
      cursorCls = 'cursor-retreat';
      color = '#f59e0b';
      const nbs = worldGraph[army.location] || worldGraph[String(army.location)] || [];
      if (startCoord && dstCoord) coords = [startCoord, dstCoord];
      if (!armyIsInCombatClient(army)) blockedReason = t('retreatNeedsCombat');
      else if (!nbs.includes(targetId) || hasEnemyUnit || (pv?.is_sea ? !isNavyArmy(army) : pv?.owner !== army.owner)) {
        blockedReason = t('retreatDestination');
      } else {
        const res = computePreviewPath(army, army.location, targetId);
        metaText = res ? '⏱ ' + formatEta(res.ticks) : '';
      }
    } else {
      // move | attack | route
      const attackIntent = localRoad == null && (orderMode === 'attack' || (orderMode === 'move' && isEnemyProv));
      isAttack = attackIntent;
      if (orderMode === 'route') {
        actionLabel = isEnemyProv ? '🎯 WAYPOINT (ATAQUE)' : '✚ ADICIONAR WAYPOINT';
        tipCls = isEnemyProv ? 'is-attack' : 'is-move';
        cursorCls = isEnemyProv ? 'cursor-attack' : 'cursor-move';
        color = isEnemyProv ? '#ef4444' : '#38bdf8';
      } else if (attackIntent) {
        actionLabel = '🎯 ATACAR';
        tipCls = 'is-attack';
        cursorCls = 'cursor-attack';
        color = '#ef4444';
      } else {
        actionLabel = freeMovePreview ? '◇ PARAR NESTE PONTO' : '➔ MOVER';
        tipCls = 'is-move';
        cursorCls = 'cursor-move';
        color = freeMovePreview ? '#f8fafc' : '#38bdf8';
      }

      if (targetId === startId && reverseCurrent && startCoord && dstCoord) {
        coords = [startCoord, dstCoord];
        actionLabel = '↩ INVERTER E PARAR NA ROTA';
        color = '#f8fafc';
        metaText = 'Clique em qualquer ponto do tracejado para voltar somente até ali.';
      } else if (targetId === startId && currentNext != null && startCoord && dstCoord) {
        // A tropa já está neste trecho. Ainda assim, desenha o restante da rota
        // para que o jogador veja e possa clicar antes de chegar à província.
        coords = [startCoord, dstCoord];
        actionLabel = isAttack ? '🎯 ATACAR' : '➔ CONTINUAR NESTA ROTA';
        metaText = 'Clique em qualquer ponto do tracejado para parar antes da província.';
      } else if (targetId === startId) {
        setMaritimePreviewArmy(null);
        if (tip) tip.style.display = 'none';
        src.setData({ type: 'FeatureCollection', features: [] });
        setMapCursorClass(cursorCls);
        return true;
      } else if (armyIsInCombatClient(army)) {
        blockedReason = 'Em combate — use Recuar';
        if (startCoord && dstCoord) coords = [startCoord, dstCoord];
      } else {
        const res = maritimePlan || computePreviewPath(army, startId, targetId);
        if (!res) {
          blockedReason = 'Sem rota disponível';
          if (startCoord && dstCoord) coords = [startCoord, dstCoord];
        } else {
          maritimeOrder = res.amphibious || Boolean(pv?.is_sea);
          coords = isNavyArmy(army) ? navyPathLine(res.path)
            : res.amphibious ? amphibiousPathLine(res.path)
            : amphibiousPathLine(res.path);
          if (startCoord && coords.length) {
            if (currentNext != null || res.amphibious) coords.unshift(startCoord);
            else coords[0] = startCoord;
          }
          const extraTicks = maritimeReturn ? army.movement.ticks_total - army.movement.ticks_left
            : (currentNext != null && !reverseCurrent) ? Math.max(0, army.movement?.ticks_left || 0) : 0;
          const extraHops = (currentNext != null && !reverseCurrent) ? 1 : 0;
          const totalTicks = res.ticks + extraTicks;
          const hops = Math.max(1, res.path.length - 1 + extraHops);
          const hopLbl = hops === 1 ? '1 trecho' : `${hops} trechos`;
          metaText = `⏱ ${formatEta(totalTicks)} · ${hopLbl}${res.amphibious ? ' · ⚓ Anfíbio' : ''}`;
          if (localRoad != null) metaText = t('routeClickForward');
        }
      }
    }
  }

  if (blockedReason) {
    tipCls = 'is-blocked';
    cursorCls = 'cursor-blocked';
    color = '#64748b';
    isAttack = false;
    metaText = blockedReason;
  }

  const features = [];
  if (coords.length >= 2) {
    const routePointSelectable = Boolean(
      army && army.owner === me() && !blockedReason
      && !armyHasOnlyAircraft(army) && !isNavyArmy(army)
      && (freeMovePreview || orderMode === 'move' || orderMode === 'attack')
    );
    const rawCurrentProgress = army?.movement ? armyMoveFraction(army, performance.now()) : 0;
    features.push({
      type: 'Feature',
      properties: {
        role: 'path', color, freeStop: routePointSelectable, armyId: army?.id ?? -1, targetId,
        seaDestination: maritimeOrder || Boolean(pv?.is_sea),
        isAttack, reversePreview: reverseCurrent, rawCurrentProgress,
        currentProgress: army?.movement
          ? (reverseCurrent ? 0 : rawCurrentProgress)
          : 0,
      },
      geometry: { type: 'LineString', coordinates: coords },
    });
  }
  if (dstCoord && !guided) {
    features.push({
      type: 'Feature',
      properties: { role: 'target', color, isAttack },
      geometry: { type: 'Point', coordinates: dstCoord },
    });
    if (isAttack) features.push(...buildReticleFeatures(dstCoord, color));
  }
  setGuidedMissileReticle(guided ? armyMarkers.get(target.id)?.wrap ?? null : null, Boolean(blockedReason));
  src.setData({ type: 'FeatureCollection', features });
  setMapCursorClass(cursorCls);
  setMaritimePreviewArmy(maritimeOrder && !blockedReason ? army?.id ?? null : null);

  if (tip && pt) {
    const missileStock = isMissile && state.config?.ordnance
      ? t('missileStockHint', { count: state.players?.[me()]?.ordnance?.missiles ?? 0 })
      : '';
    tip.className = tipCls;
    tip.innerHTML =
      `<div class="opt-act">${escHtml(actionLabel)}</div>` +
      `<div class="opt-dst">${escHtml(dstName)}${dstTerrain ? ` <span style="color:#94a3b8;font-weight:400">· ${escHtml(dstTerrain)}</span>` : ''}</div>` +
      [missileStock, metaText].filter(Boolean).map(line => `<div class="opt-meta">${escHtml(line)}</div>`).join('');
    const wrap = $('mapWrap');
    const maxW = wrap ? wrap.clientWidth : window.innerWidth;
    const maxH = wrap ? wrap.clientHeight : window.innerHeight;
    let left = pt.x + 18;
    let top = pt.y + 18;
    if (left + 235 > maxW) left = Math.max(8, pt.x - 235);
    if (top + 78 > maxH) top = Math.max(8, pt.y - 78);
    tip.style.left = `${Math.round(left)}px`;
    tip.style.top = `${Math.round(top)}px`;
    tip.style.display = 'block';
  }
  return true;
}

const ROUTE_GEOJSON_INTERVAL_MS = 200;
let routeAnimationActive = false;

function updateRoutesAndPositions(now) {
  if (!state || !mapReady) return false;
  const armies = Object.values(state.armies || {});
  const viewport = tacticalViewport();
  const features = [];
  let anyMoving = false;

  for (const army of armies) {
    const mv = army.movement;
    if (!mv || !mv.path || !mv.path.length) {
      if (army.id === selArmy && army.owner === me()) {
        const selectedPos = getArmyPosition(army, now);
        if (selectedPos) features.push({
          type: 'Feature',
          properties: { armyId: army.id, color: '#f8fafc', selected: true },
          geometry: { type: 'Point', coordinates: selectedPos },
        });
      }
      continue;
    }
    const pos = getArmyPosition(army, now);
    if (!pos) continue;
    const m = armyMarkers.get(army.id);
    if (m && !army.paused) anyMoving = true;
    if (m) m.marker.setLngLat(pos);
    if (army.id === maritimePreviewArmyId) continue;
    if (army.id === routeEditor?.army) {
      syncRouteEditor(army);
      if (routeEditor) {
        if (!army.paused) anyMoving = true;
        drawRouteEditor(army, pos, now);
        continue;
      }
    }

    let coords = [pos];
    if (!isNavyArmy(army) && !armyHasOnlyAircraft(army)
        && (armyUsesTransport(army) || mv.path.some(isSeaProvince))) {
      coords = activeAmphibiousLine(army, pos, now);
    } else if (usesSeaMovementLine(army)) {
      // Navio: o resto do trecho atual pelo traçado marítimo e depois os trechos seguintes.
      const leg = armyLeg(army.location, mv.path[0], true);
      const at = leg ? alongLine(leg, armyMoveFraction(army, now)) : null;
      const ahead = mv.path.length > 1 ? navyPathLine(mv.path) : [];
      coords = unwrapLine(at ? [at.pos, ...at.rest, ...ahead] : [pos, ...ahead]);
    } else if (!armyHasOnlyAircraft(army) && mv.path.some((to, index) => landRouteBetween(index ? mv.path[index - 1] : army.location, to))) {
      coords = activeAmphibiousLine(army, pos, now);
    } else {
      const isSelected = army.id === selArmy;
      const currentProgress = armyMoveFraction(army, now);
      const originCoord = armyAnchor(army.location, mv.path[0], false);
      if (isSelected && army.owner === me() && !armyHasOnlyAircraft(army) && originCoord && currentProgress > 0.001) {
        features.push({
          type: 'Feature',
          properties: { armyId: army.id, color: '#f8fafc', selected: true, reverse: true, currentProgress },
          geometry: { type: 'LineString', coordinates: [originCoord, pos] },
        });
      }
      mv.path.forEach(pid => {
        const c = (!army.air_mission?.returning && army.air_mission?.point?.map(n => n / 1e6)) || armyAnchor(pid, null, false);
        if (c) coords.push(c);
      });
      if (mv.stop) {
        let stopLeg = -1;
        if (mv.stop.from === army.location && mv.path[0] === mv.stop.to) stopLeg = 0;
        else {
          for (let i = 1; i < mv.path.length; i++) {
            if (mv.path[i - 1] === mv.stop.from && mv.path[i] === mv.stop.to) { stopLeg = i; break; }
          }
        }
        if (stopLeg >= 0) {
          const from = armyAnchor(mv.stop.from, null, false);
          const to = armyAnchor(mv.stop.to, null, false);
          if (from && to) {
            const frac = Math.max(0, Math.min(1, (mv.stop.progress_per_mille || 0) / 1000));
            const stopCoord = interpLonLat(from, to, frac);
            if (isSelected && army.owner === me() && stopLeg === 0 && !armyHasOnlyAircraft(army)) {
              features.push({ type: 'Feature', properties: { armyId: army.id, color: '#f8fafc', selected: true },
                geometry: { type: 'LineString', coordinates: [stopCoord, to] } });
            }
            coords = [...coords.slice(0, stopLeg + 1), stopCoord];
          }
        }
      }
    }
    if (coords.length >= 2 && (army.id === selArmy || viewport.line(coords))) {
      if (!army.paused) anyMoving = true;
      const isSelected = army.id === selArmy;
      let color = '#38bdf8';
      if (army.paused) color = '#94a3b8';
      else if (mv.retreating) color = '#f59e0b';
      else if (army.attack_target != null) color = '#f97316';
      else if (isSelected) color = '#fbbf24';
      else if (army.owner === me()) color = '#38bdf8';
      else if (isAlliedOrSelf(army.owner)) color = '#4ade80';
      else color = '#f87171';

      features.push({
        type: 'Feature',
        properties: { armyId: army.id, color, selected: isSelected },
        geometry: { type: 'LineString', coordinates: coords },
      });
      if (isSelected && editableLandRoute(army)) {
        for (const pid of mv.path.slice(0, -1)) {
          const point = armyAnchor(pid, null, false);
          if (point) features.push({
            type: 'Feature', properties: { armyId: army.id, color: '#101b29', selected: true, intermediate: true },
            geometry: { type: 'Point', coordinates: point },
          });
        }
      }
      features.push({
        type: 'Feature',
        properties: { armyId: army.id, color: mv.stop ? '#f8fafc' : color, selected: isSelected },
        geometry: { type: 'Point', coordinates: coords[coords.length - 1] },
      });
    }
  }

  // Linhas de bombardeio naval ativo (J7)
  for (const army of armies) {
    if (army.bombard_target == null) continue;
    const fromC = centroids[army.location];
    const toC = centroids[army.bombard_target];
    if (!fromC || !toC || !viewport.line([fromC, toC])) continue;
    features.push({
      type: 'Feature',
      properties: { armyId: army.id, color: '#fb923c', selected: army.id === selArmy },
      geometry: { type: 'LineString', coordinates: [fromC, toC] },
    });
    features.push({
      type: 'Feature',
      properties: { armyId: army.id, color: '#fb923c', selected: true },
      geometry: { type: 'Point', coordinates: toC },
    });
  }

  updateMissileSprites(now, viewport);
  // Trajetórias de mísseis táticos em voo (J8)
  for (const ms of (state.missiles || [])) {
    const fromC = missileOrigin(ms);
    const toC = missileDestination(ms);
    if (!fromC || !toC || !viewport.line([fromC, toC])) continue;
    anyMoving = true;
    const curPos = missilePosition(ms, fromC, toC, now);
    features.push({
      type: 'Feature',
      properties: { color: '#ef4444', selected: true },
      geometry: { type: 'LineString', coordinates: [curPos, toC] },
    });
    if (!missileSpriteMarkers.get(ms.id)?.ready) features.push({
      type: 'Feature',
      properties: { color: '#fca5a5', selected: true },
      geometry: { type: 'Point', coordinates: curPos },
    });
  }

  // Pré-visualização de rota multi-waypoints sendo planejada (J4)
  if (orderMode === 'route' && selArmy != null && routeWaypoints.length > 0 && state.armies?.[selArmy]) {
    const startPos = getArmyPosition(state.armies[selArmy], now);
    if (startPos) {
      const coords = [startPos];
      for (const wp of routeWaypoints) {
        const c = wp.coord ?? centroids[wp];
        if (c) {
          coords.push(c);
          features.push({
            type: 'Feature',
            properties: { armyId: selArmy, color: '#c084fc', selected: true },
            geometry: { type: 'Point', coordinates: c },
          });
        }
      }
      if (coords.length >= 2) {
        features.push({
          type: 'Feature',
          properties: { armyId: selArmy, color: '#c084fc', selected: true },
          geometry: { type: 'LineString', coordinates: coords },
        });
      }
    }
  }

  const src = map.getSource('routes');
  if (src) src.setData({ type: 'FeatureCollection', features });
  lastRouteGeoAt = now;
  routeAnimationActive = anyMoving;
  return anyMoving;
}

function updateMovingMarkersOnly(now) {
  if (state.missiles?.length) updateMissileSprites(now);
  for (const [id, marker] of armyMarkers) {
    const army = state.armies?.[id];
    const mv = army?.movement;
    if (!mv || !mv.path || !mv.path.length) continue;
    const pos = getArmyPosition(army, now);
    if (!pos) continue;
    marker.marker.setLngLat(pos);
  }
}

function ensureMoveAnimation() {
  if (moveRafId != null) return;
  const step = () => {
    moveRafId = null;
    if (!state || !mapReady) return;
    const now = performance.now();
    // Atualiza marcadores DOM a 60 FPS, mas limita rebuild de GeoJSON de rotas a ~5 Hz.
    if (now - lastRouteGeoAt >= ROUTE_GEOJSON_INTERVAL_MS) updateRoutesAndPositions(now);
    else updateMovingMarkersOnly(now);
    if (routeAnimationActive) moveRafId = requestAnimationFrame(step);
  };
  moveRafId = requestAnimationFrame(step);
}

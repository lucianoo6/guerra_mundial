function updateArmyActionButtons() {
  const checkedList = Array.from(checkedUnits)
    .map(uid => state?.units?.[uid])
    .filter(u => u && u.owner === me());

  // Formar Exército: >= 2 unidades próprias marcadas na mesma província
  const sameProv = checkedList.length >= 2 && checkedList.every(u => u.location === checkedList[0].location);
  $('btnFormArmy').disabled = !sameProv;

  // Dividir Exército: exército selecionado próprio, com 0 < marcadas nele < total do exército
  const curArmy = selArmy != null ? state?.armies?.[selArmy] : null;
  const isOwnArmy = Boolean(curArmy && curArmy.owner === me());
  const isMoving = Boolean(isOwnArmy && curArmy.movement && curArmy.movement.path && curArmy.movement.path.length);
  const curArmyUnits = isOwnArmy ? (curArmy.units || []).map(uid => state.units[uid]).filter(Boolean) : [];
  const isAircraftArmy = curArmyUnits.length > 0 && curArmyUnits.every(u => u.kind === 'Aircraft');
  let canSplit = false;
  if (isOwnArmy && curArmy.units.length >= 2) {
    const inArmy = curArmy.units.filter(uid => checkedUnits.has(uid));
    canSplit = inArmy.length > 0 && inArmy.length < curArmy.units.length;
  }
  $('btnSplitArmy').disabled = !canSplit;

  syncRouteEditor(curArmy);
  $('btnRouteMode').disabled = !isOwnArmy;
  $('btnRouteMode').classList.toggle('active-mode', orderMode === 'route');
  $('btnRouteMode').textContent = orderMode === 'route' ? `${t('btnRoute')} (${routeWaypoints.length})` : t('btnRoute');
  $('btnSendRoute').style.display = orderMode === 'route' && routeWaypoints.length > 0 ? 'inline-block' : 'none';

  const bombing = isAircraftArmy && Boolean(state.config?.ordnance);
  const launcher = $('btnArmyMissile');
  launcher.hidden = !isOwnArmy || !armyHasMissileLauncher(curArmy);
  launcher.disabled = !canOrderArmyMissile(curArmy);
  launcher.classList.toggle('active-mode', orderMode === 'missile' && selArmy != null);
  $('btnAttackMode').disabled = !isOwnArmy || armyUsesTransport(curArmy) || (bombing && !armyBombingRadiusKm(curArmy));
  $('btnAttackMode').textContent = t(bombing ? 'btnBombard' : 'btnAttack');
  $('btnAttackMode').classList.toggle('active-mode', orderMode === 'attack');

  $('btnFortify').disabled = !isOwnArmy;
  $('btnFortify').classList.toggle('active-mode', Boolean(isOwnArmy && curArmy.stance === 'Fortified' && !isMoving));

  const airPatrolling = airMissionLoiters(curArmy?.air_mission) && !curArmy.air_mission.returning && !isMoving;
  const airActive = Boolean(curArmy?.air_mission);
  $('btnPauseArmy').disabled = !isMoving && !airPatrolling;
  $('btnPauseArmy').textContent = airPatrolling ? t('btnResume') : t('btnPause');
  $('btnPauseArmy').classList.toggle('active-mode', Boolean(curArmy?.paused || airPatrolling));

  $('btnCancelMove').disabled = !isMoving && !airActive && !curArmy?.repeat_air_patrol_point;

  $('btnRetreat').disabled = !isOwnArmy || (isAircraftArmy && !airActive && !curArmy?.repeat_air_strike_target);
  $('btnRetreat').classList.toggle('active-mode', orderMode === 'retreat');

  // Reconhecimento aéreo permanece uma missão própria; ataques usam o botão Atacar.
  const armyUnits = curArmyUnits;
  const armyLocProv = isOwnArmy ? state?.provinces?.[curArmy.location] : null;
  const canAirMission = Boolean(
    isOwnArmy && armyUnits.length > 0 && armyUnits.every(u => u.kind === 'Aircraft') &&
    (curArmy.air_mission?.sortie || armyLocProv?.buildings?.Airbase?.hp > 0)
  );
  $('btnAirRecon').disabled = !canAirMission;
  $('btnAirRecon').textContent = t(state?.config?.aggressive_air_patrol ? 'btnAggressivePatrol' : 'btnAirRecon');
  $('btnAirRecon').classList.toggle('active-mode', orderMode === 'air_recon');
}

function armyGroupKey(a) {
  if (!a) return '';
  const moving = Boolean(a.movement && a.movement.path && a.movement.path.length);
  if (!moving) return `S:${a.location}|O:${a.owner}`;
  const to = a.movement.path[0];
  const frac = 1 - (a.movement.ticks_left || 0) / Math.max(1, a.movement.ticks_total || 1);
  const bucket = Math.round(frac * 6);
  return `M:${a.location}->${to}:${bucket}|O:${a.owner}`;
}

function renderRoster() {
  const box = $('unitRoster');
  if (!state) { box.replaceChildren(); lastRosterSig = ''; return; }
  const selectedGroupIds = new Set(selectedArmyIds());
  const selA = selArmy != null ? state.armies?.[selArmy] : null;
  const selKey = selA ? armyGroupKey(selA) : '';
  const armiesToShow = Object.values(state.armies || {})
    .filter(a => a.location === selProv || selectedGroupIds.has(a.id) || (selKey && armyGroupKey(a) === selKey))
    .sort((a, b) => (a.id === selArmy ? -1 : b.id === selArmy ? 1 : a.id - b.id));
  const sig = JSON.stringify([
    currentLang,
    selProv,
    selArmy,
    Array.from(selectedGroupIds).sort((a, b) => a - b),
    Array.from(checkedUnits).sort((a, b) => a - b),
    armiesToShow.map(a => [
      a.id,
      a.location,
      a.supplied,
      a.stance,
      a.paused,
      a.attack_target,
      a.movement ? [a.movement.path[a.movement.path.length - 1], a.movement.retreating] : null,
      (a.units || []).map(uid => [uid, state.units[uid]?.hp]),
      Boolean(airInterceptStatus(a)),
    ]),
  ]);
  if (sig === lastRosterSig) {
    // Atualiza apenas o texto de status/ETA in-place sem destruir os checkboxes em 10x
    armiesToShow.forEach(army => {
      const el = box.querySelector(`[data-roster-status="${army.id}"]`);
      if (!el) return;
      const moving = Boolean(army.movement && army.movement.path && army.movement.path.length);
      if (moving) {
        const destName = state.provinces[army.movement.path[army.movement.path.length - 1]]?.name || '?';
        const verb = army.paused ? `${t('paused')} → ` : army.movement.retreating ? `${t('retreating')} → ` : army.attack_target != null ? `${t('assault')} → ` : '→ ';
        el.textContent = `${verb}${destName} (${formatEta(estimateArmyEtaTicks(army))})`;
      }
      const interceptEl = box.querySelector(`[data-intercept-status="${army.id}"]`);
      const interceptStatus = interceptEl && airInterceptStatus(army);
      if (interceptStatus) paintAirInterceptStatus(interceptEl, interceptStatus);
    });
    updateArmyActionButtons();
    return;
  }
  lastRosterSig = sig;
  box.replaceChildren();
  if (!armiesToShow.length) {
    updateArmyActionButtons();
    return;
  }

  armiesToShow.forEach(army => {
    const units = (army.units || []).map(uid => state.units[uid]).filter(Boolean);
    if (!units.length) return;
    const fac = factionOf(army.owner) || FACTIONS[0];
    const isOwn = army.owner === me();
    const isSel = army.id === selArmy;
    const moving = Boolean(army.movement && army.movement.path && army.movement.path.length);
    const etaTicks = moving ? estimateArmyEtaTicks(army) : 0;

    const grp = document.createElement('div');
    grp.className = 'army-group' + (isSel ? ' selected' : '');

    const hdr = document.createElement('div');
    hdr.className = 'army-group-hdr';
    const destName = moving
      ? (state.provinces[army.movement.path[army.movement.path.length - 1]]?.name || '?')
      : '';
    let statusTxt = `${units.length} ${t('unitsShort')}`;
    if (moving) {
      const verb = army.paused ? `${t('paused')} → ` : army.movement.retreating ? `${t('retreating')} → ` : army.attack_target != null ? `${t('assault')} → ` : '→ ';
      statusTxt = `${verb}${destName} (${formatEta(etaTicks)})`;
    } else if (army.stance === 'Fortified') {
      statusTxt = `${t('fortified')} · ${units.length} ${t('unitsShort')}`;
    }
    const fl = flagHtmlForPlayer(army.owner, 'sm') || `<span style="display:inline-block;width:8px;height:8px;border-radius:2px;background:${fac.color}"></span>`;
    hdr.innerHTML = `<span class="row">${fl}<span>${escHtml(t('armyWord'))} #${army.id}</span></span><span class="mono muted" data-roster-status="${army.id}">${escHtml(statusTxt)}</span>`;
    hdr.onclick = () => {
      if (isOwn) {
        selArmy = army.id;
        selArmyGroup = [army.id];
        selProv = null;
        selCountryIso = null;
        orderMode = 'idle';
        routeWaypoints = [];
        render();
      }
    };
    grp.appendChild(hdr);
    const interceptStatus = isOwn ? airInterceptStatus(army) : null;
    if (interceptStatus) {
      const statusEl = document.createElement('div');
      statusEl.className = 'air-intercept-status';
      statusEl.dataset.interceptStatus = String(army.id);
      paintAirInterceptStatus(statusEl, interceptStatus);
      grp.appendChild(statusEl);
    }

    units.forEach(u => {
      const item = document.createElement('div');
      item.className = 'roster-item';
      const maxHp = state.config?.units?.[u.kind]?.max_hp || 100;

      const left = document.createElement('span');
      left.className = 'row';
      if (isOwn) {
        const cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.checked = checkedUnits.has(u.id);
        cb.addEventListener('click', ev => ev.stopPropagation());
        cb.addEventListener('change', () => {
          if (cb.checked) checkedUnits.add(u.id);
          else checkedUnits.delete(u.id);
          updateArmyActionButtons();
        });
        left.appendChild(cb);
      }
      const sym = document.createElement('span');
      sym.className = 'sym-icon';
      sym.style.color = fac.light;
      sym.innerHTML = UNIT_SYMBOLS[u.kind] || '';
      const lbl = document.createElement('span');
      lbl.textContent = `#${u.id} ${unitModelLabel(u)}`;
      left.appendChild(sym);
      left.appendChild(lbl);

      const right = document.createElement('span');
      right.className = 'mono muted';
      right.textContent = `${u.hp}/${maxHp}`;

      item.appendChild(left);
      item.appendChild(right);
      item.onclick = () => {
        if (!isOwn) return;
        selArmy = army.id;
        selArmyGroup = [army.id];
        selProv = null;
        selCountryIso = null;
        if (checkedUnits.has(u.id)) checkedUnits.delete(u.id);
        else checkedUnits.add(u.id);
        render();
      };
      grp.appendChild(item);
    });

    box.appendChild(grp);
  });

  updateArmyActionButtons();
}

function render() {
  if (!state) return;
  $('tick').textContent = 'T:' + state.tick;
  const spd = Math.max(1, Math.round(1000 / Math.max(1, matchTickMs)));
  $('speedBadge').textContent = matchPaused ? t('paused').toUpperCase() : `${spd}x`;
  $('speedBadge').title = `${spd}x (${matchTickMs} ms/tick)`;
  $('tick').title = `${t('hudOpenLog')} · ${t('tdSpeed', { s: spd, ms: matchTickMs })}`;
  syncSpeedCtl();

  renderTopResourceBar();
  updateOnboarding();

  const banner = $('victoryBanner');
  if (state.finished) {
    const wName = state.winner && state.players[state.winner] ? state.players[state.winner].name : t('draw');
    banner.textContent = t('victoryBanner', { w: wName });
    banner.style.display = 'block';
  } else {
    banner.style.display = 'none';
  }

  if (selArmy != null && !state.armies?.[selArmy]) {
    selArmy = null;
    orderMode = 'idle';
    routeWaypoints = [];
  }

  if (mapReady) {
    const unsuppliedProvs = new Set();
    if (mapLayerMode === 'supply') {
      Object.values(state.armies || {}).forEach(a => {
        if (a.owner === me() && !a.supplied) unsuppliedProvs.add(a.location);
      });
    }
    const myId = me();
    const myIso = playerIso3(myId);
    Object.values(state.provinces).forEach(pr => {
      if (pr.is_sea) {
        const radar = pr.radar || 0;
        const skey = `sea|${pr.visible}|${radar}`;
        if (appliedVisual.get(pr.id) !== skey) {
          map.setFeatureState({ source: 'sea', id: pr.id }, { visible: pr.visible, radar });
          appliedVisual.set(pr.id, skey);
        }
        return;
      }
      // Modo padrão: relevo neutro sem cores de facção; cores apenas para próprio/conquista, aliado e inimigo
      let c = '#000000';
      let ownerOpacity = 0.0;
      if (mapLayerMode === 'terrain') {
        ownerOpacity = 0.0;
      } else if (mapLayerMode === 'supply') {
        if (unsuppliedProvs.has(pr.id)) { c = '#f59e0b'; ownerOpacity = 0.48; }
        else if (pr.owner != null && isAlliedOrSelf(pr.owner)) { c = '#22c55e'; ownerOpacity = pr.visible ? 0.32 : 0.16; }
        else { ownerOpacity = 0.0; }
      } else if (mapLayerMode === 'diplomacy') {
        if (pr.owner === myId) { c = '#38bdf8'; ownerOpacity = 0.32; }
        else if (pr.owner != null && isAlliedOrSelf(pr.owner)) { c = '#22c55e'; ownerOpacity = 0.30; }
        else if (pr.owner != null) { c = '#5b1118'; ownerOpacity = pr.visible ? 0.58 : 0.38; }
      } else {
        // Político / Tático: relevo puro + destaque só para conquista, próprio, aliado e inimigo visível
        const isConquest = pr.owner === myId && (
          (pr.occupation_ticks != null && pr.occupation_ticks > 0) ||
          (myIso && provMeta[pr.id]?.country && provMeta[pr.id].country !== myIso)
        );
        if (pr.owner === myId) {
          if (pr.occupation_ticks != null && pr.occupation_ticks > 0) {
            c = '#f59e0b'; // conquista em ocupação
            ownerOpacity = 0.34;
          } else if (isConquest) {
            c = '#06b6d4'; // território conquistado consolidado
            ownerOpacity = 0.30;
          } else {
            c = '#38bdf8'; // território próprio
            ownerOpacity = 0.20;
          }
        } else if (pr.owner != null && isAlliedOrSelf(pr.owner)) {
          c = '#22c55e'; // aliado
          ownerOpacity = 0.24;
        } else if (pr.owner != null && pr.visible) {
          c = '#5b1118'; // inimigo visível, em vermelho denso e escuro
          ownerOpacity = 0.58;
        }
      }
      const radar = pr.radar || 0;
      // Sob cobertura de radar a névoa fica um pouco mais clara para a área ser legível.
      const fogOpacity = pr.visible ? 0.0 : (radar ? 0.62 : 0.78);
      const key = `${mapLayerMode}|${c}|${ownerOpacity}|${fogOpacity}|${radar}`;
      if (appliedVisual.get(pr.id) !== key) {
        if (!provMeta[pr.id]?.isRoadJunction) {
          map.setFeatureState({ source: 'prov', id: pr.id }, { color: c, ownerOpacity, fogOpacity, radar });
        }
        appliedVisual.set(pr.id, key);
      }
    });
    const selIsSea = selProv != null && Boolean(state.provinces[selProv]?.is_sea);
    const nextProvFilter = !selIsSea && selProv != null ? selProv : -1;
    const nextSeaFilter = selIsSea ? selProv : -1;
    const nextCountryFilter = selIsSea ? '' : (selCountryIso || '');
    if (lastFilterProv !== nextProvFilter) {
      map.setFilter('prov-sel', ['==', ['get', 'id'], nextProvFilter]);
      map.setFilter('prov-sel-fill', ['==', ['get', 'id'], nextProvFilter]);
      lastFilterProv = nextProvFilter;
    }
    if (lastFilterSea !== nextSeaFilter) {
      map.setFilter('sea-sel', ['==', ['get', 'id'], nextSeaFilter]);
      lastFilterSea = nextSeaFilter;
    }
    if (lastFilterCountry !== nextCountryFilter) {
      map.setFilter('country-sel', ['==', ['get', 'iso'], nextCountryFilter]);
      lastFilterCountry = nextCountryFilter;
    }
    if (guidedMissileMode()) {
      refreshGuidedMissileAim();
    } else if (hoverProvId != null && hoverPoint) {
      if (!updateOrderPreview(hoverProvId, hoverPoint)) clearOrderPreview();
    } else if (selArmy == null && orderMode !== 'missile') {
      clearOrderPreview();
    }
    renderArmies();
    renderProps();
  }

  let provSummary = t('selProvHint');
  const parts = [];
  if (selProv != null && state.provinces[selProv]) {
    const p = state.provinces[selProv];
    if (p.is_sea) {
      provSummary = `${p.name} (${t('seaZone')})`;
    } else {
      const own = p.owner && state.players[p.owner] ? state.players[p.owner].name : t('neutral');
      const ti = TERRAIN_INFO[p.terrain || 'Plains'] || TERRAIN_INFO.Plains;
      const mStr = p.morale != null ? ` · ${t('morale')} ${p.morale}%` : '';
      const occStr = p.occupation_ticks > 0 ? ` · ${t('occupation')} ${formatEta(p.occupation_ticks)}` : '';
      const vpStr = p.victory_points ? (p.is_key_province ? ` · ★ ${t('keyProv')} (${p.victory_points} VP)` : ` · ${p.victory_points} VP`) : '';
      const incStr = p.income ? ` · +$${fmtNum(p.income.money)} M${fmtNum(p.income.metal)} ${t('oilShort')}${fmtNum(p.income.oil)}` : '';
      provSummary = `${p.name} (${own}) · ${terrainLabel(p.terrain || 'Plains')} (${t('defShort')} ${ti.def}, ${t('movShort')} ${ti.mov})${mStr}${occStr}${vpStr}${incStr}`;
    }
    parts.push(provSummary);
  }
  if ($('selProvSummary')) $('selProvSummary').textContent = provSummary;

  if (selArmy != null && state.armies?.[selArmy]) {
    const a = state.armies[selArmy];
    const sup = a.supplied ? t('supplied') : t('unsupplied');
    const moving = Boolean(a.movement && a.movement.path && a.movement.path.length);
    if (a.air_mission) {
      const mKind = { Bombard: t('btnBombard'), Strike: t('airStrikeLbl'), Intercept: t('airInterceptLbl'), Patrol: t('airPatrolLbl') }[a.air_mission.kind] || t('airReconLbl');
      const phase = a.air_mission.returning ? t('returningBase') : t('headingTo', { p: state.provinces[a.air_mission.target]?.name || '?' });
      const intercept = airInterceptStatus(a);
      const interceptTxt = intercept ? ` · ${intercept.label}` : '';
      parts.push(`${t('armyWord')} #${a.id} (${a.units.length} ${t('unitsShort')}) · ${mKind}: ${phase}${interceptTxt}`);
    } else if (a.bombard_target != null) {
      parts.push(`${t('armyWord')} #${a.id} (${a.units.length} ${t('unitsShort')}) · ${t('bombarding', { p: state.provinces[a.bombard_target]?.name || '?' })}`);
    } else if (moving) {
      const eta = estimateArmyEtaTicks(a);
      const dest = state.provinces[a.movement.path[a.movement.path.length - 1]]?.name || '?';
      const tag = a.paused ? t('paused') : a.attack_target != null ? t('assault') : t('marching');
      parts.push(`${t('armyWord')} #${a.id} (${a.units.length} ${t('unitsShort')}) · ${sup} · ${tag} ${t('toWord')} ${dest} — ${formatEta(eta)}`);
    } else if (a.stance === 'Fortified') {
      parts.push(`${t('armyWord')} #${a.id} (${a.units.length} ${t('unitsShort')}) · ${sup} · ${t('fortified')} (+${state.config?.fortify_defense_bonus ?? 3} ${t('defShort')})`);
    } else {
      parts.push(`${t('armyWord')} #${a.id} (${a.units.length} ${t('unitsShort')}) · ${sup}`);
    }
    if (orderMode === 'retreat') parts.push(t('clickRetreatHint'));
    else if (orderMode === 'attack') parts.push(t(armyIsPureAir(a) && state.config?.ordnance ? 'clickBombardHint' : 'clickAttackHint'));
    else if (orderMode === 'air_recon') parts.push(t(state?.config?.aggressive_air_patrol ? 'clickAggressivePatrolHint' : 'clickAirReconHint'));
    else if (orderMode === 'route') {
      const wNames = routeWaypoints.map((wp, index) => state.provinces[wp.id ?? wp]?.name || (wp.point ? `Ponto ${index + 1}` : wp)).join(' → ');
      parts.push(routeWaypoints.length ? t('routeConfirmHint', { w: wNames }) : t('clickRouteHint'));
    } else {
      parts.push(t('clickMoveHint'));
    }
  } else if (orderMode === 'missile' && missileFromProv != null) {
    parts.push(selArmy == null ? t('clickMissileHint', { p: state.provinces[missileFromProv]?.name || missileFromProv }) : t('clickGuidedMissileHint'));
  }
  $('sel').textContent = parts.length ? parts.join(' — ') : t('selArmyHint');
  if (activeTab === 'army') renderRoster();
  if (activeTab === 'province') {
    renderBuildings();
    renderProductionButtons();
  }
  renderResearch();
  renderIntel();
  renderVpBoard();

  if (activeTab === 'province') {
    const qLines = [];
    (state.production || []).forEach(o => {
      qLines.push(`[${t('qUnit')}] ${productionModelLabel(o)} · ${state.provinces[o.province]?.name || o.province} (${formatEta(o.ticks_left)})`);
    });
    (state.constructions || []).forEach(c => {
      qLines.push(`[${t('qBuilding')}] ${bldgLabel(c.kind)} · ${state.provinces[c.province]?.name || c.province} (${formatEta(c.ticks_left)})`);
    });
    (state.missiles || []).forEach(ms => {
      qLines.push(`[${t('qMissile')} #${ms.id}] → ${state.provinces[ms.target]?.name || ms.target} (${formatEta(ms.ticks_left)})`);
    });
    const ordnance = state.players?.[me()]?.ordnance;
    if (ordnance) qLines.unshift(t('ordnanceStock', ordnance));
    $('queue').textContent = qLines.length ? qLines.join('\n') : t('queueEmpty');
  }

  if (activeTab === 'diplomacy') renderDiplomacy();
  syncWarHud();
}

function onProvince(id, lngLat = null) {
  if (routeEditor) return;
  if (orderMode === 'missile' && missileFromProv != null) {
    if (id == null || selArmy != null) return;
    send({ type: 'LaunchTacticalMissile', from_province: missileFromProv, target_province: id });
    orderMode = 'idle';
    missileFromProv = null;
    clearOrderPreview();
    render();
    return;
  }
  const cur = state?.armies?.[selArmy];
  const pureAir = cur?.owner === me() && armyIsPureAir(cur);
  if (pureAir && orderMode === 'attack' && state.config?.ordnance) {
    const coords = lngLat ? wrapLonLat([lngLat.lng, lngLat.lat]) : centroids[id];
    if (!coords) return;
    const point = coords.map(value => Math.round(value * 1e6));
    selectedArmyIds().forEach(army => send({ type: 'BombardPoint', army, point }));
    orderMode = 'idle';
    clearOrderPreview();
    render();
    return;
  }
  if (lngLat && pureAir && ['idle', 'move', 'air_recon', 'route'].includes(orderMode)) {
    const [lon, lat] = wrapLonLat([lngLat.lng, lngLat.lat]);
    const point = [Math.round(lon * 1e6), Math.round(lat * 1e6)];
    const base = airTransferTarget(id, lngLat);
    if (orderMode === 'route') {
      if (routeWaypoints.length >= 17) return;
      const previous = routeWaypoints.at(-1);
      if (!previous || previous.point[0] !== point[0] || previous.point[1] !== point[1]) {
        routeWaypoints.push({ id, point, coord: [lon, lat], base });
      }
      render();
      return;
    }
    if (orderMode !== 'move' || !base) {
      selectedArmyIds().forEach(army => send({ type: 'FlyToPoint', army, point, patrol: true }));
      orderMode = 'idle';
      clearOrderPreview();
      render();
      return;
    }
  }
  if (cur && orderMode !== 'idle') {
    if (orderMode === 'route') {
      if (armyIsPureAir(cur) && !provinceHasAlliedAirbase(id)) {
        logMsg('Aeronaves só podem transferir para uma Base Aérea aliada. Use Atacar ou Recon Aéreo.', true);
        return;
      }
      if (routeWaypoints[routeWaypoints.length - 1] !== id) {
        routeWaypoints.push(id);
        showShortcutFeedback(`Waypoint ${routeWaypoints.length} marcado — clique em "Enviar Rota" na aba Exército`);
      }
      render();
      return;
    }
    if (orderMode === 'air_recon') {
      const selected = selectedArmyIds();
      selected.forEach(armyId => {
        const reason = airMissionBlockReason(state.armies?.[armyId], id);
        if (reason) logMsg(`#${armyId} · ${commandErrorText(reason)}`, true);
        else send({ type: 'LaunchAirMission', army: armyId, target: id, mission: 'Patrol' });
      });
      orderMode = 'idle';
      clearOrderPreview();
      render();
      return;
    }
    const isReversingMove = orderMode === 'move' && Boolean(cur.movement?.path?.length) && id === cur.location;
    const isAirAttack = orderMode === 'attack' && pureAir;
    if (id !== cur.location || isReversingMove || isAirAttack) {
      if (orderMode === 'retreat') {
        selectedArmyIds().forEach(armyId => send({ type: 'RetreatArmy', army: armyId, to: id }));
      } else if (orderMode === 'attack') {
        selectedArmyIds().forEach(armyId => {
          const groupedArmy = state.armies?.[armyId];
          const units = (groupedArmy?.units || []).map(uid => state.units?.[uid]).filter(Boolean);
          const allAircraft = units.length > 0 && units.every(u => u.kind === 'Aircraft');
          const hasNavy = units.some(u => u.kind === 'Navy');
          const fromSea = Boolean(state.provinces?.[groupedArmy?.location]?.is_sea);
          const targetLand = !state.provinces?.[id]?.is_sea;
          if (allAircraft) {
            const reason = airMissionBlockReason(groupedArmy, id);
            if (reason) logMsg(`#${armyId} · ${commandErrorText(reason)}`, true);
            else send({ type: 'LaunchAirMission', army: armyId, target: id, mission: 'Strike' });
          }
          else if (hasNavy && fromSea && targetLand) send({ type: 'NavalBombard', army: armyId, target: id });
          else send({ type: 'AttackProvince', army: armyId, target: id });
        });
      } else if (orderMode === 'move') {
        if (armyIsPureAir(cur) && !provinceHasAlliedAirbase(id)) {
          logMsg('Aeronaves só podem transferir para uma Base Aérea aliada. Use Atacar ou Recon Aéreo.', true);
          orderMode = 'idle';
          clearOrderPreview();
          render();
          return;
        }
        selectedArmyIds().forEach(armyId => send({ type: 'MoveArmy', army: armyId, to: id }));
      }
      orderMode = 'idle';
      clearOrderPreview();
      selProv = null;
      selCountryIso = null;
      render();
      return;
    }
  }
  selArmy = null;
  orderMode = 'idle';
  routeWaypoints = [];
  checkedUnits.clear();
  selProv = id;
  selCountryIso = provMeta[id]?.isSea ? null : (provMeta[id]?.country || null);
  if (!isMobileViewport()) setActiveTab('province', false);
  render();
}


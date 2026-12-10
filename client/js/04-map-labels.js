// Donos de país e rótulos HTML de países/províncias no mapa.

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

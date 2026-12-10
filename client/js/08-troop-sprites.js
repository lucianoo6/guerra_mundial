// ===== Sprites de tropas no mapa =====
// PNGs pré-gerados (troops/), servidos por /troops/:id/:direção (?size=128, ?mask=1).
// A máscara de equipe é tingida com a cor da facção no cliente e o resultado fica em cache.
const SPRITE_MIN_ZOOM = 4.2;
const SPRITE_MIN_PX = 48;
const SPRITE_MAX_PX = 96;
const SPRITE_PX_PER_ZOOM = 12;
const SPRITE_HIRES_DEVICE_PX = 140;
const SPRITE_DIRECTIONS = ['norte', 'nordeste', 'leste', 'sudeste', 'sul', 'sudoeste', 'oeste', 'noroeste'];
const SPRITE_DEFAULT_DIR = 'sudeste';
const SPRITE_SAFE_TRANSFORMS = new Set(['scaleX(-1)']);
const TEAM_TINT_STRENGTH = 0.85;
const UNIT_KIND_CATEGORY = { Tank: 'tank', Mechanized: 'mechanized', Artillery: 'artillery', Infantry: 'infantry', Aircraft: 'aircraft', Navy: 'navy' };
let troopByCategory = null; // fallback por categoria
let troopById = {};
const spriteCache = new Map(); // chave -> { status: 'loading' | 'ready' | 'error', canvas }
let spriteRenderQueued = false;

async function loadTroopCatalog() {
  try {
    const r = await fetch('/api/troops');
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    const list = await r.json();
    const byCat = {};
    troopById = {};
    for (const troop of Array.isArray(list) ? list : []) {
      if (!troop || typeof troop.id !== 'string' || typeof troop.category !== 'string') continue;
      const cur = byCat[troop.category];
      const isProc = troop.id.startsWith('proc-');
      if (!cur || (isProc && !cur.id.startsWith('proc-'))) byCat[troop.category] = troop;
      troopById[troop.id] = troop;
    }
    troopByCategory = byCat;
  } catch (err) {
    console.warn('Catálogo de tropas indisponível; mantendo símbolos SVG.', err);
    troopByCategory = {};
  }
  scheduleArmyRender();
}

function scheduleArmyRender() {
  if (spriteRenderQueued) return;
  spriteRenderQueued = true;
  requestAnimationFrame(() => {
    spriteRenderQueued = false;
    if (state && mapReady) {
      renderArmies();
      renderProps();
      renderUnitPanel(selArmy != null ? state.armies?.[selArmy] : null);
      renderProvPanel();
    }
  });
}

// Direção de tela (8 setores, norte = para cima) do trecho atual do movimento ou órbita de patrulha aérea.
function armyScreenDirection(army, now = performance.now()) {
  if (!map) return null;
  const mv = army.movement;
  if (airMissionLoiters(army.air_mission) && !army.air_mission.returning && (!mv || !mv.path || !mv.path.length)) {
    const bearing = patrolOrbitBearing(army);
    const mapBearing = typeof map.getBearing === 'function' ? (map.getBearing() || 0) : 0;
    const deg = ((bearing + 90 - mapBearing) % 360 + 360) % 360;
    return SPRITE_DIRECTIONS[Math.round(deg / 45) % 8];
  }
  if (!mv || !mv.path || !mv.path.length) return null;
  const navy = usesSeaMovementLine(army);
  let from = armyAnchor(army.location, mv.path[0], navy);
  let to = armyAnchor(mv.path[0], army.location, navy);
  from = army.air_mission?.leg_origin?.map(value => value / 1e6) || from;
  const flightPoint = army.air_mission?.point?.map(value => value / 1e6);
  if (flightPoint) {
    if (army.air_mission.returning) from = flightPoint;
    else to = flightPoint;
  }
  if (!from || !to) return null;
  if (navy || (!armyHasOnlyAircraft(army) && landRouteBetween(army.location, mv.path[0]))) {
    const at = alongLine(armyLeg(army.location, mv.path[0], navy), armyMoveFraction(army, performance.now()));
    from = at.from;
    to = at.to;
  }
  let toLon = to[0];
  if (toLon - from[0] > 180) toLon -= 360;
  else if (from[0] - toLon > 180) toLon += 360;
  const a = map.project(from);
  const b = map.project([toLon, to[1]]);
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  if (Math.hypot(dx, dy) < 0.5) return null;
  const deg = (Math.atan2(dx, -dy) * 180 / Math.PI + 360) % 360;
  return SPRITE_DIRECTIONS[Math.round(deg / 45) % 8];
}

function closestSpriteDirection(images, direction) {
  const index = SPRITE_DIRECTIONS.indexOf(direction);
  for (let step = 0; step <= 4; step++) {
    const clockwise = SPRITE_DIRECTIONS[(index + step) % 8];
    const counterclockwise = SPRITE_DIRECTIONS[(index - step + 8) % 8];
    if (images?.[clockwise]) return clockwise;
    if (images?.[counterclockwise]) return counterclockwise;
  }
  return direction;
}

function loadSpriteImage(url) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error(`falha ao carregar ${url}`));
    img.src = url;
  });
}

function hexToRgb(hex) {
  const n = parseInt(String(hex).replace('#', ''), 16);
  return Number.isFinite(n) ? [(n >> 16) & 255, (n >> 8) & 255, n & 255] : [128, 128, 128];
}

// Recolore os pixels marcados na máscara preservando o sombreamento do sprite.
function tintSpriteWithMask(base, mask, color) {
  const w = base.naturalWidth;
  const h = base.naturalHeight;
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(base, 0, 0);
  if (!mask) return canvas;
  const maskCanvas = document.createElement('canvas');
  maskCanvas.width = w;
  maskCanvas.height = h;
  const mctx = maskCanvas.getContext('2d', { willReadFrequently: true });
  mctx.drawImage(mask, 0, 0, w, h);
  const m = mctx.getImageData(0, 0, w, h).data;
  const img = ctx.getImageData(0, 0, w, h);
  const px = img.data;
  const [cr, cg, cb] = hexToRgb(color);
  for (let i = 0; i < px.length; i += 4) {
    const k = (m[i] / 255) * TEAM_TINT_STRENGTH;
    if (k <= 0) continue;
    const lum = (0.299 * px[i] + 0.587 * px[i + 1] + 0.114 * px[i + 2]) / 255;
    const shade = Math.min(1.6, 0.35 + lum * 2.2);
    px[i] += (cr * shade - px[i]) * k;
    px[i + 1] += (cg * shade - px[i + 1]) * k;
    px[i + 2] += (cb * shade - px[i + 2]) * k;
  }
  ctx.putImageData(img, 0, 0);
  return canvas;
}

// Carrega imagem + máscara, tinge com `color` (ou sem tinta se color/máscara faltar) e guarda em cache.
function requestTintedImage(key, baseUrl, maskUrl, color, label) {
  const hit = spriteCache.get(key);
  if (hit) return hit;
  const entry = { status: 'loading', canvas: null };
  spriteCache.set(key, entry);
  const maskLoad = color && maskUrl ? loadSpriteImage(maskUrl).catch(() => null) : Promise.resolve(null);
  Promise.all([loadSpriteImage(baseUrl), maskLoad])
    .then(([img, mask]) => {
      entry.canvas = tintSpriteWithMask(img, mask, color);
      entry.status = 'ready';
    })
    .catch(err => {
      entry.status = 'error';
      console.warn('Sprite indisponível:', label, err);
    })
    .finally(scheduleArmyRender);
  return entry;
}

function variantUrls(base, small) {
  const sizeQ = small ? 'size=128' : '';
  return {
    baseUrl: sizeQ ? `${base}?${sizeQ}` : base,
    maskUrl: `${base}?mask=1${sizeQ ? '&' + sizeQ : ''}`,
  };
}

function requestTintedSprite(troop, dir, small, color) {
  const key = `${troop.id}|${dir}|${small ? 128 : 256}|${color}`;
  const { baseUrl, maskUrl } = variantUrls(`/troops/${encodeURIComponent(troop.id)}/${dir}`, small);
  const effectiveMaskUrl = troop.has_mask ? maskUrl : null;
  return { key, entry: requestTintedImage(key, baseUrl, effectiveMaskUrl, color, `${troop.id}/${dir}`) };
}

function spriteDisplayPx() {
  const z = map ? map.getZoom() : SPRITE_MIN_ZOOM;
  return Math.max(SPRITE_MIN_PX, Math.min(SPRITE_MAX_PX, SPRITE_MIN_PX + (z - SPRITE_MIN_ZOOM) * SPRITE_PX_PER_ZOOM));
}

// Devolve o sprite pronto para o exército (ou null para manter o símbolo SVG).
function resolveArmySprite(army, kind, fac, m, scale, displayPx) {
  if (!troopByCategory) return null;
  const definitionId = (army.units || []).map(uid => state?.unit_definitions?.[uid]).find(Boolean);
  const troop = armyUsesTransport(army) ? troopById[TRANSPORT_SHIP_ID]
    : (definitionId && troopById[definitionId]) || troopByCategory[UNIT_KIND_CATEGORY[kind]];
  if (!troop) return null;
  m.spriteDir = armyScreenDirection(army) || m.spriteDir || SPRITE_DEFAULT_DIR;
  const dir = closestSpriteDirection(troop.images, m.spriteDir);
  const size = displayPx * troopScaleFactor(troop.scale_level);
  const small = size * scale * (window.devicePixelRatio || 1) <= SPRITE_HIRES_DEVICE_PX;
  const { key, entry } = requestTintedSprite(troop, dir, small, fac.color);
  if (entry.status !== 'ready') {
    // Reaproveita apenas outro ângulo do mesmo veículo enquanto carrega.
    return m.spriteKey?.startsWith(`${troop.id}|`)
      ? { key: m.spriteKey, canvas: null, transform: m.spriteTransform, size } : null;
  }
  const raw = troop.transforms ? troop.transforms[dir] : '';
  const transform = SPRITE_SAFE_TRANSFORMS.has(raw) ? raw : '';
  return { key, canvas: entry.canvas, transform, size };
}

function applyArmySprite(m, sprite) {
  if (sprite.canvas && m.spriteKey !== sprite.key) {
    m.spriteCanvas.width = sprite.canvas.width;
    m.spriteCanvas.height = sprite.canvas.height;
    const ctx = m.spriteCanvas.getContext('2d');
    ctx.clearRect(0, 0, sprite.canvas.width, sprite.canvas.height);
    ctx.drawImage(sprite.canvas, 0, 0);
    m.spriteKey = sprite.key;
    m.spriteTransform = sprite.transform;
  }
  m.spriteCanvas.style.transform = m.spriteTransform || '';
}


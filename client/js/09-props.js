// ===== Construções (props) no mapa =====
// Camada de símbolos do MapLibre: desenhada junto com o mapa (sem atraso nem degraus no zoom),
// com escala contínua por zoom e cada construção tingida pela cor do dono da província.
const PROP_MIN_ZOOM = 4.6;
const PROP_FADE_ZOOM = 4.9;
const PROP_3D_MIN_ZOOM = 5.2; // a partir daqui a CustomLayer WebGL2 extruda o volume 3D pelo heightmap
const PROP_HIRES_ZOOM = 6.5; // troca 128 px -> 256 px sem cintilação (sem mipmap no MapLibre)
const PROP_REF_ZOOM = 8;
const PROP_REF_PX = 128; // tamanho lógico fixo em zoom 8 (2^z mantém área geográfica constante)
const PROP_IMAGE_PX = 128; // tamanho lógico das imagens (128 px = 1x, 256 px = 2x)
const PROP_MERC_SIZE = PROP_REF_PX / (512 * Math.pow(2, PROP_REF_ZOOM)); // tamanho geográfico fixo em Mercator
const PROP_3D_HEIGHT_MERC = PROP_MERC_SIZE * 0.44; // altura 3D máxima (3.155 m no airbase, proporcional em cada instalação)
// Proporção realista em planta (Base Aérea e Porto grandes; Quartel, Fortificação e Radar compactos)
const PROP_SIZE_RATIO = {
  airbase: 1.65,
  port: 1.38,
  factory: 1.00,
  depot: 0.90,
  barracks: 0.78,
  fortification: 0.72,
  radar: 0.68,
};
const PROP_3D_HEIGHT_RATIO = {
  airbase: 1.0,
  factory: 0.96,
  port: 0.89,
  radar: 0.74,
  depot: 0.65,
  barracks: 0.50,
  fortification: 0.45,
};
const PROP_SPACING = 1.15; // espaçamento entre complexos no plano do chão
const PROP_PORT_LIFT = 0; // porto ancorado diretamente sobre a linha da costa
const PROP_LIFT = 0.96; // posiciona os complexos ao redor do centro da província
const PROP_ACTIVE_ALPHA = 0.92; // leve transparência para integrar à textura do satélite
const PROP_DESTROYED_ALPHA = 0.45;
const PROP_SOURCE = 'province-props';
const PROP_3D_LAYER = 'province-props-3d';
const PROP_ASSET_VERSION = 'sat90i';
const BUILDING_PROP = {
  Barracks: 'barracks', Factory: 'factory', Airbase: 'airbase', Port: 'port',
  SupplyDepot: 'depot', Fortification: 'fortification', RadarStation: 'radar', MunitionsPlant: 'factory',
};
const BUILDING_PROP_ORDER = ['Fortification', 'Barracks', 'Factory', 'SupplyDepot', 'Airbase', 'Port', 'RadarStation'];

function requestPropSprite(name, color, small = false) {
  const sz = small ? 128 : 256;
  const sizeQ = small ? '&size=128' : '';
  const key = `prop:${name}|${PROP_ASSET_VERSION}|${sz}|${color || 'none'}`;
  const baseUrl = `/assets/props/${name}?v=${PROP_ASSET_VERSION}${sizeQ}`;
  const maskUrl = `/assets/props/${name}?mask=1&v=${PROP_ASSET_VERSION}${sizeQ}`;
  return requestTintedImage(key, baseUrl, maskUrl, color, `prop/${name}@${sz}`);
}

// Registra no mapa a imagem tingida (128 px para zoom baixo ou 256 px para zoom alto) com gradação de satélite.
function ensurePropImage(name, color, destroyed, small = false) {
  const entry = requestPropSprite(name, color, small);
  if (entry.status !== 'ready') return null;
  const sz = small ? 128 : 256;
  const id = `prop-${PROP_ASSET_VERSION}-${sz}-${name}-${(color || 'none').replace('#', '')}${destroyed ? '-x' : ''}`;
  if (map.hasImage(id)) return id;
  const src = entry.canvas;
  const w = src.width, h = src.height;
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const ctx = c.getContext('2d', { willReadFrequently: true });
  // Detecta se o sprite é um bloco quadrado opaco (procedural) ou silhueta transparente recortada
  const probe = src.getContext('2d', { willReadFrequently: true }).getImageData(4, 4, 1, 1).data[3];
  const isOpaqueSquare = probe > 180;
  // Gradação realista de satélite (menos brilho artificial, tons terrosos compatíveis com Esri Imagery)
  ctx.filter = destroyed
    ? 'grayscale(1) brightness(0.54) contrast(1.14)'
    : 'brightness(0.75) contrast(1.12) saturate(0.76) sepia(0.10)';
  if (isOpaqueSquare) {
    // Recorta 2.5% da borda dura externa e expande levemente para eliminar a moldura preta quadrada
    const pad = Math.round(w * 0.025);
    ctx.drawImage(src, pad, pad, w - pad * 2, h - pad * 2, 0, 0, w, h);
  } else {
    ctx.drawImage(src, 0, 0, w, h);
  }
  ctx.filter = 'none';
  const imgData = ctx.getImageData(0, 0, w, h);
  if (isOpaqueSquare) {
    // Vinheta suave nas bordas para o pátio de concreto se fundir organicamente ao terreno
    const d = imgData.data;
    const edge = w * 0.13;
    for (let y = 0; y < h; y++) {
      const dy = Math.min(y, h - 1 - y);
      const fy = dy >= edge ? 1 : dy / edge;
      for (let x = 0; x < w; x++) {
        const dx = Math.min(x, w - 1 - x);
        const fx = dx >= edge ? 1 : dx / edge;
        const f = fx * fy;
        if (f < 1) {
          const smooth = f * f * (3 - 2 * f);
          const idx = (y * w + x) * 4 + 3;
          d[idx] = Math.round(d[idx] * smooth);
        }
      }
    }
    ctx.putImageData(imgData, 0, 0);
  }
  map.addImage(id, imgData, { pixelRatio: w / PROP_IMAGE_PX });
  return id;
}

function ensurePropLayer() {
  if (map.getSource(PROP_SOURCE)) return;
  map.addSource(PROP_SOURCE, { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
  map.addLayer({
    id: PROP_SOURCE,
    type: 'symbol',
    source: PROP_SOURCE,
    minzoom: PROP_MIN_ZOOM,
    layout: {
      'icon-image': ['step', ['zoom'], ['get', 'iconLo'], PROP_HIRES_ZOOM, ['get', 'iconHi']],
      'icon-size': ['interpolate', ['exponential', 2], ['zoom'],
        4, ['*', ['coalesce', ['get', 'scale'], 1], (PROP_REF_PX / PROP_IMAGE_PX) / Math.pow(2, PROP_REF_ZOOM - 4)],
        PROP_REF_ZOOM, ['*', ['coalesce', ['get', 'scale'], 1], PROP_REF_PX / PROP_IMAGE_PX]],
      'icon-offset': ['get', 'offset'],
      'icon-rotate': ['get', 'rotate'],
      'icon-anchor': 'center',
      'icon-pitch-alignment': 'map',
      'icon-rotation-alignment': 'map',
      'icon-allow-overlap': true,
      'icon-ignore-placement': true,
      'symbol-sort-key': ['get', 'sortKey'],
    },
    paint: {
      'icon-opacity': (typeof mapGlobeMode !== 'undefined' && mapGlobeMode)
        ? ['interpolate', ['linear'], ['zoom'],
            PROP_MIN_ZOOM, 0,
            PROP_FADE_ZOOM, ['case', ['get', 'destroyed'], PROP_DESTROYED_ALPHA, PROP_ACTIVE_ALPHA]]
        : ['interpolate', ['linear'], ['zoom'],
            PROP_MIN_ZOOM, 0,
            PROP_FADE_ZOOM, ['case', ['get', 'destroyed'], PROP_DESTROYED_ALPHA, PROP_ACTIVE_ALPHA],
            PROP_3D_MIN_ZOOM, ['case', ['get', 'destroyed'], PROP_DESTROYED_ALPHA, PROP_ACTIVE_ALPHA],
            PROP_3D_MIN_ZOOM + 0.15, 0.001],
    },
  });
  ensureProp3DLayer();
  map.on('click', PROP_SOURCE, e => {
    if (orderMode !== 'idle' || missileMode || spyMode) return;
    const f = e.features?.[0];
    if (!f?.properties) return;
    const pid = Number(f.properties.province);
    const kind = String(f.properties.kind || '');
    if (!Number.isFinite(pid) || !kind) return;
    if (e.originalEvent) e.originalEvent.__propHandled = true;
    selArmy = null;
    selProv = pid;
    selBldgKind = kind;
    render();
  });
  map.on('mouseenter', PROP_SOURCE, () => {
    if (orderMode === 'idle' && !missileMode && !spyMode) map.getCanvas().style.cursor = 'pointer';
  });
  map.on('mouseleave', PROP_SOURCE, () => {
    if (orderMode === 'idle' && !missileMode && !spyMode) map.getCanvas().style.cursor = '';
  });
}

function provinceProps(p) {
  if (!p || p.is_sea || !p.buildings) return [];
  return BUILDING_PROP_ORDER.filter(k => p.buildings[k] && BUILDING_PROP[k]).map(k => p.buildings[k]);
}

// Porto é desenhado na beira-mar (ponto de costa da primeira zona de mar vizinha).
function portCoastPoint(pid) {
  const p = state.provinces[pid];
  if (!p?.buildings?.Port) return null;
  const anchors = provCoast[pid];
  if (!anchors) return null;
  const first = Object.keys(anchors).sort((a, b) => Number(a) - Number(b))[0];
  const land = first != null ? anchors[first]?.land : null;
  return Array.isArray(land) && land.length === 2 ? land : null;
}

function propHash(pid, kind, salt = 0) {
  let h = (Number(pid) * 2654435761 + salt * 2246822519) >>> 0;
  for (let i = 0; i < kind.length; i++) h = Math.imul(h ^ kind.charCodeAt(i), 1597334677) >>> 0;
  return (h % 10000) / 10000; // [0, 1)
}

function propFeatures() {
  const features = [];
  for (const pid in state.provinces) {
    const p = state.provinces[pid];
    const list = provinceProps(p);
    const c = centroids[pid];
    if (!list.length || !c) continue;
    const color = p.owner != null ? factionOf(p.owner)?.color : null;
    const portLand = portCoastPoint(pid);
    const row = portLand ? list.filter(b => b.kind !== 'Port') : list;
    if (portLand) {
      const port = p.buildings.Port;
      const destroyed = !(port.hp > 0);
      const iconLo = ensurePropImage(BUILDING_PROP.Port, color, destroyed, true);
      const iconHi = ensurePropImage(BUILDING_PROP.Port, color, destroyed, false);
      if (iconLo || iconHi) {
        const portScale = PROP_SIZE_RATIO.port || 1;
        const portRot = Math.round((propHash(pid, 'Port', 3) - 0.5) * 18);
        const dy = -PROP_IMAGE_PX * PROP_PORT_LIFT;
        features.push({
          type: 'Feature',
          geometry: { type: 'Point', coordinates: portLand },
          properties: {
            iconLo: iconLo || iconHi,
            iconHi: iconHi || iconLo,
            destroyed,
            province: Number(pid),
            kind: 'Port',
            scale: portScale,
            offset: [0, dy / portScale],
            offsetMerc: [0, dy],
            rotate: portRot,
            sortKey: -portLand[1] + dy / 100000,
          },
        });
      }
    }
    const rowScales = row.map(b => PROP_SIZE_RATIO[BUILDING_PROP[b.kind]] || 1);
    const rowXs = [];
    let cursorX = 0;
    for (let i = 0; i < row.length; i++) {
      if (i > 0) cursorX += (rowScales[i - 1] + rowScales[i]) * 0.52 + 0.16;
      rowXs.push(cursorX);
    }
    const midX = rowXs.length ? (rowXs[0] + rowXs[rowXs.length - 1]) * 0.5 : 0;
    row.forEach((b, i) => {
      const destroyed = !(b.hp > 0);
      const propName = BUILDING_PROP[b.kind];
      const sc = rowScales[i];
      const iconLo = ensurePropImage(propName, color, destroyed, true);
      const iconHi = ensurePropImage(propName, color, destroyed, false);
      if (!iconLo && !iconHi) return;
      // Desalinhamento orgânico determinístico proporcional ao porte de cada instalação
      const jx = (propHash(pid, b.kind, 1) - 0.5) * 0.24;
      const jy = (propHash(pid, b.kind, 2) - 0.5) * 0.38 + (row.length > 1 ? (i % 2 === 0 ? -0.20 : 0.20) : 0);
      const rot = Math.round((propHash(pid, b.kind, 3) - 0.5) * 28);
      const dx = ((rowXs[i] - midX) + jx) * PROP_IMAGE_PX;
      const dy = -(PROP_LIFT + Math.max(0, sc - 1) * 0.35 + jy) * PROP_IMAGE_PX;
      features.push({
        type: 'Feature',
        geometry: { type: 'Point', coordinates: c },
        properties: {
          iconLo: iconLo || iconHi,
          iconHi: iconHi || iconLo,
          destroyed,
          province: Number(pid),
          kind: b.kind,
          scale: sc,
          offset: [dx / sc, dy / sc],
          offsetMerc: [dx, dy],
          rotate: rot,
          sortKey: -c[1] + dy / 100000,
        },
      });
    });
  }
  return features;
}

let lastPropSig = '';
let prop3DInstances = [];
let prop3DLayerReady = false;

function createProp3DLayer() {
  const GRID = 44; // 44x44 grade subdividida leve (3.872 triângulos por base visível)
  const VS = `#version 300 es
precision highp float;
in vec2 aUV;
uniform mat4 uMatrix;
uniform vec2 uCenter;
uniform vec2 uRot;
uniform float uSize;
uniform float uHs;
uniform sampler2D uH;
out vec2 vUV;
void main() {
  float h = textureLod(uH, aUV, 0.0).r * uHs;
  vec2 local = (aUV - 0.5) * uSize;
  vec2 rot = vec2(local.x * uRot.x - local.y * uRot.y, local.x * uRot.y + local.y * uRot.x);
  vUV = aUV;
  gl_Position = uMatrix * vec4(uCenter + rot, h, 1.0);
}`;
  const FS = `#version 300 es
precision highp float;
in vec2 vUV;
out vec4 o;
uniform sampler2D uCor;
uniform sampler2D uH;
uniform float uAlpha;
uniform float uDestroyed;
void main() {
  vec4 c = texture(uCor, vUV);
  if (c.a < 0.22) discard;
  float aa = smoothstep(0.22, 0.72, c.a);
  float t = 1.0 / 256.0;
  float hl = texture(uH, vUV - vec2(t, 0.0)).r;
  float hr = texture(uH, vUV + vec2(t, 0.0)).r;
  float hu = texture(uH, vUV - vec2(0.0, t)).r;
  float hd = texture(uH, vUV + vec2(0.0, t)).r;
  vec2 grad = vec2(hr - hl, hd - hu) * 48.0;
  float sl = length(grad);
  // Escurece sutilmente paredes verticais para reforçar leitura de volume 3D + gradação satélite
  vec3 col = c.rgb * (1.0 - 0.34 * smoothstep(0.45, 2.4, sl));
  float lum = dot(col, vec3(0.299, 0.587, 0.114));
  col = mix(vec3(lum), col, uDestroyed > 0.5 ? 0.0 : 0.80);
  col = (col - 0.5) * 1.08 + 0.5;
  col *= (uDestroyed > 0.5 ? 0.56 : 0.82);
  o = vec4(clamp(col, 0.0, 1.0), aa * uAlpha);
}`;

  const corTexCache = new Map(); // `${name}|${color}` -> WebGLTexture
  const hTexCache = new Map(); // name -> { tex, ready }
  let prog = null, vao = null, idxCount = 0, uLoc = {};

  function compile(gl, type, src) {
    const sh = gl.createShader(type);
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      console.warn('prop3D shader err:', gl.getShaderInfoLog(sh));
      gl.deleteShader(sh);
      return null;
    }
    return sh;
  }

  function makeTex(gl, img, mips) {
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
    if (mips) {
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    } else {
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    }
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return tex;
  }

  function getHeightTex(gl, name) {
    let rec = hTexCache.get(name);
    if (rec) return rec;
    rec = { tex: null, ready: false };
    hTexCache.set(name, rec);
    const hUrl = `/assets/props/${name}?height=1&v=${PROP_ASSET_VERSION}`;
    loadSpriteImage(hUrl)
      .then(hImg => {
        rec.tex = makeTex(gl, hImg, false);
        rec.ready = true;
        map?.triggerRepaint();
      })
      .catch(err => console.warn('prop3D height err:', name, err));
    return rec;
  }

  function getTintedCorTex(gl, name, color) {
    const key = `${name}|${color || 'none'}`;
    const hit = corTexCache.get(key);
    if (hit) return hit;
    const entry = requestPropSprite(name, color, false);
    if (entry.status !== 'ready' || !entry.canvas) return null;
    const tex = makeTex(gl, entry.canvas, true);
    corTexCache.set(key, tex);
    return tex;
  }

  return {
    id: PROP_3D_LAYER,
    type: 'custom',
    renderingMode: '3d',
    onAdd(mapInst, gl) {
      if (!(gl instanceof WebGL2RenderingContext)) {
        console.warn('prop3D requer WebGL2; mantendo camada 2D.');
        return;
      }
      const vs = compile(gl, gl.VERTEX_SHADER, VS);
      const fs = compile(gl, gl.FRAGMENT_SHADER, FS);
      if (!vs || !fs) return;
      prog = gl.createProgram();
      gl.attachShader(prog, vs);
      gl.attachShader(prog, fs);
      gl.linkProgram(prog);
      if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
        console.warn('prop3D link err:', gl.getProgramInfoLog(prog));
        prog = null;
        return;
      }
      uLoc = {
        uMatrix: gl.getUniformLocation(prog, 'uMatrix'),
        uCenter: gl.getUniformLocation(prog, 'uCenter'),
        uRot: gl.getUniformLocation(prog, 'uRot'),
        uSize: gl.getUniformLocation(prog, 'uSize'),
        uHs: gl.getUniformLocation(prog, 'uHs'),
        uCor: gl.getUniformLocation(prog, 'uCor'),
        uH: gl.getUniformLocation(prog, 'uH'),
        uAlpha: gl.getUniformLocation(prog, 'uAlpha'),
        uDestroyed: gl.getUniformLocation(prog, 'uDestroyed'),
      };
      const verts = new Float32Array((GRID + 1) * (GRID + 1) * 2);
      let p = 0;
      for (let y = 0; y <= GRID; y++) {
        for (let x = 0; x <= GRID; x++) {
          verts[p++] = x / GRID;
          verts[p++] = y / GRID;
        }
      }
      const indices = new Uint16Array(GRID * GRID * 6);
      let k = 0;
      for (let y = 0; y < GRID; y++) {
        for (let x = 0; x < GRID; x++) {
          const i = y * (GRID + 1) + x;
          indices[k++] = i; indices[k++] = i + 1; indices[k++] = i + GRID + 1;
          indices[k++] = i + 1; indices[k++] = i + GRID + 2; indices[k++] = i + GRID + 1;
        }
      }
      idxCount = indices.length;
      vao = gl.createVertexArray();
      gl.bindVertexArray(vao);
      const vb = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, vb);
      gl.bufferData(gl.ARRAY_BUFFER, verts, gl.STATIC_DRAW);
      const aUV = gl.getAttribLocation(prog, 'aUV');
      gl.enableVertexAttribArray(aUV);
      gl.vertexAttribPointer(aUV, 2, gl.FLOAT, false, 0, 0);
      const ib = gl.createBuffer();
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
      gl.bindVertexArray(null);
      prop3DLayerReady = true;
    },
    render(gl, args) {
      if (typeof mapGlobeMode !== 'undefined' && mapGlobeMode) return;
      if (!prog || !vao || !prop3DInstances.length || !map) return;
      const z = map.getZoom();
      if (z < PROP_3D_MIN_ZOOM) return;
      const matrix = args?.defaultProjectionData?.mainMatrix || args;
      if (!matrix) return;
      const bounds = map.getBounds();
      const padLng = 4.0, padLat = 3.0;
      const minLng = bounds.getWest() - padLng, maxLng = bounds.getEast() + padLng;
      const minLat = bounds.getSouth() - padLat, maxLat = bounds.getNorth() + padLat;

      const fade = Math.min(1, (z - PROP_3D_MIN_ZOOM) / 0.25);
      gl.useProgram(prog);
      gl.bindVertexArray(vao);
      gl.enable(gl.DEPTH_TEST);
      gl.depthFunc(gl.LEQUAL);
      gl.depthMask(true);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.uniformMatrix4fv(uLoc.uMatrix, false, matrix);
      gl.uniform1f(uLoc.uSize, PROP_MERC_SIZE);
      gl.uniform1f(uLoc.uHs, PROP_3D_HEIGHT_MERC);
      gl.uniform1i(uLoc.uCor, 0);
      gl.uniform1i(uLoc.uH, 1);

      let lastCorKey = '', lastHName = '';
      for (let i = 0; i < prop3DInstances.length; i++) {
        const it = prop3DInstances[i];
        if (it.lng < minLng || it.lng > maxLng || it.lat < minLat || it.lat > maxLat) continue;
        const hRec = getHeightTex(gl, it.propName);
        const corTex = getTintedCorTex(gl, it.propName, it.color);
        if (!hRec.ready || !corTex) continue;
        const corKey = `${it.propName}|${it.color || 'none'}`;
        if (corKey !== lastCorKey) {
          gl.activeTexture(gl.TEXTURE0);
          gl.bindTexture(gl.TEXTURE_2D, corTex);
          lastCorKey = corKey;
        }
        if (it.propName !== lastHName) {
          gl.activeTexture(gl.TEXTURE1);
          gl.bindTexture(gl.TEXTURE_2D, hRec.tex);
          lastHName = it.propName;
        }
        const sc = PROP_SIZE_RATIO[it.propName] || 1.0;
        gl.uniform2f(uLoc.uCenter, it.mx, it.my);
        gl.uniform2f(uLoc.uRot, it.cosR, it.sinR);
        gl.uniform1f(uLoc.uSize, PROP_MERC_SIZE * sc);
        gl.uniform1f(uLoc.uHs, PROP_3D_HEIGHT_MERC * (PROP_3D_HEIGHT_RATIO[it.propName] || 0.75));
        gl.uniform1f(uLoc.uAlpha, (it.destroyed ? PROP_DESTROYED_ALPHA : PROP_ACTIVE_ALPHA) * fade);
        gl.uniform1f(uLoc.uDestroyed, it.destroyed ? 1.0 : 0.0);
        gl.drawElements(gl.TRIANGLES, idxCount, gl.UNSIGNED_SHORT, 0);
      }
      gl.bindVertexArray(null);
    },
  };
}

function ensureProp3DLayer() {
  if (!map || map.getLayer(PROP_3D_LAYER)) return;
  try {
    map.addLayer(createProp3DLayer());
  } catch (err) {
    console.warn('Falha ao adicionar camada 3D de construções:', err);
  }
}

function renderProps() {
  if (!map || !mapReady || !state || !state.provinces) return;
  ensurePropLayer();
  const features = propFeatures();
  const sig = features.map(f => `${f.properties.iconLo}|${f.properties.iconHi}|${f.geometry.coordinates.join(',')}`).join(';');
  if (sig === lastPropSig) return;
  lastPropSig = sig;
  map.getSource(PROP_SOURCE).setData({ type: 'FeatureCollection', features });
  // Sincroniza instâncias 3D em coordenadas Mercator (ordenadas por latitude: norte atrás)
  prop3DInstances = features
    .map(f => {
      const [lng, lat] = f.geometry.coordinates;
      const mc = maplibregl.MercatorCoordinate.fromLngLat([lng, lat], 0);
      const [dx, dy] = f.properties.offsetMerc || f.properties.offset || [0, 0];
      const rad = ((f.properties.rotate || 0) * Math.PI) / 180;
      const cosR = Math.cos(rad), sinR = Math.sin(rad);
      const ox = (dx / PROP_IMAGE_PX) * PROP_MERC_SIZE;
      const oy = (dy / PROP_IMAGE_PX) * PROP_MERC_SIZE;
      const pObj = state.provinces?.[f.properties.province];
      const facColor = pObj?.owner != null ? factionOf(pObj.owner)?.color : null;
      return {
        propName: BUILDING_PROP[f.properties.kind] || 'barracks',
        color: facColor,
        lng, lat,
        mx: mc.x + (ox * cosR - oy * sinR),
        my: mc.y + (ox * sinR + oy * cosR),
        cosR, sinR,
        destroyed: Boolean(f.properties.destroyed),
        sortKey: f.properties.sortKey || -lat,
      };
    })
    .sort((a, b) => a.sortKey - b.sortKey);
  if (prop3DLayerReady) map.triggerRepaint();
}

const VISION_KM_PER_LEVEL = 112;

function sensorRingCoords(center, radiusKm, steps = 72, reverse = false) {
  const ring = [];
  for (let i = 0; i <= steps; i++) {
    const idx = reverse ? (steps - i) : i;
    ring.push(destinationKm(center, radiusKm, (idx / steps) * 360));
  }
  return ring;
}


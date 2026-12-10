/* Split the generated land graph wherever two displayed roads cross on land. */
const fs = require('node:fs');
const path = require('node:path');

const output = process.argv[2] || path.join(__dirname, '../data');
const read = file => JSON.parse(fs.readFileSync(path.join(output, file), 'utf8'));
const write = (file, value) => fs.writeFileSync(path.join(output, file), JSON.stringify(value));
const world = read('world.json');
const geo = read('world.geojson');
const curves = JSON.parse(fs.readFileSync(path.join(__dirname, '../data/land-routes.json'), 'utf8'));
const junctionCountry = 'JCT';
if (world.provinces.some(p => p.country === junctionCountry)) {
  throw new Error('Gere o mapa base com build_world.py antes de recriar os entroncamentos.');
}
for (const key of Object.keys(curves)) if (key.includes('JCT_')) delete curves[key];

const eps = 1e-8;
const radians = Math.PI / 180;
const project = ([x, y]) => [x, Math.asinh(Math.tan(y * radians)) / radians];
const unproject = ([x, y]) => [x, Math.atan(Math.sinh(y * radians)) / radians];
const delta = (a, b) => [b[0] - a[0], b[1] - a[1]];
const cross = (a, b) => a[0] * b[1] - a[1] * b[0];
const bins = new Map();
const cell = v => Math.floor(v / 2);
const features = new Map(geo.features.map(f => [f.properties.id, f]));
for (const f of features.values()) {
  if (f.properties.is_sea) continue;
  const polygons = f.geometry.type === 'Polygon' ? [f.geometry.coordinates] : f.geometry.coordinates;
  for (const polygon of polygons) {
    const [outer] = polygon;
    const xs = outer.map(p => p[0]), ys = outer.map(p => p[1]);
    for (let x = cell(Math.min(...xs)); x <= cell(Math.max(...xs)); x++) {
      for (let y = cell(Math.min(...ys)); y <= cell(Math.max(...ys)); y++) {
        const key = x + ',' + y;
        if (!bins.has(key)) bins.set(key, []);
        bins.get(key).push({ polygon, properties: f.properties });
      }
    }
  }
}
function inRing([x, y], ring) {
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, yi] = ring[i], [xj, yj] = ring[j];
    if ((yi > y) !== (yj > y) && x < xi + (xj - xi) * (y - yi) / (yj - yi)) inside = !inside;
  }
  return inside;
}

const provinces = new Map(world.provinces.map(p => [p.id, p]));
const center = id => {
  const { cx, cy } = features.get(id).properties;
  return [cx, cy];
};
const roads = [];
for (const a of provinces.values()) {
  if (a.is_sea) continue;
  for (const n of a.neighbors) {
    const b = provinces.get(n.id);
    if (a.id >= b.id || n.sea || b.is_sea) continue;
    const reverse = curves[b.iso + '-' + a.iso];
    const points = curves[a.iso + '-' + b.iso] || (reverse && [...reverse].reverse()) || [center(a.id), center(b.id)];
    if (points.some((p, i) => i > 0 && Math.abs(p[0] - points[i - 1][0]) > 180)) continue;
    roads.push({ a, b, km: n.km, points, projected: points.map(project), cuts: [] });
  }
}
const junctions = new Map();
let nextId = Math.max(...provinces.keys()) + 1;
for (let i = 0; i < roads.length; i++) {
  const a = roads[i];
  for (let j = i + 1; j < roads.length; j++) {
    const b = roads[j];
    for (let k = 1; k < a.points.length; k++) {
      for (let l = 1; l < b.points.length; l++) {
        const p = a.projected[k - 1], q = b.projected[l - 1];
        const r = delta(p, a.projected[k]), s = delta(q, b.projected[l]);
        const d = cross(r, s);
        if (Math.abs(d) < eps) continue;
        const t = cross(delta(p, q), s) / d, u = cross(delta(p, q), r) / d;
        if (t < -eps || t > 1 + eps || u < -eps || u > 1 + eps) continue;
        const at = k - 1 + t, bt = l - 1 + u;
        if (at < eps || at > a.points.length - 1 - eps || bt < eps || bt > b.points.length - 1 - eps) continue;
        const point = unproject([p[0] + r[0] * t, p[1] + r[1] * t]).map(v => Number(v.toFixed(6)));
        const land = bins.get(cell(point[0]) + ',' + cell(point[1]))?.find(({ polygon }) =>
          inRing(point, polygon[0]) && !polygon.slice(1).some(hole => inRing(point, hole)));
        if (!land) continue;
        const key = point.join(',');
        if (!junctions.has(key)) {
          const id = nextId++;
          const { terrain, country } = land.properties;
          const node = { id, name: 'Entroncamento', iso: 'JCT_' + id, country: junctionCountry,
            terrain, is_sea: false, neighbors: [], income: { money: 0, metal: 0, oil: 0 } };
          junctions.set(key, { node, country });
          world.provinces.push(node);
          geo.features.push({ type: 'Feature', properties: { id, name: node.name, iso: node.iso,
            country: junctionCountry, terrain, road_junction: true, cx: point[0], cy: point[1] },
            geometry: { type: 'Point', coordinates: point } });
        }
        const { node } = junctions.get(key);
        for (const [road, position] of [[a, at], [b, bt]]) {
          if (!road.cuts.some(c => c.node.id === node.id)) road.cuts.push({ position, node, point });
        }
      }
    }
  }
}
const km = (a, b) => {
  const [dx, dy] = delta(a, b).map(v => v * radians);
  return Math.asin(Math.sqrt(Math.sin(dy / 2) ** 2 +
    Math.cos(a[1] * radians) * Math.cos(b[1] * radians) * Math.sin(dx / 2) ** 2));
};
for (const { a, b, km: length, points, cuts } of roads) {
  if (!cuts.length) continue;
  a.neighbors = a.neighbors.filter(n => n.id !== b.id);
  b.neighbors = b.neighbors.filter(n => n.id !== a.id);
  const stops = [{ position: 0, node: a, point: points[0] },
    ...cuts.sort((x, y) => x.position - y.position),
    { position: points.length - 1, node: b, point: points.at(-1) }];
  const segments = stops.slice(1).map((stop, i) => {
    const start = stops[i];
    const shape = [start.point, ...points.slice(Math.floor(start.position) + 1, Math.ceil(stop.position)), stop.point];
    return { start: start.node, end: stop.node, shape,
      weight: shape.slice(1).reduce((sum, p, k) => sum + km(shape[k], p), 0) };
  });
  const total = segments.reduce((sum, part) => sum + part.weight, 0);
  let exact = 0, rounded = 0;
  for (const { start, end, shape, weight } of segments) {
    exact += length * weight / total;
    const next = Math.round(exact);
    const partKm = Math.max(1, next - rounded);
    rounded = next;
    if (start.neighbors.some(n => n.id === end.id)) continue;
    start.neighbors.push({ id: end.id, km: partKm, sea: false });
    end.neighbors.push({ id: start.id, km: partKm, sea: false });
    if (shape.length > 2) curves[start.iso + '-' + end.iso] = shape;
  }
}
for (const p of world.provinces) p.neighbors.sort((a, b) => a.id - b.id);
fs.writeFileSync(path.join(output, 'world.json'), JSON.stringify(world).replace(/("(?:[^"\\]|\\.)*")|[:,]/g, (token, quoted) => quoted || token + ' '));
write('world.geojson', geo);
fs.writeFileSync(path.join(output, 'land-routes.json'), JSON.stringify(curves, null, 2) + '\n');
const result = [...junctions.values()];
console.log(result.length + ' entroncamentos. Chile: ' +
  result.filter(j => j.country === 'CHL').length + '. Suécia: ' +
  result.filter(j => j.country === 'SWE').length + '.');

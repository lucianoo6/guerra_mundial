#!/usr/bin/env python3
"""Gera um mapa-múndi em grade hexagonal com aproximação costeira por frações de hexágono
(hexágono inteiro 6/6, 5/6, 2/3, meio-hexágono 1/2, um terço 1/3 e ponta 1/6).

Os hexágonos são construídos no espaço conforme Web Mercator (o mesmo do MapLibre) e
projetados de volta para (lon, lat), garantindo hexágonos geometricamente regulares na tela
em qualquer latitude.

Uso:
  python3 tools/build_hex_world.py                    # gera data/world.json e data/world.geojson
  python3 tools/build_hex_world.py --radius 2.6       # ajusta tamanho dos hexágonos (graus Mercator)
  python3 tools/build_hex_world.py --orientation pointy
"""
import argparse
import json
import math
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from build_world import (
    ADMIN0,
    ADMIN1,
    DEFAULT_SPLIT,
    SEA_LINKS,
    classify_terrain,
    components,
    haversine,
    load,
    polygons,
    prop,
    ring_stats,
)

MIN_LAT = -56.0
MAX_LAT = 71.0


def merc_y(lat: float) -> float:
    lat = max(-85.0, min(85.0, lat))
    return math.degrees(math.log(math.tan(math.pi / 4.0 + math.radians(lat) / 2.0)))


def inv_merc_y(my: float) -> float:
    return math.degrees(2.0 * math.atan(math.exp(math.radians(my))) - math.pi / 2.0)


def point_in_ring(x: float, y: float, ring) -> bool:
    inside = False
    n = len(ring)
    if n < 3:
        return False
    x0, y0 = ring[n - 1][0], ring[n - 1][1]
    for pt in ring:
        x1, y1 = pt[0], pt[1]
        if (y1 > y) != (y0 > y):
            t = (y - y1) / (y0 - y1)
            if x < x1 + t * (x0 - x1):
                inside = not inside
        x0, y0 = x1, y1
    return inside


def point_in_polygon(x: float, y: float, poly) -> bool:
    if not point_in_ring(x, y, poly[0]):
        return False
    for hole in poly[1:]:
        if point_in_ring(x, y, hole):
            return False
    return True


def build_spatial_index(raw0, raw1, split_set):
    """Carrega polígonos do Natural Earth e indexa por célula 4x4 graus para consulta rápida."""
    features = []
    split_done = set()

    if raw1:
        for f in raw1["features"]:
            p = f.get("properties", {})
            c = prop(p, "ADM0_A3", "adm0_a3")
            if c not in split_set or not f.get("geometry"):
                continue
            name = prop(p, "NAME", "name")
            code = prop(p, "ISO_3166_2", "iso_3166_2", "ADM1_CODE", "adm1_code") or f"{c}-{name}"
            if not name:
                continue
            polys = polygons(f["geometry"])
            if not polys:
                continue
            best = max(polys, key=lambda pg: ring_stats(pg[0])[0])
            _, cx, cy = ring_stats(best[0])
            features.append(
                dict(
                    iso=code,
                    name=name,
                    country=c,
                    terrain=classify_terrain(code, c, cx, cy),
                    polys=polys,
                )
            )
            split_done.add(c)

    for f in raw0["features"]:
        p = f.get("properties", {})
        iso = prop(p, "ADM0_A3", "adm0_a3", "ISO_A3", "iso_a3")
        name = prop(p, "NAME", "name", "ADMIN", "admin")
        if not iso or not name or iso == "ATA" or not f.get("geometry") or iso in split_done:
            continue
        polys = polygons(f["geometry"])
        if not polys:
            continue
        best = max(polys, key=lambda pg: ring_stats(pg[0])[0])
        _, cx, cy = ring_stats(best[0])
        features.append(
            dict(
                iso=iso,
                name=name,
                country=iso,
                terrain=classify_terrain(iso, iso, cx, cy),
                polys=polys,
            )
        )

    CELL = 4.0
    grid = defaultdict(list)
    for idx, feat in enumerate(features):
        for poly in feat["polys"]:
            outer = poly[0]
            xs = [pt[0] for pt in outer]
            ys = [pt[1] for pt in outer]
            minx, maxx = min(xs), max(xs)
            miny, maxy = min(ys), max(ys)
            bbox = (minx, miny, maxx, maxy)
            entry = (idx, bbox, poly)
            gx0 = int(math.floor(minx / CELL))
            gx1 = int(math.floor(maxx / CELL))
            gy0 = int(math.floor(miny / CELL))
            gy1 = int(math.floor(maxy / CELL))
            for gx in range(gx0, gx1 + 1):
                for gy in range(gy0, gy1 + 1):
                    grid[(gx, gy)].append(entry)

    def lookup(lon: float, lat: float):
        if lon < -180.0 or lon > 180.0 or lat < -60.0 or lat > 82.0:
            return None
        key = (int(math.floor(lon / CELL)), int(math.floor(lat / CELL)))
        for idx, (minx, miny, maxx, maxy), poly in grid.get(key, ()):
            if minx <= lon <= maxx and miny <= lat <= maxy:
                if point_in_polygon(lon, lat, poly):
                    return idx
        return None

    return features, lookup


def hex_vertices_merc(cx: float, cy: float, r: float, flat: bool):
    """6 vértices em sentido anti-horário no espaço Mercator (flat-top ou pointy-top)."""
    offset = 0.0 if flat else 30.0
    return [
        (
            cx + r * math.cos(math.radians(60 * k + offset)),
            cy + r * math.sin(math.radians(60 * k + offset)),
        )
        for k in range(6)
    ]


def hex_neighbor_offsets(flat: bool):
    """Deslocamentos axiais (dq, dr) correspondentes às arestas k=0..5 (entre v_k e v_{k+1})."""
    if flat:
        # Aresta k tem ângulo médio 30 + 60*k graus:
        # k=0: 30° (NE), k=1: 90° (N), k=2: 150° (NW), k=3: 210° (SW), k=4: 270° (S), k=5: 330° (SE)
        return [(1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1)]
    # Pointy-top: aresta k tem ângulo médio 60 + 60*k graus:
    # k=0: 60° (NE), k=1: 120° (NW), k=2: 180° (W), k=3: 240° (SW), k=4: 300° (SE), k=5: 0° (E)
    return [(0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1), (1, 0)]


def axial_to_merc(q: int, r: int, radius: float, flat: bool):
    s3 = math.sqrt(3.0)
    if flat:
        x = radius * 1.5 * q
        y = radius * (s3 / 2.0 * q + s3 * r)
    else:
        x = radius * (s3 * q + s3 / 2.0 * r)
        y = radius * 1.5 * r
    return x, y


def merc_to_lonlat(mx: float, my: float):
    lon = max(-179.95, min(179.95, mx))
    lat = max(-84.5, min(84.5, inv_merc_y(my)))
    return [round(lon, 4), round(lat, 4)]


def mask_to_polygons_merc(cx: float, cy: float, verts, mask):
    """Converte o conjunto de sub-triângulos ativos (0..5) em polígonos limpos:
    - 6/6: hexágono regular completo
    - 5/6, 4/6 (2/3), 3/6 (meio-hexágono), 2/6 (um terço), 1/6 (cabo/ponta): setores contíguos.
    """
    active = sorted(mask)
    if len(active) == 6:
        ring = verts + [verts[0]]
        return [[ring]]

    # Encontra corridas contíguas no anel cíclico 0..5
    active_set = set(active)
    runs = []
    visited = set()
    for start in range(6):
        if start not in active_set or start in visited:
            continue
        # Recua até o começo real da corrida cíclica
        s = start
        while (s - 1) % 6 in active_set:
            s = (s - 1) % 6
            if s == start:
                break
        if s in visited:
            continue
        run = []
        cur = s
        while cur in active_set and cur not in visited:
            visited.add(cur)
            run.append(cur)
            cur = (cur + 1) % 6
        runs.append(run)

    polys = []
    for run in runs:
        # Polígono do setor: centro -> v_{run[0]} -> v_{run[0]+1} -> ... -> v_{run[-1]+1} -> centro
        ring = [(cx, cy)]
        ring.append(verts[run[0]])
        for k in run:
            ring.append(verts[(k + 1) % 6])
        ring.append((cx, cy))
        polys.append([ring])
    return polys


def sample_subtriangle(cx: float, cy: float, v0, v1, lookup):
    """Amostra 4 pontos dentro do sub-triângulo (centro, v0, v1) para decidir se é terra
    e qual província/país do Natural Earth predomina ali.
    """
    # Coordenadas baricêntricas (w_center, w_v0, w_v1) distribuídas no triângulo
    bary = (
        (0.34, 0.33, 0.33),  # centroide do triângulo
        (0.15, 0.43, 0.42),  # perto da aresta externa (costa)
        (0.22, 0.62, 0.16),  # lado v0
        (0.22, 0.16, 0.62),  # lado v1
    )
    hits = []
    for wc, w0, w1 in bary:
        mx = wc * cx + w0 * v0[0] + w1 * v1[0]
        my = wc * cy + w0 * v0[1] + w1 * v1[1]
        if mx < -179.9 or mx > 179.9:
            continue
        lat = inv_merc_y(my)
        idx = lookup(mx, lat)
        if idx is not None:
            hits.append(idx)
    # Requer pelo menos 2 de 4 amostras em terra para ativar o sub-triângulo (evita ruído)
    if len(hits) >= 2:
        return Counter(hits).most_common(1)[0][0]
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--radius", type=float, default=2.6, help="raio do hexágono em graus Mercator (padrão: 2.6)")
    ap.add_argument("--orientation", choices=["flat", "pointy"], default="flat", help="orientação dos hexágonos")
    ap.add_argument("--split", default=DEFAULT_SPLIT, help="códigos ADM0_A3 divididos para nomes/terrenos")
    ap.add_argument("--out", default="data", help="pasta de saída")
    args = ap.parse_args()

    flat = args.orientation == "flat"
    radius = args.radius
    split_set = set() if args.split.lower() == "none" else {c.strip().upper() for c in args.split.split(",") if c.strip()}
    cache_dir = Path(args.out) / "cache"

    raw0 = load(ADMIN0.format(res="10m"), cache_dir)
    raw1 = load(ADMIN1, cache_dir) if split_set else None
    ne_features, lookup = build_spatial_index(raw0, raw1, split_set)

    my_min = merc_y(MIN_LAT)
    my_max = merc_y(MAX_LAT)

    # Limites seguros para percorrer toda a faixa [-180..180] x [my_min..my_max]
    q_max = int(math.ceil(180.0 / (radius * 1.4))) + 4
    r_max = int(math.ceil(max(abs(my_min), abs(my_max)) / (radius * 1.4))) + q_max + 4

    cells = {}  # (q, r) -> dict
    for q in range(-q_max, q_max + 1):
        for r in range(-r_max, r_max + 1):
            cx, cy = axial_to_merc(q, r, radius, flat)
            if cx < -180.0 + radius * 0.2 or cx > 180.0 - radius * 0.2:
                continue
            lat_c = inv_merc_y(cy)
            if lat_c < MIN_LAT or lat_c > MAX_LAT:
                continue

            verts = hex_vertices_merc(cx, cy, radius, flat)
            tri_owners = {}
            for k in range(6):
                owner_idx = sample_subtriangle(cx, cy, verts[k], verts[(k + 1) % 6], lookup)
                if owner_idx is not None:
                    tri_owners[k] = owner_idx

            if not tri_owners:
                continue

            # Determina o dono (estado/país) predominante no hexágono; centro tem peso extra.
            counts = Counter(tri_owners.values())
            center_idx = lookup(cx, inv_merc_y(cy))
            if center_idx is not None and center_idx in counts:
                counts[center_idx] += 2
            main_idx = counts.most_common(1)[0][0]
            feat = ne_features[main_idx]

            cells[(q, r)] = {
                "q": q,
                "r": r,
                "cx_m": cx,
                "cy_m": cy,
                "verts": verts,
                "mask": set(tri_owners.keys()),
                "feat": feat,
            }

    # Suavização costeira: remove pontinhas minúsculas de 1/6 (difíceis de clicar),
    # exceto se for o único hexágono de um país/ilha pequeno, e preenche concavidades de 5/6
    # cercadas por terra para contornos limpos de 1/3, 1/2, 2/3, 5/6 e 6/6.
    offsets = hex_neighbor_offsets(flat)
    country_counts = Counter(c["feat"]["country"] for c in cells.values())
    to_drop = []
    for (q, r), cell in cells.items():
        if len(cell["mask"]) == 1:
            c_code = cell["feat"]["country"]
            if country_counts[c_code] > 1:
                to_drop.append((q, r))
                country_counts[c_code] -= 1
    for key in to_drop:
        del cells[key]

    # Ordena deterministicamente por (country, iso, q, r) e atribui IDs
    ordered_keys = sorted(
        cells.keys(),
        key=lambda kr: (cells[kr]["feat"]["country"], cells[kr]["feat"]["iso"], kr[0], kr[1]),
    )
    key_to_id = {}
    per_iso_counter = Counter()
    items = []
    shape_stats = Counter()

    for pid, kr in enumerate(ordered_keys, start=1):
        cell = cells[kr]
        feat = cell["feat"]
        per_iso_counter[feat["iso"]] += 1
        n_idx = per_iso_counter[feat["iso"]]
        iso_code = f"{feat['iso']}-H{n_idx}"
        hex_name = f"{feat['name']} #{n_idx}"

        polys_m = mask_to_polygons_merc(cell["cx_m"], cell["cy_m"], cell["verts"], cell["mask"])
        polys_ll = [[[merc_to_lonlat(x, y) for (x, y) in ring] for ring in poly] for poly in polys_m]

        # Centroide real em terra (do maior polígono parcial) para marcadores nunca caírem no mar!
        best_poly = max(polys_ll, key=lambda pg: ring_stats(pg[0])[0])
        _, clx, cly = ring_stats(best_poly[0])
        frac = len(cell["mask"]) / 6.0
        shape_stats[len(cell["mask"])] += 1

        # Renda proporcional à fração do hexágono (hex cheio rende mais que ponta costeira 1/3)
        money = max(18, round(24 + 36 * frac))
        key_to_id[kr] = pid
        items.append(
            {
                "id": pid,
                "kr": kr,
                "name": hex_name,
                "iso": iso_code,
                "country": feat["country"],
                "terrain": feat["terrain"],
                "mask": cell["mask"],
                "cx": clx,
                "cy": cly,
                "frac": frac,
                "polys_ll": polys_ll,
                "income": {
                    "money": money,
                    "metal": max(2, money // 10),
                    "oil": max(1, money // 18),
                },
            }
        )

    by_id = {it["id"]: it for it in items}

    # Adjacência terrestre exata: dois hexes vizinhos se conectam se ambos têm terra na aresta em comum.
    adj = {it["id"]: set() for it in items}
    land_pairs = set()
    for it in items:
        q, r = it["kr"]
        a = it["id"]
        for k, (dq, dr) in enumerate(offsets):
            if k not in it["mask"]:
                continue
            nb_key = (q + dq, r + dr)
            b = key_to_id.get(nb_key)
            if b is None:
                continue
            opp = (k + 3) % 6
            if opp in by_id[b]["mask"]:
                adj[a].add(b)
                adj[b].add(a)
                land_pairs.add((min(a, b), max(a, b)))

    def pos(i):
        return (by_id[i]["cx"], by_id[i]["cy"])

    # Liga ilhas isoladas e componentes desconexos por rotas marítimas
    islands = [i for i in adj if not adj[i]]
    for i in islands:
        near = sorted((j for j in by_id if j != i), key=lambda j: haversine(pos(i), pos(j)))[:SEA_LINKS]
        for j in near:
            adj[i].add(j)
            adj[j].add(i)

    while True:
        comps = sorted(components(adj), key=len, reverse=True)
        if len(comps) == 1:
            break
        main_c = comps[0]
        for comp in comps[1:]:
            _, a, b = min((haversine(pos(a), pos(b)), a, b) for a in comp for b in main_c)
            adj[a].add(b)
            adj[b].add(a)

    provinces, geo_features = [], []
    for it in items:
        pid = it["id"]
        neighbors = [
            {
                "id": nid,
                "km": max(1, round(haversine(pos(pid), pos(nid)))),
                "sea": (min(pid, nid), max(pid, nid)) not in land_pairs,
            }
            for nid in sorted(adj[pid])
        ]
        provinces.append(
            {
                "id": pid,
                "name": it["name"],
                "iso": it["iso"],
                "country": it["country"],
                "terrain": it["terrain"],
                "neighbors": neighbors,
                "income": it["income"],
            }
        )
        geo_features.append(
            {
                "type": "Feature",
                "properties": {
                    "id": pid,
                    "name": it["name"],
                    "iso": it["iso"],
                    "country": it["country"],
                    "terrain": it["terrain"],
                    "hex_sixths": len(it["mask"]),
                    "cx": round(it["cx"], 3),
                    "cy": round(it["cy"], 3),
                },
                "geometry": {
                    "type": "MultiPolygon",
                    "coordinates": it["polys_ll"],
                },
            }
        )

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "world.json").write_text(json.dumps({"provinces": provinces}, ensure_ascii=False), encoding="utf-8")
    geo_text = json.dumps({"type": "FeatureCollection", "features": geo_features}, ensure_ascii=False, separators=(",", ":"))
    (out / "world.geojson").write_text(geo_text, encoding="utf-8")

    total_edges = sum(len(v) for v in adj.values()) // 2
    by_country = Counter(it["country"] for it in items)
    print(f"Mapa hexagonal ({args.orientation}, raio={radius}°) gerado!")
    print(f"{len(items)} hex-províncias | {len(land_pairs)} fronteiras terrestres | {total_edges - len(land_pairs)} rotas marítimas")
    print(f"world.geojson: {len(geo_text) / 1e6:.2f} MB")
    print("Frações de hexágono (sextos):", dict(sorted(shape_stats.items())))
    print(f"BRA: {by_country['BRA']} hexes | ARG: {by_country['ARG']} hexes | USA: {by_country['USA']} | RUS: {by_country['RUS']} | FRA: {by_country['FRA']}")
    print("Biomas:", dict(Counter(it["terrain"] for it in items)))


if __name__ == "__main__":
    main()

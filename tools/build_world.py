#!/usr/bin/env python3
"""Gera o mapa do jogo a partir do Natural Earth (domínio público).

Países pequenos ficam inteiros. Países grandes são divididos em estados/províncias
(Brasil, EUA, Rússia, China...), para nenhum território ficar gigante.

Uso:
  python3 tools/build_world.py                        # divide os países da lista padrão
  python3 tools/build_world.py --split BRA,USA,FRA    # escolhe quais dividir
  python3 tools/build_world.py --split none           # só países inteiros (rápido, 110m)

Saída (pasta data/):
  world.json     províncias, vizinhos e renda (lido pelo servidor)
  world.geojson  geometria simplificada para o mapa no navegador

Observação: dividir exige os arquivos 10m do Natural Earth (dezenas de MB no total).
Eles ficam em data/cache/ depois do primeiro download.
Só usa a biblioteca padrão do Python.
"""
import argparse, json, math, urllib.request
from collections import defaultdict
from pathlib import Path

BASE = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/"
ADMIN0 = BASE + "ne_{res}_admin_0_countries.geojson"
ADMIN1 = BASE + "ne_10m_admin_1_states_provinces.geojson"
DEFAULT_SPLIT = "BRA,USA,RUS,CHN,CAN,AUS,IND,ARG,MEX"

GRID = 10          # vértices arredondados a 0,1 grau para achar fronteiras em comum
MIN_SHARED = 2     # vértices em comum para considerar vizinhos
SEA_LINKS = 2      # ilhas sem vizinho ganham ligação marítima com os N mais próximos


def prop(p, *keys):
    for k in keys:
        v = p.get(k)
        if v not in (None, "", "-99", -99):
            return v
    return None


def polygons(geom):
    if geom["type"] == "Polygon":
        return [geom["coordinates"]]
    if geom["type"] == "MultiPolygon":
        return geom["coordinates"]
    return []


def ring_stats(ring):
    pts = [(p[0], p[1]) for p in ring]
    a = cx = cy = 0.0
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        cr = x0 * y1 - x1 * y0
        a += cr
        cx += (x0 + x1) * cr
        cy += (y0 + y1) * cr
    a /= 2
    if abs(a) < 1e-12:
        return 0.0, pts[0][0], pts[0][1]
    return abs(a), cx / (6 * a), cy / (6 * a)


def haversine(a, b):
    lon1, lat1, lon2, lat2 = map(math.radians, (a[0], a[1], b[0], b[1]))
    h = math.sin((lat2 - lat1) / 2) ** 2 + math.cos(lat1) * math.cos(lat2) * math.sin((lon2 - lon1) / 2) ** 2
    return 6371 * 2 * math.asin(math.sqrt(min(1.0, h)))


def douglas_peucker(pts, tol):
    n = len(pts)
    if tol <= 0 or n <= 4:
        return pts
    keep = [False] * n
    keep[0] = keep[-1] = True
    t2 = tol * tol
    stack = [(0, n - 1)]
    while stack:
        i, j = stack.pop()
        if j <= i + 1:
            continue
        x0, y0 = pts[i]
        x1, y1 = pts[j]
        dx, dy = x1 - x0, y1 - y0
        l2 = dx * dx + dy * dy
        md, mk = -1.0, -1
        for k in range(i + 1, j):
            px, py = pts[k]
            if l2 == 0:
                d2 = (px - x0) ** 2 + (py - y0) ** 2
            else:
                t = max(0.0, min(1.0, ((px - x0) * dx + (py - y0) * dy) / l2))
                d2 = (px - (x0 + t * dx)) ** 2 + (py - (y0 + t * dy)) ** 2
            if d2 > md:
                md, mk = d2, k
        if md > t2:
            keep[mk] = True
            stack.append((i, mk))
            stack.append((mk, j))
    return [p for p, k in zip(pts, keep) if k]


def simplify_polygons(polys, tol, min_area):
    """Simplifica só para exibição. Mantém sempre o maior polígono."""
    areas = [ring_stats(pg[0])[0] for pg in polys]
    biggest = max(range(len(polys)), key=lambda i: areas[i])
    out = []
    for i, pg in enumerate(polys):
        if i != biggest and areas[i] < min_area:
            continue
        rings = []
        for r, ring in enumerate(pg):
            pts = douglas_peucker([(p[0], p[1]) for p in ring], tol)
            if len(pts) >= 4:
                rings.append([[round(x, 3), round(y, 3)] for x, y in pts])
            elif r == 0:
                rings = []
                break
        if rings:
            out.append(rings)
    if not out:  # nunca deixa a província sem forma
        out = [[[[round(p[0], 3), round(p[1], 3)] for p in polys[biggest][0]]]]
    return out


def components(adj):
    seen, comps = set(), []
    for s in adj:
        if s in seen:
            continue
        stack, comp = [s], set()
        while stack:
            n = stack.pop()
            if n in comp:
                continue
            comp.add(n)
            stack.extend(adj[n] - comp)
        seen |= comp
        comps.append(comp)
    return comps


def load(url, cache_dir, input_path=None):
    if input_path:
        return json.loads(Path(input_path).read_text(encoding="utf-8"))
    cache = Path(cache_dir) / url.rsplit("/", 1)[1]
    if cache.exists():
        print("Usando cache", cache)
        return json.loads(cache.read_text(encoding="utf-8"))
    print("Baixando", url, "(pode demorar)")
    with urllib.request.urlopen(url, timeout=300) as r:
        data = r.read()
    cache.parent.mkdir(parents=True, exist_ok=True)
    cache.write_bytes(data)
    return json.loads(data.decode("utf-8"))


def classify_terrain(iso, country, cx, cy):
    """Classifica o bioma predominante da província (determinístico por região e latitude)."""
    tundra_iso = {
        "GRL", "ISL", "SJM", "FLK", "SGS", "ATF", "HMD", "AR-V", "SPI",
        "US-AK", "CA-NU", "CA-NT", "CA-YT",
        "RU-SA", "RU-CHU", "RU-YAN", "RU-MAG", "RU-KAM", "RU-MUR", "RU-NEN", "RU-KR", "RU-ARK", "RU-KO",
    }
    mountain_iso = {
        "PER", "BOL", "CHL", "ECU", "NPL", "BTN", "AFG", "TJK", "KGZ", "CHE", "AUT",
        "GEO", "ARM", "AZE", "BIH", "MNE", "ALB", "MKD", "GRC", "TUR", "ETH", "JPN", "AND", "LIE",
        "AR-A", "AR-Y", "AR-K", "AR-F", "AR-J", "AR-M", "AR-Q",
        "US-CO", "US-WY", "US-MT", "US-ID", "US-WV",
        "CN-XZ", "CN-QH", "CN-SC", "CN-YN", "CN-GZ", "CN-CQ",
        "IN-JK", "IN-LA", "IN-HP", "IN-UT", "IN-SK", "IN-AR", "IN-MN", "IN-MZ", "IN-NL", "IN-ML",
        "MX-OAX", "MX-CHP", "MX-GRO", "MX-MIC", "MX-HID", "MX-PUE",
        "CA-BC", "RU-AL", "RU-TY", "RU-DA", "RU-CE", "RU-KB", "RU-KC", "RU-SE",
    }
    desert_iso = {
        "DZA", "LBY", "EGY", "MAR", "MRT", "MLI", "NER", "TCD", "SDN", "TUN", "ESH",
        "SAU", "OMN", "YEM", "ARE", "QAT", "KWT", "BHR", "IRQ", "JOR", "SYR", "IRN", "ISR", "PSE",
        "KAZ", "UZB", "TKM", "MNG", "NAM", "BWA", "SOM", "DJI", "ERI", "PAK",
        "AR-Z", "AR-U", "AR-R", "AR-L", "AR-D",
        "AU-WA", "AU-NT", "AU-SA", "AU-QLD",
        "US-AZ", "US-NV", "US-NM", "US-UT",
        "MX-SON", "MX-CHH", "MX-COA", "MX-BCS", "MX-BCN", "MX-DUR", "MX-ZAC", "MX-SLP",
        "CN-XJ", "CN-NM", "CN-GS", "CN-NX",
        "IN-RJ", "IN-GJ", "BR-CE", "BR-RN", "BR-PB", "BR-PE", "BR-PI", "BR-BA",
    }
    jungle_iso = {
        "COD", "COG", "GAB", "GNQ", "CMR", "CAF", "IDN", "MYS", "BRN", "PNG", "SLB", "VUT", "FJI",
        "VNM", "LAO", "KHM", "MMR", "THA", "PHL", "LKA", "BGD", "SUR", "GUY", "COL", "VEN",
        "PAN", "CRI", "NIC", "HND", "GTM", "BLZ", "ECU", "MDG", "LBR", "SLE", "CIV", "GHA", "NGA",
        "BR-AM", "BR-PA", "BR-AC", "BR-RR", "BR-AP", "BR-RO", "BR-MA",
        "AR-N", "MX-TAB", "MX-CAM", "MX-ROO", "MX-VER", "MX-YUC",
        "IN-KL", "IN-AS", "IN-TR", "IN-AN", "CN-HI", "CN-GX", "CN-GD",
    }
    forest_iso = {
        "SWE", "FIN", "NOR", "EST", "LVA", "LTU", "BLR", "PRK", "KOR", "NZL", "TWN",
        "BR-MT", "BR-TO", "BR-SC", "BR-PR", "BR-RJ", "BR-ES", "BR-MG", "BR-BA",
        "CA-QC", "CA-ON", "CA-NB", "CA-NS", "CA-NL", "CA-PE",
        "US-WA", "US-OR", "US-ME", "US-NH", "US-VT", "US-NY", "US-PA", "US-MI", "US-WI", "US-MN",
        "US-VA", "US-NC", "US-SC", "US-GA", "US-AL", "US-MS", "US-LA", "US-AR", "US-TN", "US-KY", "US-FL",
        "AU-TAS", "AU-VIC", "AU-NSW",
        "CN-HL", "CN-JL", "CN-LN", "CN-FJ", "CN-ZJ", "CN-JX", "CN-HN", "CN-HB",
        "RU-KHA", "RU-PRI", "RU-AMU", "RU-ZAB", "RU-BU", "RU-IRK", "RU-KYA", "RU-TOM", "RU-KHM",
        "RU-TYU", "RU-SVE", "RU-PER", "RU-KIR", "RU-VLG", "RU-LEN", "RU-NGR", "RU-PSK", "RU-TVE", "RU-KOS",
        "RU-SAK",
    }

    if iso in tundra_iso or abs(cy) >= 62.5:
        return "Tundra"
    if iso in mountain_iso:
        return "Mountain"
    if iso in desert_iso:
        return "Desert"
    if iso in jungle_iso:
        return "Jungle"
    if iso in forest_iso:
        return "Forest"
    # Fallback geográfico por faixa de latitude/região para ilhas e territórios menores
    if abs(cy) <= 12.0:
        return "Jungle"
    if country == "RUS" and cy >= 55.0:
        return "Forest"
    if country == "CAN" and cy >= 53.0:
        return "Forest"
    if 15.0 <= cy <= 32.0 and -18.0 <= cx <= 65.0:
        return "Desert"
    return "Plains"


def make_item(f, iso, name, country):
    polys = polygons(f["geometry"])
    if not polys:
        return None
    best = max(polys, key=lambda pg: ring_stats(pg[0])[0])
    _, cx, cy = ring_stats(best[0])
    area = sum(ring_stats(pg[0])[0] for pg in polys) * math.cos(math.radians(cy))
    keys = set()
    for pg in polys:
        for ring in pg:
            for pt in ring:
                keys.add((round(pt[0] * GRID), round(pt[1] * GRID)))
    return dict(iso=iso, name=name, country=country, polys=polys, cx=cx, cy=cy, area=area, keys=keys)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--split", default=DEFAULT_SPLIT,
                    help="códigos ADM0_A3 separados por vírgula, ou 'none'")
    ap.add_argument("--res", choices=["110m", "50m", "10m"], help="resolução dos países (padrão: 10m ao dividir, 110m sem dividir)")
    ap.add_argument("--input", help="GeoJSON de países (offline)")
    ap.add_argument("--admin1-input", help="GeoJSON de estados/províncias (offline)")
    ap.add_argument("--simplify", type=float, default=0.03, help="tolerância (graus) da geometria exibida")
    ap.add_argument("--min-area", type=float, default=0.05, help="ilhotas menores que isso (graus²) não são desenhadas")
    ap.add_argument("--out", default="data")
    args = ap.parse_args()

    split = set() if args.split.lower() == "none" else {c.strip().upper() for c in args.split.split(",") if c.strip()}
    res = args.res or ("10m" if split else "110m")
    cache_dir = Path(args.out) / "cache"

    raw0 = load(ADMIN0.format(res=res), cache_dir, args.input)
    raw1 = load(ADMIN1, cache_dir, args.admin1_input) if split else None

    items, split_done = [], set()
    if raw1:
        for f in raw1["features"]:
            p = f.get("properties", {})
            c = prop(p, "ADM0_A3", "adm0_a3")
            if c not in split or not f.get("geometry"):
                continue
            name = prop(p, "NAME", "name")
            code = prop(p, "ISO_3166_2", "iso_3166_2", "ADM1_CODE", "adm1_code") or f"{c}-{name}"
            if not name:
                continue
            it = make_item(f, code, name, c)
            if it:
                items.append(it)
                split_done.add(c)
    for c in split - split_done:
        print(f"Aviso: sem divisões para {c}; ficará como país inteiro.")

    for f in raw0["features"]:
        p = f.get("properties", {})
        iso = prop(p, "ADM0_A3", "adm0_a3", "ISO_A3", "iso_a3")
        name = prop(p, "NAME", "name", "ADMIN", "admin")
        if not iso or not name or iso == "ATA" or not f.get("geometry") or iso in split_done:
            continue
        it = make_item(f, iso, name, iso)
        if it:
            items.append(it)

    items.sort(key=lambda i: i["iso"])
    seen_codes = set()
    for n, it in enumerate(items, start=1):
        it["id"] = n
        while it["iso"] in seen_codes:   # códigos precisam ser únicos
            it["iso"] += "-2"
        seen_codes.add(it["iso"])
    by_id = {i["id"]: i for i in items}

    # vizinhos por fronteira em comum
    owners = defaultdict(list)
    for it in items:
        for k in it["keys"]:
            owners[k].append(it["id"])
    shared = defaultdict(int)
    for ids in owners.values():
        for x in range(len(ids)):
            for y in range(x + 1, len(ids)):
                shared[(ids[x], ids[y])] += 1
    adj = {i: set() for i in by_id}
    land_pairs = set()
    for (a, b), n in shared.items():
        if n >= MIN_SHARED:
            adj[a].add(b)
            adj[b].add(a)
            land_pairs.add((min(a, b), max(a, b)))
    land_edges = len(land_pairs)

    def pos(i):
        return (by_id[i]["cx"], by_id[i]["cy"])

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

    biggest = max(i["area"] for i in items) or 1.0
    provinces, features = [], []
    for it in items:
        # raiz quadrada para estados pequenos não ficarem sem renda
        money = round(20 + 80 * math.sqrt(it["area"] / biggest))
        pid = it["id"]
        neighbors = [
            {
                "id": nid,
                "km": max(1, round(haversine(pos(pid), pos(nid)))),
                "sea": (min(pid, nid), max(pid, nid)) not in land_pairs,
            }
            for nid in sorted(adj[pid])
        ]
        terrain = classify_terrain(it["iso"], it["country"], it["cx"], it["cy"])
        provinces.append({
            "id": pid, "name": it["name"], "iso": it["iso"], "country": it["country"],
            "terrain": terrain,
            "neighbors": neighbors,
            "income": {"money": money, "metal": max(1, money // 10), "oil": max(1, money // 20)},
        })
        features.append({
            "type": "Feature",
            "properties": {"id": it["id"], "name": it["name"], "iso": it["iso"], "country": it["country"],
                           "terrain": terrain,
                           "cx": round(it["cx"], 3), "cy": round(it["cy"], 3)},
            "geometry": {"type": "MultiPolygon",
                         "coordinates": simplify_polygons(it["polys"], args.simplify, args.min_area)},
        })

    # Fronteiras nacionais (linhas) e centróides de países para bordas grossas e rótulos
    country_features = []
    seen_countries = set()
    for f in raw0["features"]:
        p = f.get("properties", {})
        iso = prop(p, "ADM0_A3", "adm0_a3", "ISO_A3", "iso_a3")
        name = prop(p, "NAME", "name", "ADMIN", "admin")
        if not iso or not name or iso == "ATA" or not f.get("geometry") or iso in seen_countries:
            continue
        it = make_item(f, iso, name, iso)
        if not it:
            continue
        seen_countries.add(iso)
        simp = simplify_polygons(it["polys"], args.simplify, args.min_area)
        lines = [ring for pg in simp for ring in pg]
        country_features.append({
            "type": "Feature",
            "properties": {
                "iso": iso,
                "name": name,
                "cx": round(it["cx"], 3),
                "cy": round(it["cy"], 3),
                "area": round(it["area"], 3),
            },
            "geometry": {
                "type": "MultiLineString",
                "coordinates": lines,
            },
        })

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "world.json").write_text(json.dumps({"provinces": provinces}, ensure_ascii=False), encoding="utf-8")
    geo_text = json.dumps({"type": "FeatureCollection", "features": features}, ensure_ascii=False, separators=(",", ":"))
    (out / "world.geojson").write_text(geo_text, encoding="utf-8")
    countries_text = json.dumps({"type": "FeatureCollection", "features": country_features}, ensure_ascii=False, separators=(",", ":"))
    (out / "countries.geojson").write_text(countries_text, encoding="utf-8")
    total = sum(len(v) for v in adj.values()) // 2
    print(f"{len(items)} províncias ({len(split_done)} países divididos) | "
          f"{land_edges} fronteiras terrestres | {total - land_edges} ligações marítimas")
    print(f"world.geojson: {len(geo_text) / 1e6:.1f} MB | countries.geojson: {len(countries_text) / 1e6:.1f} MB ({len(country_features)} países)")
    print("Ilhas ligadas por mar:", ", ".join(by_id[i]["iso"] for i in islands) or "nenhuma")
    print("Gravado em", out.resolve())


if __name__ == "__main__":
    main()

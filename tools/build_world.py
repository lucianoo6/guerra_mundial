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
Usa Node.js para acrescentar os entroncamentos das estradas após gerar o mapa base.
"""
import argparse, json, math, shutil, subprocess, urllib.request
from collections import defaultdict
from pathlib import Path

BASE = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/"
ADMIN0 = BASE + "ne_{res}_admin_0_countries.geojson"
ADMIN1 = BASE + "ne_10m_admin_1_states_provinces.geojson"
DEFAULT_SPLIT = "BRA,USA,RUS,CHN,CAN,AUS,IND,ARG,MEX"

GRID = 10          # vértices arredondados a 0,1 grau para achar fronteiras em comum
MIN_SHARED = 2     # vértices em comum para considerar vizinhos
SEA_LINKS = 2      # ilhas sem vizinho ganham ligação marítima com os N mais próximos
COAST_PROBE = 0.15         # graus: distância da sonda que testa se há água ao lado do vértice
COAST_MAX_SAMPLES = 400    # vértices de borda testados por província (limita o custo)
LAND_INDEX_CELL = 1.0      # graus: célula do índice espacial dos polígonos terrestres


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
        "VNM", "LAO", "KHM", "MMR", "THA", "PHL", "LKA", "BGD", "SUR", "GUY", "GUF", "COL", "VEN",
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


def make_item_from_polys(polys, iso, name, country):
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


def make_item(f, iso, name, country):
    return make_item_from_polys(polygons(f["geometry"]), iso, name, country)


# Países europeus cujos territórios ultramarinos distantes no Natural Earth admin_0
# gerariam fronteiras terrestres transoceânicas (ex.: França <-> Amapá/Suriname via Guiana Francesa)
# ou ligações marítimas irreais de 7.000–13.000 km saindo da metrópole.
TRIM_OVERSEAS_ISO = {"FRA", "NLD", "NOR"}
OVERSEAS_MAX_KM = 2500.0


def expand_country_items(f, iso, name):
    """Retorna 1 ou mais itens de província para um país do admin_0.

    Para a França (`FRA`), extrai a Guiana Francesa como província própria (`iso="GUF"`,
    `country="FRA"`) e remove ilhas ultramarinas remotas da geometria metropolitana.
    Para `NLD` e `NOR`, remove ilhas ultramarinas distantes (> 2500 km do polígono principal).
    """
    polys = polygons(f["geometry"])
    if not polys:
        return []
    if iso not in TRIM_OVERSEAS_ISO:
        it = make_item_from_polys(polys, iso, name, iso)
        return [it] if it else []

    out = []
    remaining = polys
    if iso == "FRA":
        guf_polys, other_polys = [], []
        for pg in polys:
            _, pcx, pcy = ring_stats(pg[0])
            if -56.0 <= pcx <= -50.0 and 1.0 <= pcy <= 7.0:
                guf_polys.append(pg)
            else:
                other_polys.append(pg)
        if guf_polys:
            guf_item = make_item_from_polys(guf_polys, "GUF", "French Guiana", "FRA")
            if guf_item:
                out.append(guf_item)
        remaining = other_polys

    if remaining:
        best = max(remaining, key=lambda pg: ring_stats(pg[0])[0])
        _, bx, by = ring_stats(best[0])
        main_polys = [
            pg for pg in remaining
            if haversine((bx, by), ring_stats(pg[0])[1:]) <= OVERSEAS_MAX_KM
        ] or [best]
        main_item = make_item_from_polys(main_polys, iso, name, iso)
        if main_item:
            out.append(main_item)
    return out


def point_in_ring(x, y, ring):
    inside = False
    n = len(ring)
    j = n - 1
    for i in range(n):
        xi, yi = ring[i][0], ring[i][1]
        xj, yj = ring[j][0], ring[j][1]
        if ((yi > y) != (yj > y)) and (x < (xj - xi) * (y - yi) / ((yj - yi) or 1e-12) + xi):
            inside = not inside
        j = i
    return inside


def sea_basin_name(cx, cy, row, col):
    if -98 <= cx <= -60 and 8 <= cy <= 28:
        basin = "Mar do Caribe"
    elif -6 <= cx <= 37 and 30 <= cy <= 46:
        basin = "Mediterrâneo"
    elif -72 <= cx <= 20 and cy < 0:
        basin = "Atlântico Sul"
    elif -82 <= cx <= 10 and cy >= 0:
        basin = "Atlântico Norte"
    elif 20 <= cx <= 115 and cy < 30:
        basin = "Oceano Índico"
    elif cy >= 60:
        basin = "Oceano Ártico"
    elif cy < 0:
        basin = "Pacífico Sul"
    else:
        basin = "Pacífico Norte"
    return f"{basin} Z{row:02d}-{col:02d}"


def make_water_probe(items, simp_by_id):
    """Cria índice espacial dos polígonos terrestres e retorna `(is_land, water_probe)`."""
    land_index = defaultdict(list)
    for it in items:
        for pg in simp_by_id[it["id"]]:
            ring = pg[0]
            xs = [p[0] for p in ring]
            ys = [p[1] for p in ring]
            entry = (min(xs), max(xs), min(ys), max(ys), ring)
            for gx in range(math.floor(entry[0] / LAND_INDEX_CELL), math.floor(entry[1] / LAND_INDEX_CELL) + 1):
                for gy in range(math.floor(entry[2] / LAND_INDEX_CELL), math.floor(entry[3] / LAND_INDEX_CELL) + 1):
                    land_index[(gx, gy)].append(entry)

    def is_land(x, y):
        cell = (math.floor(x / LAND_INDEX_CELL), math.floor(y / LAND_INDEX_CELL))
        for minx, maxx, miny, maxy, ring in land_index.get(cell, ()):
            if minx <= x <= maxx and miny <= y <= maxy:
                if point_in_ring(x, y, ring):
                    return True
        return False

    probe_dirs = [(math.cos(a), math.sin(a)) for a in (k * math.pi / 4 for k in range(8))]

    def water_probe(x, y):
        """Ponto de água logo ao lado do vértice (ou None se ele está cercado de terra)."""
        for dx, dy in probe_dirs:
            px, py = x + dx * COAST_PROBE, y + dy * COAST_PROBE
            if -60 <= py < 75 and not is_land(px, py):
                return (px, py)
        return None

    return is_land, water_probe


def build_sea_zones(items, simp_by_id, owners, adj, land_pairs, start_id, step=15):
    """Gera grade oceânica automática (fallback quando não há marnet) e conecta províncias costeiras."""
    is_land, water_probe = make_water_probe(items, simp_by_id)

    lat_bands = list(range(-60, 75, step))   # 9 faixas (-60..75)
    lon_cols = list(range(-180, 180, step))  # 24 colunas (-180..180)
    sea_cells = {}  # (r, c) -> dict
    next_id = start_id

    for r, lat0 in enumerate(lat_bands):
        lat1 = lat0 + step
        for c, lon0 in enumerate(lon_cols):
            lon1 = lon0 + step
            water_pts = []
            # Amostra grade 5x5 interna para detectar água real e achar centróide na água
            for iy in range(5):
                y = lat0 + (iy + 0.5) * (step / 5.0)
                for ix in range(5):
                    x = lon0 + (ix + 0.5) * (step / 5.0)
                    if not is_land(x, y):
                        water_pts.append((x, y))
            if len(water_pts) < 5:  # < 20% água: célula puramente continental
                continue
            midx, midy = lon0 + step * 0.5, lat0 + step * 0.5
            # Escolhe o ponto de água mais próximo da média dos pontos de água (garante marcador no mar)
            avgx = sum(p[0] for p in water_pts) / len(water_pts)
            avgy = sum(p[1] for p in water_pts) / len(water_pts)
            cx, cy = min(water_pts, key=lambda p: (p[0] - avgx) ** 2 + (p[1] - avgy) ** 2)
            # Se o ponto central exato for água, prefere visualmente mais centrado
            if not is_land(midx, midy):
                cx, cy = midx, midy
            sid = next_id
            next_id += 1
            iso = f"SEA-{r:02d}-{c:02d}"
            ring = [[lon0, lat0], [lon1, lat0], [lon1, lat1], [lon0, lat1], [lon0, lat0]]
            sea_cells[(r, c)] = dict(
                id=sid,
                iso=iso,
                name=sea_basin_name(cx, cy, r + 1, c + 1),
                country="SEA",
                cx=round(cx, 3),
                cy=round(cy, 3),
                ring=ring,
                lon0=lon0, lon1=lon1, lat0=lat0, lat1=lat1,
            )
            adj[sid] = set()

    # Ligações mar-mar (4 vizinhos cardinais com wrap longitudinal -180 <-> +180)
    ncols = len(lon_cols)
    for (r, c), cell in sea_cells.items():
        sid = cell["id"]
        for dr, dc in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            nr, nc = r + dr, (c + dc) % ncols
            nb = sea_cells.get((nr, nc))
            if nb:
                adj[sid].add(nb["id"])
                adj[nb["id"]].add(sid)

    # Costa real: vértice de borda não compartilhado com outra província E com água ao lado.
    # (Divisas entre bases diferentes, como estados x país vizinho, não compartilham vértices
    # mas ficam cercadas de terra, então não viram costa.)
    sea_list = list(sea_cells.values())
    coastal_count = 0
    coast_anchors = {}  # pid -> {sid: {"land": [x, y], "water": [x, y]}}

    def cell_of(x, y):
        r = int(math.floor((y - (-60)) / step))
        c = int(math.floor((x - (-180)) / step)) % ncols
        return sea_cells.get((r, c))

    for it in items:
        pid = it["id"]
        border = sorted(k for k in it["keys"] if len(owners[k]) == 1)
        if len(border) < 2:
            continue
        stride = max(1, len(border) // COAST_MAX_SAMPLES)
        best = {}  # sid -> (dist², land, water)
        for k in border[::stride]:
            x, y = k[0] / GRID, k[1] / GRID
            water = water_probe(x, y)
            if water is None:
                continue
            cell = cell_of(*water)
            if cell is None:
                continue
            d = (water[0] - cell["cx"]) ** 2 + (water[1] - cell["cy"]) ** 2
            if cell["id"] not in best or d < best[cell["id"]][0]:
                best[cell["id"]] = (d, (x, y), water)
        if not best:
            # Fallback para costa cuja célula local foi quase toda terra: zona marítima mais próxima < 1400km
            best_sea = min(sea_list, key=lambda sc: haversine((it["cx"], it["cy"]), (sc["cx"], sc["cy"])))
            if haversine((it["cx"], it["cy"]), (best_sea["cx"], best_sea["cy"])) <= 1400:
                best[best_sea["id"]] = None
        if best:
            coastal_count += 1
            anchors = {}
            for sid, hit in sorted(best.items()):
                adj[pid].add(sid)
                adj[sid].add(pid)
                if hit:
                    _, land, water = hit
                    anchors[str(sid)] = {
                        "land": [round(land[0], 3), round(land[1], 3)],
                        "water": [round(water[0], 3), round(water[1], 3)],
                    }
            if anchors:
                coast_anchors[pid] = anchors

    return sea_list, coastal_count, coast_anchors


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
    ap.add_argument("--marnet", default="data/cache/marnet_plus_20km.gpkg",
                    help="rede marítima do searoute (GeoPackage) para os traçados de navios; ausente = sem traçados")
    args = ap.parse_args()
    node = shutil.which("node")
    if not node:
        ap.error("Node.js é necessário para calcular os entroncamentos terrestres")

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
        items.extend(expand_country_items(f, iso, name))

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

    simp_by_id = {
        it["id"]: simplify_polygons(it["polys"], args.simplify, args.min_area)
        for it in items
    }
    sea_routes, dropped_routes, sea_edge_km = {}, 0, {}
    if args.marnet and Path(args.marnet).exists():
        from sea_routes import build_marnet_sea_network
        _, water_probe = make_water_probe(items, simp_by_id)
        sea_list, coastal_count, coast_anchors, sea_routes, sea_edge_km = build_marnet_sea_network(
            args.marnet,
            items,
            owners,
            adj,
            water_probe,
            start_id=len(items) + 1,
            grid_scale=GRID,
            max_samples=COAST_MAX_SAMPLES,
        )
    else:
        print(f"Aviso: rede marítima {args.marnet} ausente; usando grade oceânica 15°.")
        sea_list, coastal_count, coast_anchors = build_sea_zones(
            items, simp_by_id, owners, adj, land_pairs, start_id=len(items) + 1
        )
    sea_by_id = {sc["id"]: sc for sc in sea_list}

    def any_pos(i):
        if i in by_id:
            return (by_id[i]["cx"], by_id[i]["cy"])
        sc = sea_by_id[i]
        return (sc["cx"], sc["cy"])

    land_route_file = Path(__file__).resolve().parents[1] / "data" / "land-routes.json"
    land_route_distances = {}
    if land_route_file.exists():
        for key, points in json.loads(land_route_file.read_text(encoding="utf-8")).items():
            land_route_distances[key] = round(sum(haversine(a, b) for a, b in zip(points, points[1:])))

    def edge_dist_km(a, b):
        pair = (min(a, b), max(a, b))
        if pair in sea_edge_km:
            return sea_edge_km[pair]
        if pair in land_pairs:
            x, y = by_id[a]["iso"], by_id[b]["iso"]
            distance = land_route_distances.get(f"{x}-{y}") or land_route_distances.get(f"{y}-{x}")
            if distance:
                return distance
        return max(1, round(haversine(any_pos(a), any_pos(b))))

    province_ids = {it["iso"]: it["id"] for it in items}
    # Ligações diretas removidas na revisão das travessias.
    for first, second in (("MYS", "THA"), ("MYS", "SGP"), ("CA-NU", "CA-QC"), ("FIN", "NOR")):
        a, b = province_ids.get(first), province_ids.get(second)
        if a is not None and b is not None:
            adj[a].discard(b)
            adj[b].discard(a)

    biggest = max(i["area"] for i in items) or 1.0
    provinces, features = [], []
    for it in items:
        # raiz quadrada para estados pequenos não ficarem sem renda
        money = round(20 + 80 * math.sqrt(it["area"] / biggest))
        pid = it["id"]
        neighbors = [
            {
                "id": nid,
                "km": edge_dist_km(pid, nid),
                "sea": (nid in sea_by_id) or ((min(pid, nid), max(pid, nid)) not in land_pairs),
            }
            for nid in sorted(adj[pid])
        ]
        terrain = classify_terrain(it["iso"], it["country"], it["cx"], it["cy"])
        provinces.append({
            "id": pid, "name": it["name"], "iso": it["iso"], "country": it["country"],
            "terrain": terrain,
            "is_sea": False,
            "neighbors": neighbors,
            "income": {"money": money, "metal": max(1, money // 10), "oil": max(1, money // 20)},
        })
        features.append({
            "type": "Feature",
            "properties": {"id": it["id"], "name": it["name"], "iso": it["iso"], "country": it["country"],
                           "terrain": terrain, "is_sea": False,
                           "cx": round(it["cx"], 3), "cy": round(it["cy"], 3),
                           **({"coast": coast_anchors[pid]} if pid in coast_anchors else {})},
            "geometry": {"type": "MultiPolygon", "coordinates": simp_by_id[pid]},
        })

    for sc in sea_list:
        sid = sc["id"]
        neighbors = [
            {
                "id": nid,
                "km": edge_dist_km(sid, nid),
                "sea": True,
            }
            for nid in sorted(adj[sid])
        ]
        provinces.append({
            "id": sid, "name": sc["name"], "iso": sc["iso"], "country": "SEA",
            "terrain": "Sea",
            "is_sea": True,
            "neighbors": neighbors,
            "income": {"money": 0, "metal": 0, "oil": 0},
        })
        features.append({
            "type": "Feature",
            "properties": {"id": sid, "name": sc["name"], "iso": sc["iso"], "country": "SEA",
                           "terrain": "Sea", "is_sea": True,
                           "sea_kind": sc.get("sea_kind", "ocean"),
                           "cx": sc["cx"], "cy": sc["cy"]},
            "geometry": {"type": "Polygon", "coordinates": [sc["ring"]]},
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
        expanded = expand_country_items(f, iso, name)
        if not expanded:
            continue
        seen_countries.add(iso)
        for it in expanded:
            simp = simplify_polygons(it["polys"], args.simplify, args.min_area)
            lines = [ring for pg in simp for ring in pg]
            country_features.append({
                "type": "Feature",
                "properties": {
                    "iso": it["iso"],
                    "name": it["name"],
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
    routes_text = json.dumps(sea_routes, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
    (out / "sea-routes.json").write_text(routes_text, encoding="utf-8")
    total = sum(len(v) for v in adj.values()) // 2
    print(f"{len(items)} províncias terrestres ({len(split_done)} países divididos) + {len(sea_list)} zonas marítimas | "
          f"{coastal_count} províncias costeiras | {land_edges} fronteiras terrestres | {total - land_edges} ligações marítimas")
    print(f"world.geojson: {len(geo_text) / 1e6:.1f} MB | countries.geojson: {len(countries_text) / 1e6:.1f} MB ({len(country_features)} países)")
    print("Ilhas ligadas por mar:", ", ".join(by_id[i]["iso"] for i in islands) or "nenhuma")
    print(f"sea-routes.json: {len(sea_routes)} traçados ({dropped_routes} descartados por desvio) | "
          f"{len(routes_text) / 1e6:.2f} MB")
    junction_script = Path(__file__).with_name("build_road_junctions.js")
    subprocess.run([node, str(junction_script), str(out)], check=True)
    print("Gravado em", out.resolve())


if __name__ == "__main__":
    main()

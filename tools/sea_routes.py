"""Traçados marítimos reais para as ligações do mapa, a partir da rede "marnet" do searoute.

A rede (GeoPackage da Eurostat, baseada na Global Shipping Lane Network da ORNL) é lida com
sqlite3 da biblioteca padrão. Para cada zona marítima roda um Dijkstra a partir do ponto da
rede mais próximo do seu centro e extrai o caminho até as zonas vizinhas e até os pontos de
costa ligados a ela. O jogo usa os traçados só para desenhar navios e rotas.
"""
import heapq
import math
import sqlite3
import struct
from collections import defaultdict

NODE_DECIMALS = 4          # vértices iguais até 1e-4° viram o mesmo nó
SNAP_MAX_KM = 400          # ponto mais longe que isso da rede fica sem traçado (linha reta)
SNAP_CELL_DEG = 2.0        # célula do índice espacial dos nós
# Traçado com desvio grande demais (célula que junta dois mares, ponto encaixado longe da costa) é
# descartado: o desvio aceito é o maior entre DETOUR_MIN_EXTRA_KM e (DETOUR_MAX_RATIO - 1) × reta.
DETOUR_MAX_RATIO = 2.0
DETOUR_MIN_EXTRA_KM = 400
SIMPLIFY_TOL_DEG = 0.05
OUT_DECIMALS = 3


def haversine(a, b):
    lon1, lat1, lon2, lat2 = map(math.radians, (a[0], a[1], b[0], b[1]))
    h = math.sin((lat2 - lat1) / 2) ** 2 + math.cos(lat1) * math.cos(lat2) * math.sin((lon2 - lon1) / 2) ** 2
    return 2 * 6371.0 * math.asin(min(1.0, math.sqrt(h)))


def _gpkg_linestring(blob):
    """Coordenadas de um LINESTRING em geometria binária GeoPackage (cabeçalho GP + WKB)."""
    if len(blob) < 8 or blob[:2] != b"GP":
        return []
    flags = blob[3]
    env_kind = (flags >> 1) & 0x07
    env_len = {0: 0, 1: 32, 2: 48, 3: 48, 4: 64}.get(env_kind)
    if env_len is None:
        return []
    off = 8 + env_len
    order = "<" if blob[off] == 1 else ">"
    gtype = struct.unpack_from(order + "I", blob, off + 1)[0] % 1000
    if gtype != 2:  # só LINESTRING
        return []
    n = struct.unpack_from(order + "I", blob, off + 5)[0]
    pts = struct.unpack_from(order + "%dd" % (2 * n), blob, off + 9)
    return [(pts[2 * i], pts[2 * i + 1]) for i in range(n)]


def load_network(path):
    """Lê a rede: devolve (coords dos nós, adjacência {nó: [(vizinho, km)]})."""
    con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        table = con.execute(
            "select table_name from gpkg_contents where data_type = 'features' limit 1"
        ).fetchone()[0]
        geom_col = con.execute(
            "select column_name from gpkg_geometry_columns where table_name = ?", (table,)
        ).fetchone()[0]
        rows = con.execute(f'select "{geom_col}" from "{table}"').fetchall()
    finally:
        con.close()

    index, coords = {}, []
    adj = defaultdict(list)

    def node(p):
        key = (round(p[0], NODE_DECIMALS), round(p[1], NODE_DECIMALS))
        if key not in index:
            index[key] = len(coords)
            coords.append(key)
        return index[key]

    for (blob,) in rows:
        line = _gpkg_linestring(blob or b"")
        for a, b in zip(line, line[1:]):
            na, nb = node(a), node(b)
            if na == nb:
                continue
            km = haversine(coords[na], coords[nb])
            adj[na].append((nb, km))
            adj[nb].append((na, km))
    return coords, adj


class Snapper:
    """Nó da rede mais próximo de um ponto (índice em células de SNAP_CELL_DEG)."""

    def __init__(self, coords):
        self.coords = coords
        self.cells = defaultdict(list)
        for i, (x, y) in enumerate(coords):
            self.cells[(math.floor(x / SNAP_CELL_DEG), math.floor(y / SNAP_CELL_DEG))].append(i)

    def nearest(self, p):
        cx, cy = math.floor(p[0] / SNAP_CELL_DEG), math.floor(p[1] / SNAP_CELL_DEG)
        best, best_km = None, float("inf")
        for ring in range(0, 4):
            for gx in range(cx - ring, cx + ring + 1):
                for gy in range(cy - ring, cy + ring + 1):
                    if max(abs(gx - cx), abs(gy - cy)) != ring:
                        continue
                    for i in self.cells.get((gx, gy), ()):
                        km = haversine(p, self.coords[i])
                        if km < best_km:
                            best, best_km = i, km
            if best is not None and ring >= 1:
                break
        if best is None or best_km > SNAP_MAX_KM:
            return None
        return best


def _dijkstra(adj, src, targets):
    dist = {src: 0.0}
    prev = {}
    left = set(targets)
    heap = [(0.0, src)]
    while heap and left:
        d, u = heapq.heappop(heap)
        if d > dist.get(u, float("inf")):
            continue
        left.discard(u)
        for v, km in adj[u]:
            nd = d + km
            if nd < dist.get(v, float("inf")):
                dist[v] = nd
                prev[v] = u
                heapq.heappush(heap, (nd, v))
    return dist, prev


def _path(prev, src, dst):
    out = [dst]
    while out[-1] != src:
        if out[-1] not in prev:
            return None
        out.append(prev[out[-1]])
    out.reverse()
    return out


def _simplify(pts, tol):
    if len(pts) < 3:
        return pts
    keep = [False] * len(pts)
    keep[0] = keep[-1] = True
    stack = [(0, len(pts) - 1)]
    while stack:
        a, b = stack.pop()
        ax, ay = pts[a]
        bx, by = pts[b]
        dx, dy = bx - ax, by - ay
        norm = math.hypot(dx, dy) or 1e-12
        best, idx = 0.0, None
        for i in range(a + 1, b):
            d = abs(dy * (pts[i][0] - ax) - dx * (pts[i][1] - ay)) / norm
            if d > best:
                best, idx = d, i
        if idx is not None and best > tol:
            keep[idx] = True
            stack.append((a, idx))
            stack.append((idx, b))
    return [p for p, k in zip(pts, keep) if k]


def _unwrap(pts):
    """Evita o salto de 360° ao cruzar o antimeridiano (longitudes contínuas)."""
    out = [pts[0]]
    for x, y in pts[1:]:
        px = out[-1][0]
        while x - px > 180:
            x -= 360
        while px - x > 180:
            x += 360
        out.append((x, y))
    return out


def build_routes(path, sea_list, coast_anchors, adj_ids):
    """Traçados {"a-b": [[lon, lat], ...]} de a para b, para ligações mar-mar e costa-mar."""
    coords, net = load_network(path)
    snap = Snapper(coords)
    sea_by_id = {sc["id"]: sc for sc in sea_list}
    sea_node = {sid: snap.nearest((sc["cx"], sc["cy"])) for sid, sc in sea_by_id.items()}

    # Pontos de chegada a partir de cada zona: zonas vizinhas e pontos de costa ligados a ela.
    wanted = defaultdict(list)  # sid -> [(chave, ponto final, nó final)]
    for sid in sorted(sea_by_id):
        for nid in sorted(adj_ids.get(sid, ())):
            if nid in sea_by_id and sid < nid and sea_node[nid] is not None:
                end = (sea_by_id[nid]["cx"], sea_by_id[nid]["cy"])
                wanted[sid].append((f"{sid}-{nid}", end, sea_node[nid]))
    for pid in sorted(coast_anchors):
        for sid_s, anchor in sorted(coast_anchors[pid].items()):
            sid = int(sid_s)
            water = tuple(anchor["water"])
            node = snap.nearest(water)
            if sid in sea_by_id and node is not None:
                wanted[sid].append((f"{sid}-{pid}", water, node))

    routes, dropped = {}, 0
    for sid in sorted(wanted):
        src = sea_node.get(sid)
        if src is None:
            continue
        start = (sea_by_id[sid]["cx"], sea_by_id[sid]["cy"])
        dist, prev = _dijkstra(net, src, [t[2] for t in wanted[sid]])
        for key, end, node in wanted[sid]:
            nodes = _path(prev, src, node) if node != src else [src]
            if nodes is None:
                continue
            pts = [start] + [coords[i] for i in nodes] + [end]
            length = sum(haversine(a, b) for a, b in zip(pts, pts[1:]))
            straight = haversine(start, end)
            if length - straight > max(DETOUR_MIN_EXTRA_KM, straight * (DETOUR_MAX_RATIO - 1)):
                dropped += 1
                continue
            pts = _simplify(_unwrap(pts), SIMPLIFY_TOL_DEG)
            routes[key] = [[round(x, OUT_DECIMALS), round(y, OUT_DECIMALS)] for x, y in pts]
    return routes, dropped


# Pontos estratégicos (estreitos, canais e cabos) garantidos como waypoints nomeados.
STRATEGIC_CHOKEPOINTS = [
    ("Canal do Panamá", -79.85, 9.15),
    ("Canal de Suez", 32.55, 30.00),
    ("Estreito de Gibraltar", -5.55, 35.98),
    ("Canal da Mancha", 0.50, 50.30),
    ("Estreito de Malaca", 101.20, 2.50),
    ("Estreito de Ormuz", 56.35, 26.55),
    ("Bab el-Mandeb", 43.35, 12.60),
    ("Bósforo", 29.08, 41.15),
    ("Cabo da Boa Esperança", 18.45, -34.60),
    ("Cabo Horn", -67.30, -56.05),
    ("Skagerrak", 10.60, 57.90),
    ("Estreito de Taiwan", 119.60, 24.00),
    ("Estreito da Coreia", 129.50, 34.50),
    ("Estreito de Bering", -169.00, 65.80),
    ("Canal de Yucatán", -85.80, 21.60),
]

COAST_WAYPOINT_SPACING_KM = 320.0
COAST_GRAPH_MERGE_KM = 460.0
OCEAN_WAYPOINT_RADIUS_KM = 1100.0
SECONDARY_COAST_MIN_KM = 850.0


def _bounded_graph_dist(net, src, targets_set, limit_km):
    """Distância mínima na rede até qualquer nó de `targets_set`, podada em `limit_km`."""
    if src in targets_set:
        return 0.0
    dist = {src: 0.0}
    heap = [(0.0, src)]
    while heap:
        d, u = heapq.heappop(heap)
        if d > limit_km:
            return None
        if u in targets_set:
            return d
        if d > dist.get(u, float("inf")):
            continue
        for v, km in net[u]:
            nd = d + km
            if nd <= limit_km and nd < dist.get(v, float("inf")):
                dist[v] = nd
                heapq.heappush(heap, (nd, v))
    return None


def _waypoint_ring(cx, cy, radius_deg, sides=12):
    """Polígono circular/dodecagonal clicável para um waypoint marítimo."""
    cos_lat = max(0.28, math.cos(math.radians(cy)))
    rx = radius_deg / cos_lat
    ry = radius_deg
    # Evita cruzar o antimeridiano ±180°
    if cx - rx < -179.8:
        rx = max(0.2, cx - (-179.8))
    if cx + rx > 179.8:
        rx = max(0.2, 179.8 - cx)
    ring = []
    for i in range(sides):
        ang = 2.0 * math.pi * i / sides
        px = round(cx + rx * math.cos(ang), 3)
        py = round(max(-84.0, min(84.0, cy + ry * math.sin(ang))), 3)
        ring.append([px, py])
    ring.append(ring[0])
    return ring


def _reconstruct_owner_path(prev, u):
    """Caminho do waypoint dono até o nó `u` no Dijkstra multi-fonte."""
    pts = [u]
    while prev[pts[-1]] is not None:
        pts.append(prev[pts[-1]])
    pts.reverse()
    return pts


def _sea_region_label(cx, cy):
    if -98 <= cx <= -60 and 8 <= cy <= 28:
        return "Mar do Caribe"
    if -6 <= cx <= 37 and 30 <= cy <= 46 and not (cx < 0 and cy > 38):
        return "Mediterrâneo"
    if 32 <= cx <= 44 and 12 <= cy <= 30:
        return "Mar Vermelho"
    if 47 <= cx <= 57 and 23 <= cy <= 31:
        return "Golfo Pérsico"
    if 27 <= cx <= 42 and 40 <= cy <= 47:
        return "Mar Negro"
    if 10 <= cx <= 31 and 53 <= cy <= 66:
        return "Mar Báltico"
    if -4 <= cx <= 10 and 50 <= cy <= 62:
        return "Mar do Norte"
    if 100 <= cx <= 122 and 0 <= cy <= 25:
        return "Mar da China Meridional"
    if 120 <= cx <= 142 and 25 <= cy <= 52:
        return "Mar do Japão"
    if -72 <= cx <= 20 and cy < 0:
        return "Atlântico Sul"
    if -82 <= cx <= 10 and cy >= 0:
        return "Atlântico Norte"
    if 20 <= cx <= 115 and cy < 30:
        return "Oceano Índico"
    if cy >= 60:
        return "Oceano Ártico"
    if cy < 0:
        return "Pacífico Sul"
    return "Pacífico Norte"


def build_marnet_sea_network(
    marnet_path,
    items,
    owners,
    adj,
    water_probe,
    start_id,
    grid_scale=10,
    max_samples=400,
):
    """Constrói a rede marítima costeira e oceânica (Abordagem C) direto da `marnet`.

    Retorna `(sea_list, coastal_count, coast_anchors, sea_routes, edge_km)` onde:
    - `sea_list`: lista de waypoints marítimos (`Province { is_sea: true }`)
    - `coast_anchors`: `pid -> {str(sid): {"land": [x, y], "water": [x, y]}}`
    - `sea_routes`: `{"a-b": [[lon, lat], ...]}` seguindo 100% os trechos reais na água
    - `edge_km`: `{(min(a,b), max(a,b)): km}` com a distância náutica real da `marnet`
    """
    coords, net = load_network(marnet_path)
    snap = Snapper(coords)

    # 1) Descobrir âncoras costeiras reais (1 principal + até 1 secundária para países bicosteiros)
    prov_hits = {}  # pid -> [(land_pt, water_pt, marnet_node)]
    for it in items:
        pid = it["id"]
        border = sorted(k for k in it["keys"] if len(owners[k]) == 1)
        if len(border) < 2:
            continue
        stride = max(1, len(border) // max_samples)
        candidates = []
        for k in border[::stride]:
            x, y = k[0] / grid_scale, k[1] / grid_scale
            water = water_probe(x, y)
            if water is None:
                continue
            node = snap.nearest(water)
            if node is not None:
                candidates.append(((x, y), water, node))
        if not candidates:
            # Fallback para ilhas/costas remotas: tenta snap direto pelo centróide
            node = snap.nearest((it["cx"], it["cy"]))
            if node is not None:
                candidates.append(((it["cx"], it["cy"]), coords[node], node))
        if not candidates:
            continue

        # Escolhe a âncora primária mais próxima do centro da província (com menor desvio até a marnet)
        primary = min(
            candidates,
            key=lambda c: haversine((it["cx"], it["cy"]), c[1]) + 0.5 * haversine(c[1], coords[c[2]]),
        )
        chosen = [primary]
        # Verifica se a província possui uma segunda costa distante (ex.: França, Egito, México, Panamá)
        far_cands = [
            c for c in candidates
            if haversine(primary[1], c[1]) >= SECONDARY_COAST_MIN_KM
        ]
        if far_cands:
            secondary = max(far_cands, key=lambda c: haversine(primary[1], c[1]))
            # Só adiciona se na rede marítima também forem costas distintas
            gdist = _bounded_graph_dist(net, primary[2], {secondary[2]}, SECONDARY_COAST_MIN_KM)
            if gdist is None:
                chosen.append(secondary)
        prov_hits[pid] = chosen

    # 2) Selecionar waypoints: estreitos estratégicos -> nós costeiros -> alto-mar (farthest-point)
    waypoints = []       # list of dicts: {node, kind, custom_name}
    wp_nodes_set = set() # marnet node ids já escolhidos

    def add_waypoint(mnode, kind, custom_name=None):
        if mnode in wp_nodes_set:
            return
        wp_nodes_set.add(mnode)
        waypoints.append({"node": mnode, "kind": kind, "custom_name": custom_name})

    # 2a) Choke points estratégicos
    for cname, lon, lat in STRATEGIC_CHOKEPOINTS:
        mnode = snap.nearest((lon, lat))
        if mnode is not None:
            add_waypoint(mnode, "choke", cname)

    # 2b) Waypoints costeiros (cabotagem real ao longo de todas as costas)
    for pid in sorted(prov_hits):
        for _, _, mnode in prov_hits[pid]:
            if mnode in wp_nodes_set:
                continue
            # Checa distância na rede marítima (evita fundir costas opostas de istmos)
            gdist = _bounded_graph_dist(net, mnode, wp_nodes_set, COAST_GRAPH_MERGE_KM)
            if gdist is not None and gdist <= COAST_WAYPOINT_SPACING_KM:
                continue
            add_waypoint(mnode, "coastal")

    # 2c) Alto-mar: amostragem pelo ponto mais distante na `marnet` (garante cobertura global uniforme)
    dist = {w["node"]: 0.0 for w in waypoints}
    heap = [(0.0, w["node"]) for w in waypoints]
    heapq.heapify(heap)
    while heap:
        d, u = heapq.heappop(heap)
        if d > dist.get(u, float("inf")):
            continue
        for v, km in net[u]:
            nd = d + km
            if nd < dist.get(v, float("inf")):
                dist[v] = nd
                heapq.heappush(heap, (nd, v))

    while True:
        farthest_node, farthest_dist = max(dist.items(), key=lambda kv: kv[1])
        if farthest_dist <= OCEAN_WAYPOINT_RADIUS_KM:
            break
        add_waypoint(farthest_node, "ocean")
        dist[farthest_node] = 0.0
        inc_heap = [(0.0, farthest_node)]
        while inc_heap:
            d, u = heapq.heappop(inc_heap)
            if d > dist.get(u, float("inf")):
                continue
            for v, km in net[u]:
                nd = d + km
                if nd < dist.get(v, float("inf")):
                    dist[v] = nd
                    heapq.heappush(inc_heap, (nd, v))

    # Ordena waypoints de forma determinística por (lat, lon) para IDs estáveis
    waypoints.sort(key=lambda w: (round(coords[w["node"]][1], 3), round(coords[w["node"]][0], 3)))

    # 3) Multi-source Voronoi Dijkstra na `marnet` a partir de todos os waypoints
    v_dist = {}
    v_owner = {}
    v_prev = {}
    v_heap = []
    for idx, w in enumerate(waypoints):
        mnode = w["node"]
        v_dist[mnode] = 0.0
        v_owner[mnode] = idx
        v_prev[mnode] = None
        v_heap.append((0.0, idx, mnode))
    heapq.heapify(v_heap)

    while v_heap:
        d, widx, u = heapq.heappop(v_heap)
        if d > v_dist.get(u, float("inf")):
            continue
        for v, km in net[u]:
            nd = d + km
            if nd < v_dist.get(v, float("inf")):
                v_dist[v] = nd
                v_owner[v] = widx
                v_prev[v] = u
                heapq.heappush(v_heap, (nd, widx, v))

    # 4) Criar sea_list (províncias marítimas) com nomes amigáveis e polígonos clicáveis
    sea_list = []
    basin_counts = defaultdict(int)
    for idx, w in enumerate(waypoints):
        sid = start_id + idx
        cx, cy = coords[w["node"]]
        kind = w["kind"]
        if w["custom_name"]:
            name = w["custom_name"]
        else:
            basin = _sea_region_label(cx, cy)
            basin_counts[(basin, kind)] += 1
            prefix = "Costa" if kind == "coastal" else "Alto-Mar"
            name = f"{prefix} · {basin} {basin_counts[(basin, kind)]:02d}"
        radius = 0.78 if kind in ("coastal", "choke") else 1.25
        sea_list.append(dict(
            id=sid,
            iso=f"SEA-{idx + 1:03d}",
            name=name,
            country="SEA",
            cx=round(cx, 3),
            cy=round(cy, 3),
            ring=_waypoint_ring(cx, cy, radius),
            sea_kind=kind,
            mnode=w["node"],
        ))
        adj[sid] = set()

    # 5) Arestas mar-mar pelo grafo dual de Voronoi na `marnet` (100% sobre água, conexo)
    best_pair = {}  # (a_idx, b_idx) -> (total_km, u, v)
    for u, nbs in net.items():
        ou = v_owner.get(u)
        if ou is None:
            continue
        for v, km in nbs:
            ov = v_owner.get(v)
            if ov is None or ov == ou:
                continue
            total = v_dist[u] + km + v_dist[v]
            if ou < ov:
                pair, cand = (ou, ov), (total, u, v)
            else:
                pair, cand = (ov, ou), (total, v, u)
            if pair not in best_pair or total < best_pair[pair][0]:
                best_pair[pair] = cand

    sea_routes = {}
    edge_km = {}

    for (a_idx, b_idx), (total_km, u, v) in sorted(best_pair.items()):
        sid_a = sea_list[a_idx]["id"]
        sid_b = sea_list[b_idx]["id"]
        adj[sid_a].add(sid_b)
        adj[sid_b].add(sid_a)
        edge_km[(min(sid_a, sid_b), max(sid_a, sid_b))] = max(1, round(total_km))

        path_a = _reconstruct_owner_path(v_prev, u)
        path_b = _reconstruct_owner_path(v_prev, v)
        path_b.reverse()
        node_seq = path_a + path_b
        pts = [coords[i] for i in node_seq]
        pts = _simplify(_unwrap(pts), SIMPLIFY_TOL_DEG)
        sea_routes[f"{sid_a}-{sid_b}"] = [[round(x, OUT_DECIMALS), round(y, OUT_DECIMALS)] for x, y in pts]

    # 6) Conectar províncias costeiras aos waypoints donos de suas âncoras
    coast_anchors = {}
    coastal_count = 0
    for pid, hits in sorted(prov_hits.items()):
        anchors = {}
        for land_pt, water_pt, mnode in hits:
            w_idx = v_owner.get(mnode)
            if w_idx is None:
                continue
            sid = sea_list[w_idx]["id"]
            adj[pid].add(sid)
            adj[sid].add(pid)
            anchors[str(sid)] = {
                "land": [round(land_pt[0], 3), round(land_pt[1], 3)],
                "water": [round(water_pt[0], 3), round(water_pt[1], 3)],
            }
            path_w = _reconstruct_owner_path(v_prev, mnode)
            pts = [coords[i] for i in path_w] + [water_pt]
            real_km = v_dist[mnode] + haversine(coords[mnode], water_pt)
            pair = (min(pid, sid), max(pid, sid))
            km_val = max(25, round(real_km))
            if pair not in edge_km or km_val < edge_km[pair]:
                edge_km[pair] = km_val
            pts = _simplify(_unwrap(pts), SIMPLIFY_TOL_DEG)
            sea_routes[f"{sid}-{pid}"] = [[round(x, OUT_DECIMALS), round(y, OUT_DECIMALS)] for x, y in pts]
        if anchors:
            coastal_count += 1
            coast_anchors[pid] = anchors

    return sea_list, coastal_count, coast_anchors, sea_routes, edge_km

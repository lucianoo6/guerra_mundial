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

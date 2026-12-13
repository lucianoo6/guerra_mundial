use game_core::config::{RoadTerritories, ROAD_PROGRESS_SCALE};
use game_core::{ProvinceId, World};
use serde_json::Value;
use std::collections::BTreeMap;

type Point = [f64; 2];
type Ring = Vec<Point>;

fn features(geo: &Value) -> impl Iterator<Item = &Value> {
    geo["features"].as_array().into_iter().flatten()
}

fn feature_center(feature: &Value) -> Option<(ProvinceId, Point)> {
    let props = &feature["properties"];
    Some((
        u32::try_from(props["id"].as_u64()?).ok()?,
        [props["cx"].as_f64()?, props["cy"].as_f64()?],
    ))
}

pub(super) fn air_centers(geo: &Value) -> BTreeMap<ProvinceId, [i32; 2]> {
    features(geo)
        .filter_map(feature_center)
        .map(|(id, point)| (id, point.map(|v| (v * 1_000_000.0).round() as i32)))
        .collect()
}

struct Polygon {
    province: ProvinceId,
    rings: Vec<Ring>,
    min: Point,
    max: Point,
}

impl Polygon {
    fn new(province: ProvinceId, data: &Value) -> Option<Self> {
        let rings: Vec<Ring> = serde_json::from_value(data.clone()).ok()?;
        let outer = rings.first()?;
        let (mut min, mut max) = (*outer.first()?, *outer.first()?);
        for point in outer {
            for i in 0..2 {
                min[i] = min[i].min(point[i]);
                max[i] = max[i].max(point[i]);
            }
        }
        Some(Self {
            province,
            rings,
            min,
            max,
        })
    }

    fn overlaps_segment(&self, from: Point, to: Point) -> bool {
        (0..2).all(|i| self.min[i] <= from[i].max(to[i]) && self.max[i] >= from[i].min(to[i]))
    }

    fn contains(&self, point: Point) -> bool {
        self.rings
            .first()
            .is_some_and(|ring| inside_ring(point, ring))
            && !self
                .rings
                .iter()
                .skip(1)
                .any(|ring| inside_ring(point, ring))
    }
}

fn inside_ring([x, y]: Point, ring: &Ring) -> bool {
    ring.windows(2).fold(false, |inside, edge| {
        let ([ax, ay], [bx, by]) = (edge[0], edge[1]);
        inside ^ ((ay > y) != (by > y) && x < ax + (y - ay) * (bx - ax) / (by - ay))
    })
}

fn difference(from: Point, to: Point) -> Point {
    [to[0] - from[0], to[1] - from[1]]
}

fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn intersection(from: Point, to: Point, a: Point, b: Point) -> Option<f64> {
    let line = difference(from, to);
    let border = difference(a, b);
    let det = cross(line, border);
    if det.abs() <= f64::EPSILON {
        return None;
    }
    let separation = difference(from, a);
    let progress = cross(separation, border) / det;
    let border_progress = cross(separation, line) / det;
    ((0.0..=1.0).contains(&progress) && (0.0..=1.0).contains(&border_progress)).then_some(progress)
}

fn segment_territories(
    from: Point,
    to: Point,
    polygons: &[Polygon],
) -> Vec<(f64, f64, ProvinceId)> {
    let candidates: Vec<_> = polygons
        .iter()
        .filter(|p| p.overlaps_segment(from, to))
        .collect();
    let mut cuts = vec![0.0, 1.0];
    for polygon in &candidates {
        for ring in &polygon.rings {
            cuts.extend(
                ring.windows(2)
                    .filter_map(|edge| intersection(from, to, edge[0], edge[1])),
            );
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup();
    cuts.windows(2)
        .filter_map(|cut| {
            let at = (cut[0] + cut[1]) / 2.0;
            let point = [
                from[0] + (to[0] - from[0]) * at,
                from[1] + (to[1] - from[1]) * at,
            ];
            candidates
                .iter()
                .find(|polygon| polygon.contains(point))
                .map(|polygon| (cut[0], cut[1], polygon.province))
        })
        .collect()
}

fn route_territories(line: &[Point], polygons: &[Polygon]) -> Vec<(u32, u32, ProvinceId)> {
    // Mesma proporção de cada segmento usada pela interpolação de rotas do mapa.
    let lengths: Vec<_> = line
        .windows(2)
        .map(|segment| {
            let [from, to] = [segment[0], segment[1]];
            let [dx, dy] = difference(from, to);
            let latitude = ((from[1] + to[1]) / 2.0).to_radians();
            (dx * latitude.cos()).hypot(dy)
        })
        .collect();
    let total = lengths.iter().sum::<f64>();
    if total <= f64::EPSILON {
        return Vec::new();
    }
    let mut covered = Vec::new();
    let mut before = 0.0;
    for (segment, length) in line.windows(2).zip(lengths) {
        let progress = |fraction: f64| {
            ((before + fraction * length) / total * f64::from(ROAD_PROGRESS_SCALE)).round() as u32
        };
        for (start, end, id) in segment_territories(segment[0], segment[1], polygons) {
            let (start, end) = (progress(start), progress(end));
            if start < end {
                covered.push((start, end, id));
            }
        }
        before += length;
    }
    covered
}

pub(super) fn road_territories(world: &World, geo: &Value) -> RoadTerritories {
    let provinces: BTreeMap<_, _> = world
        .provinces
        .iter()
        .filter(|p| !p.is_sea)
        .map(|p| (p.id, p))
        .collect();
    let centers: BTreeMap<_, _> = features(geo).filter_map(feature_center).collect();
    let mut polygons = Vec::new();
    for feature in features(geo) {
        let Some((id, _)) = feature_center(feature).filter(|(id, _)| provinces.contains_key(id))
        else {
            continue;
        };
        let geometry = &feature["geometry"];
        let coordinates = &geometry["coordinates"];
        match geometry["type"].as_str() {
            Some("Polygon") => polygons.extend(Polygon::new(id, coordinates)),
            Some("MultiPolygon") => polygons.extend(
                coordinates
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|poly| Polygon::new(id, poly)),
            ),
            _ => {}
        }
    }
    let curves: BTreeMap<String, Vec<Point>> =
        serde_json::from_str(include_str!("../../data/land-routes.json")).unwrap_or_default();
    let mut roads = BTreeMap::new();
    for (&from, province) in &provinces {
        for edge in province
            .neighbors
            .iter()
            .filter(|edge| !edge.sea && from < edge.id)
        {
            let to = edge.id;
            let (Some(next), Some(&a), Some(&b)) =
                (provinces.get(&to), centers.get(&from), centers.get(&to))
            else {
                continue;
            };
            let forward = format!("{}-{}", province.iso, next.iso);
            let reverse = format!("{}-{}", next.iso, province.iso);
            let line = curves
                .get(&forward)
                .cloned()
                .or_else(|| {
                    curves
                        .get(&reverse)
                        .map(|line| line.iter().rev().copied().collect())
                })
                .unwrap_or_else(|| vec![a, b]);
            if line
                .windows(2)
                .any(|pair| (pair[0][0] - pair[1][0]).abs() > 180.0)
            {
                continue;
            }
            let spans = route_territories(&line, &polygons);
            let reversed = spans
                .iter()
                .rev()
                .map(|&(start, end, id)| {
                    (ROAD_PROGRESS_SCALE - end, ROAD_PROGRESS_SCALE - start, id)
                })
                .collect();
            roads.insert((from, to), spans);
            roads.insert((to, from), reversed);
        }
    }
    roads
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estrada_bolivia_acre_cruza_fronteira_depois_da_metade() {
        let world: World = serde_json::from_str(include_str!("../../data/world.json")).unwrap();
        let geo = serde_json::from_str(include_str!("../../data/world.geojson")).unwrap();
        let find = |iso: &str| world.provinces.iter().find(|p| p.iso == iso).unwrap().id;
        let (bolivia, acre) = (find("BOL"), find("BR-AC"));
        let roads = road_territories(&world, &geo);
        let spans = &roads[&(bolivia, acre)];
        let enter = spans.iter().find(|&&(_, _, id)| id == acre).unwrap().0;
        assert!(enter > 510_000 && enter < ROAD_PROGRESS_SCALE, "{spans:?}");
        let reversed = &roads[&(acre, bolivia)];
        assert!(reversed
            .iter()
            .any(|&(_, end, id)| id == acre && end == ROAD_PROGRESS_SCALE - enter));
    }
}

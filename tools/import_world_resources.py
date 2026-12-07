#!/usr/bin/env python3
"""
Importa indicadores reais de Economia (Dinheiro), Mineração/Indústria (Metal),
Petróleo e Tecnologia (P&D) para as 50 nações de `data/scenario_world.json`
usando fontes abertas e gratuitas:
  - World Bank Open Data API v2 (https://api.worldbank.org/v2)
  - Our World in Data (OWID) Energy Dataset (CC BY)

Saída: `data/world_resources_data.json` (dados brutos + índices normalizados
balanceados para gameplay, prontos para inspeção ou integração no `game-core`).

Uso:
  python tools/import_world_resources.py                 # baixa dados e salva world_resources_data.json
  python tools/import_world_resources.py --apply         # baixa dados e aplica em scenario_world.json
  python tools/import_world_resources.py --from-cache --apply  # aplica direto do cache local
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import math
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCENARIO_PATH = ROOT / "data" / "scenario_world.json"
WORLD_PATH = ROOT / "data" / "world.json"
OUT_PATH = ROOT / "data" / "world_resources_data.json"

WB_INDICATORS = {
    "gdp_usd": "NY.GDP.MKTP.CD",          # PIB nominal (USD) -> dinheiro
    "manuf_usd": "NV.IND.MANF.CD",        # Manufatura / indústria (USD) -> metal
    "mineral_rents_pct": "NY.GDP.MINR.RT.ZS",  # Renda mineral (% PIB) -> metal
    "oil_rents_pct": "NY.GDP.PETR.RT.ZS",      # Renda de petróleo (% PIB) -> petróleo (fallback)
    "rd_pct_gdp": "GB.XPD.RSDV.GD.ZS",         # Gasto em P&D (% PIB) -> tecnologia
    "hightech_exp_pct": "TX.VAL.TECH.MF.ZS",   # Exportação de alta tech (% manuf.) -> tecnologia
}

OWID_ENERGY_URL = (
    "https://raw.githubusercontent.com/owid/energy-data/master/owid-energy-data.csv"
)

# Alguns códigos no cenário podem diferir ligeiramente do ISO-3 do World Bank / OWID
ISO_ALIAS = {
    "TWN": "TWN",
}


def http_get_text(url: str, timeout: int = 30) -> str:
    req = urllib.request.Request(
        url,
        headers={"User-Agent": "GuerraMundial-DataImporter/1.0 (+https://github.com/lucianoo6/guerra_mundial)"},
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read().decode("utf-8")


def fetch_world_bank_indicator(indicator: str, iso_codes: list[str]) -> dict[str, dict]:
    """Busca o valor mais recente não-nulo (2016-2024) para a lista de ISO-3."""
    codes_param = ";".join(sorted(set(iso_codes)))
    url = (
        f"https://api.worldbank.org/v2/country/{codes_param}/indicator/{indicator}"
        f"?format=json&per_page=2000&date=2016:2024"
    )
    raw = json.loads(http_get_text(url))
    if not isinstance(raw, list) or len(raw) < 2 or not isinstance(raw[1], list):
        return {}

    latest: dict[str, dict] = {}
    for row in raw[1]:
        iso = row.get("countryiso3code")
        val = row.get("value")
        year = row.get("date")
        if not iso or val is None:
            continue
        yr = int(year) if str(year).isdigit() else 0
        prev = latest.get(iso)
        if prev is None or yr > prev["year"]:
            latest[iso] = {"value": float(val), "year": yr}
    return latest


def fetch_owid_oil(iso_set: set[str]) -> dict[str, dict]:
    """Lê produção de petróleo (TWh) e gás (TWh) mais recentes no CSV da OWID."""
    text = http_get_text(OWID_ENERGY_URL, timeout=60)
    reader = csv.DictReader(io.StringIO(text))
    latest: dict[str, dict] = {}
    for row in reader:
        iso = (row.get("iso_code") or "").strip().upper()
        if iso not in iso_set:
            continue
        yr_str = row.get("year") or ""
        if not yr_str.isdigit():
            continue
        yr = int(yr_str)
        if yr < 2015:
            continue
        oil_s = row.get("oil_production") or ""
        gas_s = row.get("gas_production") or ""
        if not oil_s and not gas_s:
            continue
        entry = latest.setdefault(iso, {"oil_twh": None, "oil_year": 0, "gas_twh": None, "gas_year": 0})
        if oil_s:
            try:
                v = float(oil_s)
                if yr >= entry["oil_year"]:
                    entry["oil_twh"] = v
                    entry["oil_year"] = yr
            except ValueError:
                pass
        if gas_s:
            try:
                v = float(gas_s)
                if yr >= entry["gas_year"]:
                    entry["gas_twh"] = v
                    entry["gas_year"] = yr
            except ValueError:
                pass
    return latest


def log_norm(val: float | None, lo: float, hi: float) -> float:
    """Normaliza log10(1 + val) para [0.0, 1.0]."""
    if val is None or val <= 0:
        return 0.0
    lv = math.log10(1.0 + val)
    llo = math.log10(1.0 + lo)
    lhi = math.log10(1.0 + hi)
    if lhi <= llo:
        return 0.0
    return max(0.0, min(1.0, (lv - llo) / (lhi - llo)))


def lin_norm(val: float | None, lo: float, hi: float) -> float:
    if val is None:
        return 0.0
    return max(0.0, min(1.0, (val - lo) / max(1e-9, hi - lo)))


def mult_from_score(score_0_100: float, lo: float = 0.75, hi: float = 1.50) -> float:
    """Converte score 0..100 em multiplicador balanceado de gameplay."""
    return round(lo + (score_0_100 / 100.0) * (hi - lo), 2)


def apply_to_scenario(results: list[dict]) -> None:
    scenario = json.loads(SCENARIO_PATH.read_text(encoding="utf-8"))
    by_iso = {r["iso"]: r for r in results}
    updated = 0
    tier3_names = []
    for pl in scenario.get("players", []):
        iso = pl["provinces"][0]
        rec = by_iso.get(iso)
        if not rec:
            continue
        m = rec["suggested_multipliers"]
        pl["research_speed_pct"] = int(round(m["research_speed"] * 100))
        pl["resource_multipliers"] = {
            "money_pct": int(round(m["money"] * 100)),
            "metal_pct": int(round(m["metal"] * 100)),
            "oil_pct": int(round(m["oil"] * 100)),
        }
        if rec["scores"]["tech_tier"] >= 3:
            pl["starting_techs"] = ["field_logistics"]
            tier3_names.append(f"{pl['name']} ({iso})")
        else:
            pl.pop("starting_techs", None)
        updated += 1
    SCENARIO_PATH.write_text(
        json.dumps(scenario, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"Aplicado em {SCENARIO_PATH} ({updated} nações).")
    if tier3_names:
        print("Tier 3 (iniciam com field_logistics):", ", ".join(tier3_names))


def main() -> int:
    parser = argparse.ArgumentParser(description="Importa dados reais (World Bank + OWID) para Guerra Mundial")
    parser.add_argument("--from-cache", action="store_true", help="Usa data/world_resources_data.json existente sem baixar novamente")
    parser.add_argument("--apply", action="store_true", help="Aplica multiplicadores, research_speed_pct e starting_techs em data/scenario_world.json")
    args = parser.parse_args()

    if args.from_cache and OUT_PATH.exists():
        payload = json.loads(OUT_PATH.read_text(encoding="utf-8"))
        results = payload.get("nations", [])
        print(f"Carregado do cache {OUT_PATH} ({len(results)} nações).")
        if args.apply:
            apply_to_scenario(results)
        return 0

    scenario = json.loads(SCENARIO_PATH.read_text(encoding="utf-8"))
    world = json.loads(WORLD_PATH.read_text(encoding="utf-8"))

    prov_counts: dict[str, int] = {}
    for p in world.get("provinces", []):
        if p.get("is_sea"):
            continue
        c = p.get("country") or p.get("iso")
        if c:
            prov_counts[c] = prov_counts.get(c, 0) + 1

    nations = []
    iso_list = []
    for pl in scenario.get("players", []):
        iso = pl["provinces"][0]
        wb_iso = ISO_ALIAS.get(iso, iso)
        nations.append({
            "id": pl["id"],
            "name": pl["name"],
            "iso": iso,
            "wb_iso": wb_iso,
            "provinces_count": prov_counts.get(iso, 0),
        })
        iso_list.append(wb_iso)

    print(f"Carregadas {len(nations)} nações de {SCENARIO_PATH.name}.")

    wb_data: dict[str, dict[str, dict]] = {}
    for key, code in WB_INDICATORS.items():
        print(f"Buscando World Bank [{code}] ({key})...")
        try:
            wb_data[key] = fetch_world_bank_indicator(code, iso_list)
            print(f"  -> {len(wb_data[key])}/{len(iso_list)} países com dados.")
        except Exception as exc:
            print(f"  [AVISO] Falha em {code}: {exc}", file=sys.stderr)
            wb_data[key] = {}

    print("Buscando OWID Energy Dataset (oil_production / gas_production)...")
    try:
        owid_data = fetch_owid_oil(set(iso_list))
        print(f"  -> {len(owid_data)}/{len(iso_list)} países com dados energéticos.")
    except Exception as exc:
        print(f"  [AVISO] Falha na OWID: {exc}", file=sys.stderr)
        owid_data = {}

    results = []
    for n in nations:
        iso = n["wb_iso"]
        gdp = (wb_data["gdp_usd"].get(iso) or {}).get("value")
        manuf = (wb_data["manuf_usd"].get(iso) or {}).get("value")
        min_pct = (wb_data["mineral_rents_pct"].get(iso) or {}).get("value")
        oil_pct = (wb_data["oil_rents_pct"].get(iso) or {}).get("value")
        rd_pct = (wb_data["rd_pct_gdp"].get(iso) or {}).get("value")
        ht_pct = (wb_data["hightech_exp_pct"].get(iso) or {}).get("value")
        ow = owid_data.get(iso) or {}
        oil_twh = ow.get("oil_twh")
        gas_twh = ow.get("gas_twh")

        # 1) Score de Dinheiro (0..100): PIB nominal em escala log (50B .. 28T USD)
        money_score = round(log_norm(gdp, 3e10, 2.8e13) * 100, 1)

        # 2) Score de Metal / Indústria (0..100): 60% manufatura (USD log) + 40% renda mineral (% PIB + valor absoluto)
        mineral_usd = (gdp * min_pct / 100.0) if (gdp and min_pct) else 0.0
        metal_raw = 0.55 * log_norm(manuf, 5e9, 5e12) + 0.45 * log_norm(mineral_usd, 1e8, 8e10)
        metal_score = round(metal_raw * 100, 1)

        # 3) Score de Petróleo (0..100): produção real OWID (TWh, log 5 .. 10000 TWh) + fallback de oil_rents_pct
        if oil_twh is not None and oil_twh > 0:
            oil_raw = log_norm(oil_twh, 5.0, 9500.0)
        elif oil_pct is not None and oil_pct > 0 and gdp:
            oil_raw = log_norm(gdp * oil_pct / 100.0, 1e8, 3e11)
        else:
            oil_raw = 0.05  # mínimo base para jogabilidade
        oil_score = round(oil_raw * 100, 1)

        # 4) Score de Tecnologia (0..100): 65% P&D (% PIB, 0..5%) + 35% exportação alta tech (0..45%)
        rd_n = lin_norm(rd_pct, 0.1, 4.8) if rd_pct is not None else 0.25
        ht_n = lin_norm(ht_pct, 1.0, 42.0) if ht_pct is not None else 0.20
        tech_score = round((0.65 * rd_n + 0.35 * ht_n) * 100, 1)

        # Tier tecnológico sugerido (1=Base, 2=Avançado, 3=Ponta)
        tech_tier = 3 if tech_score >= 60 else 2 if tech_score >= 32 else 1

        results.append({
            "id": n["id"],
            "iso": n["iso"],
            "name": n["name"],
            "provinces": n["provinces_count"],
            "raw": {
                "gdp_usd_b": round(gdp / 1e9, 1) if gdp else None,
                "manuf_usd_b": round(manuf / 1e9, 1) if manuf else None,
                "mineral_rents_pct": round(min_pct, 2) if min_pct is not None else None,
                "oil_production_twh": round(oil_twh, 1) if oil_twh is not None else None,
                "gas_production_twh": round(gas_twh, 1) if gas_twh is not None else None,
                "oil_rents_pct": round(oil_pct, 2) if oil_pct is not None else None,
                "rd_pct_gdp": round(rd_pct, 2) if rd_pct is not None else None,
                "hightech_exp_pct": round(ht_pct, 1) if ht_pct is not None else None,
            },
            "scores": {
                "money": money_score,
                "metal": metal_score,
                "oil": oil_score,
                "tech": tech_score,
                "tech_tier": tech_tier,
            },
            "suggested_multipliers": {
                "money": mult_from_score(money_score, 0.75, 1.45),
                "metal": mult_from_score(metal_score, 0.75, 1.50),
                "oil": mult_from_score(oil_score, 0.65, 1.65),
                "research_speed": mult_from_score(tech_score, 0.85, 1.30),
            },
        })

    payload = {
        "sources": {
            "world_bank": "https://api.worldbank.org/v2 (CC BY 4.0)",
            "owid_energy": OWID_ENERGY_URL + " (CC BY 4.0)",
        },
        "nations_count": len(results),
        "nations": results,
    }
    OUT_PATH.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"\nSalvo em {OUT_PATH} ({len(results)} nações).\n")

    if args.apply:
        apply_to_scenario(results)

    # Resumo tabular (ordenado por soma de scores)
    print(f"{'ISO':<4} {'Nação':<20} {'Money':>6} {'Metal':>6} {'Oil':>6} {'Tech':>6} {'Tier':>4} | {'x$':>5} {'xM':>5} {'xO':>5} {'xRes':>5}")
    print("-" * 82)
    for r in sorted(results, key=lambda x: x["scores"]["money"] + x["scores"]["oil"] + x["scores"]["tech"], reverse=True)[:20]:
        s = r["scores"]
        m = r["suggested_multipliers"]
        print(
            f"{r['iso']:<4} {r['name'][:20]:<20} {s['money']:6.1f} {s['metal']:6.1f} {s['oil']:6.1f} {s['tech']:6.1f} {s['tech_tier']:4d} | "
            f"{m['money']:5.2f} {m['metal']:5.2f} {m['oil']:5.2f} {m['research_speed']:5.2f}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

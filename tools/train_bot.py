"""Treina um perfil declarativo usando o simulador Rust. Python 3.10+."""
import argparse
import json
import os
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path
import random
import subprocess
import sys
import threading
import time


ROOT = Path(__file__).resolve().parents[1]
INITIAL = {
    "open_vp": 30, "enemy_bonus": 25, "neutral_bonus": 15,
    "defended_vp": 20, "min_attack_ratio_pct": 110, "distance_penalty": 0, "supply_cut_weight": 15,
    "ground_reserve_pct": 125, "aviation_reserve_pct": 125, "refine_revenue_pct": 100,
}


@dataclass(frozen=True)
class Trial:
    weights: dict
    results: list

    def metrics(self):
        outcomes = [r["outcome"] for r in self.results]
        return {
            "matches": len(outcomes),
            "wins": outcomes.count(1),
            "draws": outcomes.count(0),
            "losses": outcomes.count(-1),
            "mean_vp_margin": round(
                sum(r["vp_margin"] for r in self.results) / len(outcomes), 3
            ),
        }

class TrainingCancelled(Exception):
    """O operador cancelou o treino."""


def stop_on_input(cancel):
    # O fechamento do pipe também cancela quando o servidor encerra.
    os.read(sys.stdin.fileno(), 1)
    cancel.set()


def simulator_output(executable, runs, cancel):
    with subprocess.Popen(
        [str(executable)], cwd=ROOT, encoding="utf-8", stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as process:
        try:
            arguments = json.dumps(runs)
            while not cancel.is_set():
                try:
                    result, _ = process.communicate(arguments, timeout=0.25)
                    if process.returncode:
                        raise subprocess.CalledProcessError(process.returncode, process.args)
                    return json.loads(result)
                except subprocess.TimeoutExpired:
                    arguments = None
            raise TrainingCancelled
        finally:
            if process.poll() is None:
                process.kill()
                process.communicate()


def simulate(executable, weights, seeds, ticks, cancel, specialist_side=None, opponent=None):
    runs = [
        {"weights": weights, "seed": seed, "side": side, "max_ticks": ticks,
         "opponent_weights": opponent}
        for seed in seeds
        for side in ((0, 1) if specialist_side is None else (specialist_side,))
    ]
    return Trial(weights, simulator_output(executable, runs, cancel))



FUEL_WEIGHTS = {"ground_reserve_pct", "aviation_reserve_pct", "refine_revenue_pct"}


def weight_bounds(key):
    if key in {"ground_reserve_pct", "aviation_reserve_pct"}:
        return 100, 300
    if key == "refine_revenue_pct":
        return 0, 100
    return (50, 300) if key == "min_attack_ratio_pct" else (0, 200)


def mutate(weights, rng):
    candidate = weights.copy()
    for key in rng.sample(list(candidate), rng.randint(1, 3)):
        low, high = weight_bounds(key)
        candidate[key] = min(high, max(low, candidate[key] + rng.choice((-1, 1)) * rng.randint(5, 40)))
    return candidate


def emit(event, **values):
    print(json.dumps({"event": event, **values}), flush=True)


def validation_summary(trial):
    declared_wins = [r for r in trial.results if r["finished"] and r["outcome"] == 1]
    declared_losses = [r for r in trial.results if r["finished"] and r["outcome"] == -1]
    return {
        **trial.metrics(),
        "declared_wins": len(declared_wins),
        "declared_losses": len(declared_losses),
        "mean_hp_margin": sum(r["hp_margin"] for r in trial.results) / len(trial.results),
        "tick_limits": sum(not r["finished"] for r in trial.results),
        "mean_win_ticks": (
            sum(r["ticks"] for r in declared_wins) / len(declared_wins)
            if declared_wins else None
        ),
    }


def compare_trials(initial, final):
    before = validation_summary(initial)
    after = validation_summary(final)
    time_saved = sum(
        old["ticks"] - new["ticks"]
        for old, new in zip(initial.results, final.results, strict=True)
        if old["finished"] and new["finished"] and old["outcome"] == new["outcome"] == 1
    )
    for criterion, difference in (
        ("declared_wins", after["declared_wins"] - before["declared_wins"]),
        ("vp", after["mean_vp_margin"] - before["mean_vp_margin"]),
        ("time", time_saved),
        ("hp", after["mean_hp_margin"] - before["mean_hp_margin"]),
    ):
        if difference:
            return ("better" if difference > 0 else "worse"), criterion
    return "equal", None


def compare_validation(initial, final):
    verdict, criterion = compare_trials(initial, final)
    return {
        "initial": validation_summary(initial), "final": validation_summary(final),
        "verdict": verdict, "criterion": criterion,
        "same_weights": initial.weights == final.weights,
    }


def describe_candidates(trials, best):
    baseline = trials[0]
    rows = []
    for index, trial in enumerate(trials):
        verdict, criterion = compare_trials(baseline, trial)
        rows.append({
            "index": index,
            "selected": trial is best,
            "comparison": verdict, "criterion": criterion,
            "changes": {key: [baseline.weights[key], value] for key, value in trial.weights.items()
                        if baseline.weights[key] != value},
            "metrics": trial.metrics(),
            "matches": [{key: match[key] for key in ("side", "outcome", "finished", "ticks", "vp_margin")}
                        for match in trial.results],
        })
    return rows


def train(args, cancel, source):
    rng = random.Random(args.seed if args.seed is not None else (None if args.json_events else 42))
    weights = source["weights"].copy() if source else INITIAL.copy()
    initial_weights = weights.copy()
    name = args.name or (source["name"] if source else "Chefe treinado")
    if args.specialist_side is not None:
        suffix = " · " + ("Brasil", "Argentina")[args.specialist_side]
        if not name.endswith(suffix):
            name = name[:80 - len(suffix)].rstrip() + suffix

    def evaluate(weights, seeds, ticks):
        opponent = initial_weights if args.specialist_side is not None else None
        return simulate(args.simulator, weights, seeds, ticks, cancel, args.specialist_side, opponent)

    total = 0
    start = time.monotonic()
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        for epoch in range(1, args.epochs + 1):
            epoch_start = time.monotonic()
            seeds = [rng.getrandbits(63) for _ in range(args.pairs)]
            candidates = [weights] + [mutate(weights, rng) for _ in range(args.population - 1)]
            trials = list(pool.map(
                lambda w: evaluate(w, seeds, args.ticks),
                candidates,
            ))
            best = trials[0]
            for candidate in trials[1:]:
                if compare_trials(best, candidate)[0] == "better":
                    best = candidate
            simulated_ticks = sum(result["ticks"] for trial in trials for result in trial.results)
            # Em 1× o jogo executa um tick por segundo.
            speed_x = round(simulated_ticks / (time.monotonic() - epoch_start), 1)
            weights = best.weights
            m = best.metrics()
            total += len(candidates) * m["matches"]
            elapsed = round(time.monotonic() - start, 2)
            if args.json_events:
                emit("epoch", epoch=epoch, total=total, elapsed=elapsed, speed_x=speed_x,
                     metrics=m, strategy={"weights": best.weights, "matches": best.results},
                     candidates=describe_candidates(trials, best))
            else:
                print(
                    f"Época {epoch}/{args.epochs} | {total} partidas acumuladas | "
                    f"melhor: {m['wins']}V {m['draws']}E {m['losses']}D | "
                    f"saldo médio {m['mean_vp_margin']:+g} PV | {elapsed:.1f}s | {speed_x:g}×",
                    flush=True,
                )

    seeds = [rng.getrandbits(63) for _ in range(args.pairs)]
    trial = evaluate(weights, seeds, args.validation_ticks)
    starting_trial = trial
    if initial_weights != weights:
        starting_trial = evaluate(initial_weights, seeds, args.validation_ticks)
        total += len(starting_trial.results)
    comparison = compare_validation(starting_trial, trial)
    validation = trial.metrics()
    profile = {"version": 1, "name": name, "weights": weights, "validation": validation}
    total += validation["matches"]
    accepted = sum(r["accepted"] for r in trial.results)
    rejected = sum(r["rejected"] for r in trial.results)
    if args.json_events:
        emit("done", profile=profile, specialist_side=args.specialist_side, total=total, accepted=accepted, rejected=rejected,
             strategy={"weights": trial.weights, "matches": trial.results}, comparison=comparison,
             elapsed=round(time.monotonic() - start, 2))
    else:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(profile, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"Validação ({total} partidas no total): {json.dumps(validation, ensure_ascii=False)}")
        print(f"Ordens na validação: {accepted} aceitas, {rejected} recusadas")
        verdict_labels = {"better": "melhor", "equal": "igual", "worse": "pior"}
        print(f"Perfil final vs inicial: {verdict_labels[comparison['verdict']]} neste teste.")
        print(f"Perfil: {args.output.resolve()}")



def positive(value):
    number = int(value)
    if number < 1:
        raise argparse.ArgumentTypeError("Use um inteiro maior que zero.")
    return number


def validate_source(profile):
    if profile is None:
        return None
    if not isinstance(profile, dict) or profile.get("version") != 1:
        raise ValueError("O formato do perfil precisa ser v1.")
    name = profile.get("name")
    weights = profile.get("weights")
    if not isinstance(name, str) or not name.strip() or len(name) > 80 or not name.isprintable():
        raise ValueError("Nome do perfil inválido.")
    if not isinstance(weights, dict) or not INITIAL.keys() - FUEL_WEIGHTS - {"supply_cut_weight"} <= weights.keys() <= INITIAL.keys():
        raise ValueError("O perfil precisa conter todos os pesos esperados.")
    for key, value in weights.items():
        low, high = weight_bounds(key)
        if type(value) is not int or not low <= value <= high:
            raise ValueError(f"Peso fora do limite: {key}.")
    return {**profile, "weights": {**INITIAL, **weights}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--simulator", type=Path, required=True, help="Binário Cargo bot_sim")
    parser.add_argument("--output", type=Path, default=Path("boss-policy.json"))
    parser.add_argument("--name")
    parser.add_argument("--resume", type=Path, help="Perfil v1 que fornece os pesos iniciais")
    parser.add_argument("--epochs", type=positive, default=4)
    parser.add_argument("--population", type=positive, default=4)
    parser.add_argument("--pairs", type=positive, default=2, help="Pares Brasil/Argentina por avaliação")
    parser.add_argument("--ticks", type=positive, default=10000)
    parser.add_argument("--validation-ticks", type=positive, default=20000)
    parser.add_argument("--workers", type=positive, default=2)
    parser.add_argument("--seed", type=int)
    parser.add_argument("--specialist-side", choices=(0, 1), type=int, help="0 Brasil, 1 Argentina")
    parser.add_argument("--json-events", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    args.simulator = args.simulator.resolve()
    if not args.simulator.is_file():
        parser.error("Binário não encontrado. Compile bot_sim antes de rodar.")
    if args.name is not None and (not args.name.strip() or len(args.name) > 80 or not args.name.isprintable()):
        parser.error("Informe um nome com 1 a 80 caracteres sem caracteres de controle.")
    try:
        raw = sys.stdin.readline() if args.json_events else args.resume.read_text(encoding="utf-8-sig") if args.resume else "null"
        source = validate_source(json.loads(raw))
    except (OSError, ValueError) as error:
        parser.error(str(error))
    if args.specialist_side is not None and source is None:
        parser.error("Escolha um perfil base para especializar.")
    cancel = threading.Event()
    if args.json_events:
        threading.Thread(target=stop_on_input, args=(cancel,), daemon=True).start()
    try:
        train(args, cancel, source)
    except TrainingCancelled:
        if args.json_events:
            emit("cancelled")
        else:
            raise


if __name__ == "__main__":
    main()

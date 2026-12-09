const TROOP_SCALE_FACTORS = Object.freeze([0.70, 0.85, 1, 1.20, 1.45, 1.70, 1.95, 2.20, 2.45, 2.70]);

function troopScaleFactor(level) {
  return TROOP_SCALE_FACTORS[Number(level) - 1] ?? 1;
}

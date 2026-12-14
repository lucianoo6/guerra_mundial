(() => {
  const text = {
    pt: {
      comparisonTitle: 'Perfil inicial × final', metric: 'Métrica', initialProfile: 'Perfil inicial', finalProfile: 'Perfil final',
      verdicts: { better: 'O perfil final foi melhor neste teste.', equal: 'Os dois perfis tiveram o mesmo desempenho neste teste.',
        worse: 'O perfil final foi pior neste teste.' },
      equalWeights: 'Os pesos não mudaram durante o treino.',
      comparable: 'Mesmos lados, sementes e limite de ticks, contra o mesmo adversário. Vitórias declaradas têm prioridade no comparativo.',
      declaredWins: 'Vitórias declaradas', declaredLosses: 'Derrotas declaradas', pointsWins: 'Primeiro no placar no limite de ticks',
      averageMargin: 'Saldo médio de PV',
      candidates: 'Candidatos testados', incumbent: 'Perfil de entrada da época', candidate: 'Candidato',
      selectedCandidate: 'Selecionado', sameCandidate: 'Nenhum peso mudou',
      candidateComparison: { better: 'Melhor que o perfil de entrada', equal: 'Empatou com o perfil de entrada', worse: 'Pior que o perfil de entrada' },
      candidateTieRule: 'A ordem é vitórias declaradas, margem de PV, tempo nas vitórias em comum e saldo de HP. Em empate completo, prevalece o perfil testado primeiro.',
      rankingCriteria: { declared_wins: 'Vitórias declaradas', vp: 'Margem de PV', time: 'Tempo de vitória', hp: 'Saldo de HP restante' },
      reconTargets: 'Locais de reconhecimento', supplyLosses: 'Inimigos que perderam suprimento após conquista', strategyEpoch: 'Estratégia da época', strategyFinal: 'Estratégia na validação',
      weights: 'Pesos do perfil', produced: 'Tropas que ficaram prontas', orders: 'Ordens aceitas',
      refusals: 'Ordens recusadas', targets: 'Províncias atacadas', remaining: 'Tropas restantes (chefe × adversário)',
      match: 'Partida', brazil: 'Brasil', argentina: 'Argentina', win: 'Vitória', draw: 'Empate', loss: 'Derrota',
      cutoff: 'Limite de ticks', normalEnd: 'Vitória declarada', tiedEnd: 'Empate declarado',
      simulatedMatch: 'Tempo dentro do jogo', meanWinTime: 'Tempo médio para vencer',
      noDeclaredWins: 'Nenhuma vitória declarada',
      endReason: 'Como terminaram', elapsedMatch: 'Tempo real da simulação', ticksMatch: 'Ticks simulados', noneUsed: 'Nenhuma',
      aviationDamage: 'Aviação · HP inimigo retirado', aviationLoss: 'Aviação · HP perdido',
      aviationFuel: 'Aviação · QAV líquido (L)', aviationIntel: 'Aviação · Inimigos identificados',
      weightNames: { ground_reserve_pct: 'Reserva terrestre (%)', aviation_reserve_pct: 'Reserva de QAV (%)', refine_revenue_pct: 'Prioridade de receita do refino (%)', open_vp: 'PV sem defesa', enemy_bonus: 'Preferência por território inimigo',
        neutral_bonus: 'Preferência por território neutro', defended_vp: 'PV com defesa',
        min_attack_ratio_pct: 'Força mínima para atacar (%)', distance_penalty: 'Penalidade por distância', supply_cut_weight: 'Prioridade para cortar suprimento' },
      orderNames: { produce: 'Produzir', patrol: 'Patrulhar', recon: 'Reconhecer', ferry: 'Transferir aeronave', attack: 'Atacar', move: 'Mover', merge: 'Agrupar', fortify: 'Fortificar',
        retreat: 'Recuar', build: 'Construir', research: 'Pesquisar', refine: 'Ajustar refino', other: 'Outras' },
      reasonNames: { NotEnoughResources: 'Recursos insuficientes', NoPath: 'Sem rota',
        InvalidTarget: 'Alvo inválido', BuildingRequired: 'Construção exigida', TechRequired: 'Pesquisa exigida',
        NotYourProvince: 'Província não controlada', OutOfRange: 'Fora de alcance' },
      source: 'Perfil inicial', fresh: 'Começar com pesos padrão', selected: 'Perfil selecionado',
      last: 'Último treino concluído', resume: 'Continuar treino deste perfil',
      help: {
        source: 'Escolha os pesos padrão, o JSON selecionado acima ou os pesos do último treino concluído.',
        epochs: 'Quantas rodadas de seleção rodar. Ao fim de cada época, o melhor perfil segue para a próxima.',
        population: 'Quantos perfis concorrem em cada época, incluindo o perfil atual. Mais perfis aumentam o tempo de treino.',
        pairs: 'Cada par tem uma partida com o Brasil e outra com a Argentina. Mais pares aumentam a amostra.',
        ticks: 'Limite de passos do jogo por partida de treino. Se ninguém vencer até o limite, o placar de PV decide o resultado.',
        validation_ticks: 'Limite por partida da avaliação final. A validação usa sementes separadas e pode simular partidas mais longas.',
      },
      trainTitle: 'Treinar bot', trainEpochs: 'Épocas', population: 'Perfis por época',
      pairs: 'Pares de partidas por perfil', ticks: 'Limite por partida de treino (ticks)', validationTicks: 'Limite por partida de teste final (ticks)',
      trainDuration: 'Por partida de cada época', validationDuration: 'Por partida após a última época',
      trainStart: 'Iniciar treino', trainCancel: 'Cancelar', trainUse: 'Selecionar perfil treinado',
      trainDownload: 'Baixar JSON', trainCaption: 'Melhor perfil de cada época',
      columns: ['Época', 'Partidas acumuladas', 'Vitórias', 'Empates', 'Derrotas', 'Saldo médio de PV', 'Tempo real acumulado', 'Velocidade'],
      speedHint: 'Ticks simulados por segundo real na época, em relação ao modo 1×.',
      training: 'Treinando', cancelling: 'Cancelando treino…', cancelled: 'Treino cancelado.',
      completed: 'Treino concluído.', failed: 'Treino interrompido.',
      chosen: 'Perfil selecionado. Escolha o cenário e o país acima e clique em Ativar chefe.',
      validation: 'Validação', matches: 'partidas no total', accepted: 'ordens aceitas', rejected: 'ordens recusadas',

      title: 'Bot chefe', hint: 'O país escolhido usa o perfil nas próximas partidas.',
      scenario: 'Cenário', country: 'País', file: 'Perfil treinado',
      save: 'Ativar chefe', disable: 'Desativar chefe', missing: 'Escolha um perfil JSON.',
      invalid: 'Use um perfil JSON exportado pelo treinador.',
      loading: 'Carregando cenário e perfil…', saved: 'Chefe ativado para partidas novas.',
      disabled: 'Chefe desativado para partidas novas.', none: 'Nenhum chefe ativo.',
      worldwide: 'Mundo Completo', regional: 'Teatro Sul-Americano',
      wins: 'vitórias', draws: 'empates', losses: 'derrotas', margin: 'saldo médio de PV',
    },
    en: {
      comparisonTitle: 'Starting vs final profile', metric: 'Metric', initialProfile: 'Starting profile', finalProfile: 'Final profile',
      verdicts: { better: 'The final profile performed better in this test.', equal: 'Both profiles performed equally in this test.',
        worse: 'The final profile performed worse in this test.' },
      equalWeights: 'The weights did not change during training.',
      comparable: 'Same sides, seeds and tick cap, against the same opponent. Declared victories take priority in the comparison.',
      declaredWins: 'Declared wins', declaredLosses: 'Declared losses', pointsWins: 'Ahead on points at tick limit',
      averageMargin: 'Mean VP margin',
      candidates: 'Candidates tested', incumbent: 'Epoch starting profile', candidate: 'Candidate',
      selectedCandidate: 'Selected', sameCandidate: 'No weight changed',
      candidateComparison: { better: 'Better than the starting profile', equal: 'Tied with the starting profile', worse: 'Worse than the starting profile' },
      candidateTieRule: 'Ranking uses declared wins, VP margin, time in shared wins, and net remaining HP. A complete tie favors the first profile tested.',
      rankingCriteria: { declared_wins: 'Declared wins', vp: 'VP margin', time: 'Time to win', hp: 'Net remaining HP' },
      reconTargets: 'Recon locations', supplyLosses: 'Enemies losing supply after capture', strategyEpoch: 'Epoch strategy', strategyFinal: 'Validation strategy',
      weights: 'Profile weights', produced: 'Units completed', orders: 'Accepted orders',
      refusals: 'Rejected orders', targets: 'Provinces attacked', remaining: 'Units remaining (boss vs opponent)',
      match: 'Match', brazil: 'Brazil', argentina: 'Argentina', win: 'Win', draw: 'Draw', loss: 'Loss',
      cutoff: 'Tick limit', normalEnd: 'Declared victory', tiedEnd: 'Declared draw',
      simulatedMatch: 'In-game time', meanWinTime: 'Average time to win',
      noDeclaredWins: 'No declared wins',
      endReason: 'End conditions', elapsedMatch: 'Real simulation time', ticksMatch: 'Simulated ticks', noneUsed: 'None',
      aviationDamage: 'Aviation · Enemy HP removed', aviationLoss: 'Aviation · HP lost',
      aviationFuel: 'Aviation · Net jet fuel (L)', aviationIntel: 'Aviation · Enemies identified',
      weightNames: { ground_reserve_pct: 'Ground reserve (%)', aviation_reserve_pct: 'Jet fuel reserve (%)', refine_revenue_pct: 'Refining revenue priority (%)', open_vp: 'Undefended VP', enemy_bonus: 'Enemy territory preference',
        neutral_bonus: 'Neutral territory preference', defended_vp: 'Defended VP',
        min_attack_ratio_pct: 'Minimum attack strength (%)', distance_penalty: 'Distance penalty', supply_cut_weight: 'Supply cut priority' },
      orderNames: { produce: 'Produce', patrol: 'Patrol', recon: 'Recon', ferry: 'Ferry aircraft', attack: 'Attack', move: 'Move', merge: 'Group', fortify: 'Fortify',
        retreat: 'Retreat', build: 'Build', research: 'Research', refine: 'Adjust refining', other: 'Other' },
      reasonNames: { NotEnoughResources: 'Insufficient resources', NoPath: 'No route',
        InvalidTarget: 'Invalid target', BuildingRequired: 'Building required', TechRequired: 'Research required',
        NotYourProvince: 'Province not controlled', OutOfRange: 'Out of range' },
      source: 'Starting profile', fresh: 'Start with default weights', selected: 'Selected profile',
      last: 'Latest completed training', resume: 'Continue training this profile',
      help: {
        source: 'Choose default weights, the JSON selected above, or the weights from the latest completed training.',
        epochs: 'Number of selection rounds. The best profile from each epoch advances to the next.',
        population: 'Number of competing profiles per epoch, including the current profile. More profiles increase runtime.',
        pairs: 'Each pair runs one match as Brazil and one as Argentina. More pairs increase the sample size.',
        ticks: 'Maximum game steps per training match. If there is no winner at the limit, victory points determine the result.',
        validation_ticks: 'Maximum steps per validation match. Final evaluation uses separate seeds and can run longer matches.',
      },
      trainTitle: 'Train bot', trainEpochs: 'Epochs', population: 'Profiles per epoch',
      pairs: 'Match pairs per profile', ticks: 'Training match limit (ticks)', validationTicks: 'Final test match limit (ticks)',
      trainDuration: 'Per match in each epoch', validationDuration: 'Per match after the final epoch',
      trainStart: 'Start training', trainCancel: 'Cancel', trainUse: 'Select trained profile',
      trainDownload: 'Download JSON', trainCaption: 'Best profile per epoch',
      columns: ['Epoch', 'Total matches', 'Wins', 'Draws', 'Losses', 'Mean VP margin', 'Real elapsed time', 'Speed'],
      speedHint: 'Simulated ticks per real second during the epoch, relative to 1×.',
      training: 'Training', cancelling: 'Cancelling…', cancelled: 'Training cancelled.',
      completed: 'Training finished.', failed: 'Training stopped.',
      chosen: 'Profile selected. Choose a scenario and country above, then enable the boss.',
      validation: 'Validation', matches: 'total matches', accepted: 'accepted orders', rejected: 'rejected orders',

      title: 'Boss bot', hint: 'The selected country uses this profile in new matches.',
      scenario: 'Scenario', country: 'Country', file: 'Trained profile',
      save: 'Enable boss', disable: 'Disable boss', missing: 'Choose a JSON profile.',
      invalid: 'Use a JSON profile exported by the trainer.',
      loading: 'Loading scenarios and profile…', saved: 'Boss enabled for new matches.',
      disabled: 'Boss disabled for new matches.', none: 'No active boss.',
      worldwide: 'Full World', regional: 'South American Theater',
      wins: 'wins', draws: 'draws', losses: 'losses', margin: 'mean VP margin',
    },
  }[document.documentElement.lang.startsWith('en') ? 'en' : 'pt'];
  const get = id => document.getElementById(id);
  const scenario = get('bossScenario');
  const country = get('bossCountry');
  const file = get('bossFile');
  const metrics = get('bossMetrics');
  const save = get('bossSave');
  const disable = get('bossDisable');
  const feedback = get('bossStatus');
  const scenarioNames = { world_50: text.worldwide, south_america: text.regional };
  let countries = [];
  let active = null;
  let profile = null;
  let busy = false;
  let loadingFile = false;
  let loaded = false;

  const labels = {
    botsTitle: 'title', botsHint: 'hint', bossScenarioLabel: 'scenario',
    bossCountryLabel: 'country', bossFileLabel: 'file', bossSave: 'save', bossDisable: 'disable',
  };
  for (const [id, label] of Object.entries(labels)) get(id).textContent = text[label];

  function refreshCountries() {
    const display = new Intl.DisplayNames([document.documentElement.lang], { type: 'region' });
    const rows = countries.filter(row => row.scenario === scenario.value);
    country.replaceChildren(...rows.map(row => {
      const code = row.country;
      const alpha2 = typeof ISO3_TO_ISO2 === 'undefined' ? null : ISO3_TO_ISO2[code];
      const name = alpha2 ? display.of(alpha2.toUpperCase()) : row.name;
      return new Option(name + ' · ' + code, code);
    }));
  }

  function render() {
    const validation = profile?.validation;
    const activeLabel = active
      ? (scenarioNames[active.scenario] || active.scenario) + ' · ' + active.country + ' · ' + active.profile.name
      : text.none;
    const details = validation
      ? [profile.name, validation.wins + ' ' + text.wins, validation.draws + ' ' + text.draws,
        validation.losses + ' ' + text.losses, text.margin + ' ' + validation.mean_vp_margin].join(' · ')
      : text.missing;
    metrics.textContent = activeLabel + ' / ' + details;
    save.disabled = busy || loadingFile || !profile || !country.value;
    disable.disabled = busy || !active;
    renderTrainingSource();
  }

  async function request(options, suffix = '') {
    const response = await fetch('/api/admin/bots' + suffix, options);
    const body = await response.json().catch(() => null);
    if (!response.ok) throw new Error(body?.error || 'HTTP ' + response.status);
    return body;
  }

  async function load() {
    if (loaded || busy) return;
    busy = true;
    feedback.textContent = text.loading;
    render();
    try {
      const data = await request();
      countries = data.countries;
      active = data.binding;
      profile = active?.profile;
      scenario.replaceChildren(...[...new Set(countries.map(row => row.scenario))]
        .map(key => new Option(scenarioNames[key] || key, key)));
      if (active) scenario.value = active.scenario;
      refreshCountries();
      if (active) country.value = active.country;
      feedback.textContent = '';
      loaded = true;
    } catch (error) {
      feedback.textContent = error.message;
    } finally {
      busy = false;
      render();
    }
  }

  async function update(binding) {
    if (busy) return;
    busy = true;
    render();
    try {
      active = await request({
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ binding }),
      });
      profile = active?.profile;
      file.value = '';
      recordAdminSave(text.title);
      feedback.textContent = binding ? text.saved : text.disabled;
    } catch (error) {
      feedback.textContent = error.message;
    } finally {
      busy = false;
      render();
    }
  }

  file.addEventListener('change', async () => {
    const selected = file.files[0];
    loadingFile = true;
    render();
    try {
      if (!selected || selected.size > 30 * 1024) throw new Error(text.invalid);
      const content = JSON.parse(await selected.text());
      if (selected !== file.files[0]) return;
      if (content.version !== 1 || !content.weights || !content.validation) throw new Error(text.invalid);
      profile = content;
      feedback.textContent = '';
    } catch {
      if (selected !== file.files[0]) return;
      profile = null;
      feedback.textContent = text.invalid;
    } finally {
      if (selected === file.files[0]) {
        loadingFile = false;
        render();
      }
    }
  });

  scenario.addEventListener('change', () => { refreshCountries(); render(); });
  country.addEventListener('change', render);
  get('bossForm').addEventListener('submit', event => {
    event.preventDefault();
    if (!save.disabled) update({ scenario: scenario.value, country: country.value, profile });
  });
  disable.addEventListener('click', () => update(null));
  const duelText = document.documentElement.lang.startsWith('en') ? {
    title: 'Boss vs Boss', hint: 'Choose two exported profiles. They play twice with the same seed and swap countries.',
    first: 'Profile A (JSON)', second: 'Profile B (JSON)', limit: 'Match limit (ticks)',
    start: 'Start duel', running: 'Duel running…', completed: 'Duel completed.',
    failed: 'The duel could not finish.', invalid: 'Choose two valid JSON profiles.',
    columns: ['Match', 'Profile A', 'Profile B', 'Result', 'End', 'Simulated time', 'Remaining HP margin (A − B)'],
    countries: ['Brazil', 'Argentina'], declared: 'Declared by game', tickLimit: 'Tick limit · score',
    verdict: 'Duel verdict', draw: 'Draw', wins: 'wins', points: 'total VP',
  } : {
    title: 'Chefe × Chefe', hint: 'Escolha dois perfis exportados. São duas partidas com a mesma semente e troca de países.',
    first: 'Perfil A (JSON)', second: 'Perfil B (JSON)', limit: 'Limite por partida (ticks)',
    start: 'Iniciar duelo', running: 'Duelo em andamento…', completed: 'Duelo concluído.',
    failed: 'O duelo não pôde ser concluído.', invalid: 'Escolha dois perfis JSON válidos.',
    columns: ['Partida', 'Perfil A', 'Perfil B', 'Resultado', 'Término', 'Tempo simulado', 'Saldo de HP restante (A − B)'],
    countries: ['Brasil', 'Argentina'], declared: 'Declarado pelo jogo', tickLimit: 'Limite de ticks · placar',
    verdict: 'Resultado do duelo', draw: 'Empate', wins: 'vitórias', points: 'PV no total',
  };

  for (const [id, key] of Object.entries({
    duelTitle: 'title', duelHint: 'hint', duelFirstLabel: 'first', duelSecondLabel: 'second',
    duelLimitLabel: 'limit', duelStart: 'start',
  })) get(id).textContent = duelText[key];

  let duelPending = false;
  let duelTimer = null;

  function duelCell(tag, value) {
    const cell = document.createElement(tag);
    cell.textContent = value;
    return cell;
  }

  function renderDuelResults(report) {
    const games = report.matches;
    const labels = report.names.map((name, i) => ['A', 'B'][i] + ' · ' + name);
    const describe = (label, wins, vp) => label + ' · ' + wins + ' ' + duelText.wins + ' · ' + vp + ' ' + duelText.points;
    get('duelSummary').textContent = [
      describe(labels[0], games.filter(game => game.outcome > 0).length,
        games.reduce((total, game) => total + game.victory_points, 0)),
      describe(labels[1], games.filter(game => game.outcome < 0).length,
        games.reduce((total, game) => total + game.opponent_victory_points, 0)),
    ].join(' | ');
    const decision = report.decision;
    get('duelSummary').textContent += ' · ' + duelText.verdict + ' — ' + (decision
      ? labels[decision.winner] + ' (' + text.rankingCriteria[decision.criterion] + ')'
      : duelText.draw);
    get('duelColumns').replaceChildren(...duelText.columns.map(title => duelCell('th', title)));
    get('duelRows').replaceChildren(...games.map((game, index) => {
      const row = document.createElement('tr');
      row.append(...[
        index + 1,
        duelText.countries[game.side] + ' · ' + game.victory_points,
        duelText.countries[1 - game.side] + ' · ' + game.opponent_victory_points,
        game.outcome === 0 ? duelText.draw : labels[game.outcome > 0 ? 0 : 1],
        game.finished ? duelText.declared : duelText.tickLimit,
        simulatedTime(game.ticks),
        game.hp_margin.toLocaleString(document.documentElement.lang),
      ].map(value => duelCell('td', value)));
      return row;
    }));
    get('duelResults').hidden = false;
  }

  async function duelRequest(options) {
    if (duelPending) return;
    clearTimeout(duelTimer);
    duelPending = true;
    get('duelStart').disabled = true;
    let running = false;
    try {
      const report = await request(options, '/duel');
      running = report?.status === 'running';
      get('duelResults').hidden = report?.status !== 'completed';
      if (report?.status === 'completed') renderDuelResults(report);
      get('duelStatus').textContent = running ? duelText.running : report?.status === 'completed'
        ? duelText.completed : report?.message || (report?.status === 'failed' ? duelText.failed : '');
    } catch (error) {
      get('duelStatus').textContent = error.message;
    } finally {
      duelPending = false;
      get('duelStart').disabled = running;
      if (running) duelTimer = setTimeout(() => duelRequest(), 1500);
    }
  }

  get('duelForm').addEventListener('submit', async event => {
    event.preventDefault();
    if (duelPending || get('duelStart').disabled) return;
    get('duelStart').disabled = true;
    let profiles;
    try {
      profiles = await Promise.all(['duelFirst', 'duelSecond'].map(async id => {
        const file = get(id).files[0];
        if (!file || file.size > 16 * 1024) throw new Error();
        return JSON.parse(await file.text());
      }));
    } catch {
      get('duelStatus').textContent = duelText.invalid;
      get('duelStart').disabled = false;
      return;
    }
    await duelRequest({ method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ profiles, ticks: Number(get('duelLimit').value) }) });
  });

  const trainForm = get('trainingForm');
  const trainingSource = get('trainingSource');
  const trainingMode = get('trainingMode');
  const specialistText = document.documentElement.lang.startsWith('en') ? {
    label: 'Training mode', general: 'General · both countries', brazil: 'Specialist · Brazil',
    argentina: 'Specialist · Argentina', needBase: 'Import a base profile above to start.',
    hint: 'The selected profile plays the chosen country against the base profile. Validation uses new seeds.',
    seeds: 'Seeds per profile', seedHint: 'One match per seed on the selected country.', start: 'Train specialist',
  } : {
    label: 'Tipo de treino', general: 'Geral · dois países', brazil: 'Especialista · Brasil',
    argentina: 'Especialista · Argentina', needBase: 'Importe um perfil base acima para começar.',
    hint: 'O candidato joga pelo país escolhido contra o perfil base. A validação usa sementes novas.',
    seeds: 'Sementes por perfil', seedHint: 'Uma partida por semente no país escolhido.', start: 'Treinar especialista',
  };
  get('trainingModeLabel').textContent = specialistText.label;
  trainingMode.options[0].textContent = specialistText.general;
  trainingMode.options[1].textContent = specialistText.brazil;
  trainingMode.options[2].textContent = specialistText.argentina;
  const trainStart = get('trainingStart');
  const trainCancel = get('trainingCancel');
  const trainStatus = get('trainingStatus');
  const progress = get('trainingProgress');
  let report = null;
  let trainingTimer = null;
  let trainingBusy = false;
  const trainingLabels = {
    trainingTitle: 'trainTitle', trainingSourceLabel: 'source', trainingEpochsLabel: 'trainEpochs',
    trainingPopulationLabel: 'population', trainingPairsLabel: 'pairs',
    trainingTicksLabel: 'ticks', trainingValidationTicksLabel: 'validationTicks',
    trainingStart: 'trainStart', trainingCancel: 'trainCancel', trainingUse: 'trainUse',
    trainingDownload: 'trainDownload', trainingCaption: 'trainCaption',
  };
  for (const [id, label] of Object.entries(trainingLabels)) get(id).textContent = text[label];
  for (const label of text.columns) {
    const cell = document.createElement('th');
    cell.scope = 'col';
    cell.textContent = label;
    if (label === text.columns.at(-1)) cell.title = text.speedHint;
    get('trainingColumns').append(cell);
  }

  for (const field of trainForm.querySelectorAll('input, select')) {
    if (field === trainingMode) continue;
    const key = field.name || 'source';
    const label = field.closest('label');
    const hint = document.createElement('small');
    hint.id = 'training-tip-' + key;
    hint.className = 'training-tip';
    hint.setAttribute('role', 'tooltip');
    hint.textContent = text.help[key];
    label.classList.add('training-field');
    label.append(hint);
    field.setAttribute('aria-describedby', hint.id);
    if (key === 'ticks' || key === 'validation_ticks') {
      const preview = document.createElement('small');
      preview.id = 'training-duration-' + key;
      preview.className = 'training-duration';
      label.append(preview);
      field.setAttribute('aria-describedby', hint.id + ' ' + preview.id);
      const phase = key === 'ticks' ? text.trainDuration : text.validationDuration;
      const update = () => {
        const ticks = field.valueAsNumber;
        const duration = Number.isFinite(ticks) && ticks > 0 ? simulatedTime(ticks) : '–';
        preview.textContent = phase + ' · ' + duration;
      };
      field.addEventListener('input', update);
      update();
    }
  }

  function renderTrainingSource() {
    const previous = trainingSource.value;
    const specialized = trainingMode.value !== '';
    const sources = specialized ? [] : [new Option(text.fresh, 'fresh')];
    if (profile) sources.push(new Option(text.selected + ' · ' + profile.name, 'selected'));
    if (report?.result) sources.push(new Option(text.last + ' · ' + report.result.profile.name, 'last'));
    trainingSource.replaceChildren(...sources);
    trainingSource.value = sources.some(option => option.value === previous) ? previous : sources[0]?.value ?? '';
    get('trainingModeHint').textContent = specialized
      ? (sources.length ? specialistText.hint : specialistText.needBase) : '';
    get('trainingPairsLabel').textContent = specialized ? specialistText.seeds : text.pairs;
    get('training-tip-pairs').textContent = specialized ? specialistText.seedHint : text.help.pairs;
    trainStart.textContent = specialized ? specialistText.start
      : trainingSource.value === 'fresh' ? text.trainStart : text.resume;
    trainStart.disabled = trainingBusy || ['running', 'cancelling'].includes(report?.status)
      || (specialized && !trainingSource.value);
  }

  function appendStatistic(container, label, content) {
    const line = document.createElement('p');
    const heading = document.createElement('strong');
    heading.textContent = label + ' ';
    line.append(heading, content);
    container.append(line);
  }

  function formatCounts(counts, label = key => key) {
    return Object.entries(counts || {})
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
      .map(([key, value]) => label(key) + ' ×' + value)
      .join(' · ') || text.noneUsed;
  }

  function createDetails(key, label, open) {
    const details = document.createElement('details');
    details.dataset.detail = key;
    details.open = open.has(key);
    const summary = document.createElement('summary');
    summary.textContent = label;
    details.append(summary);
    return details;
  }

  function simulatedTime(ticks) {
    const seconds = Math.round(ticks);
    return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
      .map(value => String(value).padStart(2, '0')).join(':');
  }

  function meanWinDuration(matches) {
    const wins = matches.filter(match => match.finished && match.outcome === 1);
    return wins.length
      ? simulatedTime(wins.reduce((sum, match) => sum + match.ticks, 0) / wins.length)
      : text.noDeclaredWins;
  }

  function endReason(match) {
    if (!match.finished) return text.cutoff;
    return match.outcome === 0 ? text.tiedEnd : text.normalEnd;
  }

  function matchDetails(match, index, epochKey, open) {
    const outcome = match.outcome > 0 ? text.win : match.outcome < 0 ? text.loss : text.draw;
    const name = [text.match + ' ' + (index + 1), match.side === 0 ? text.brazil : text.argentina,
      outcome, match.vp_margin + ' PV', endReason(match)].join(' · ');
    const details = createDetails(epochKey + ':' + index, name, open);
    const strategy = match.strategy;
    appendStatistic(details, text.ticksMatch, String(match.ticks));
    appendStatistic(details, text.simulatedMatch, simulatedTime(match.ticks));
    if (Number.isFinite(match.elapsed_real_ms)) {
      appendStatistic(details, text.elapsedMatch,
        simulatedTime(match.elapsed_real_ms / 1000));
    }
    const orderName = key => text.orderNames[key] || key;
    const rejectionName = key => {
      const [order, reason] = key.split(':');
      return orderName(order) + ' — ' + (text.reasonNames[reason] || reason);
    };
    appendStatistic(details, text.produced, formatCounts(strategy.produced));
    appendStatistic(details, text.orders, formatCounts(strategy.orders, orderName));
    appendStatistic(details, text.refusals, formatCounts(strategy.rejections, rejectionName));
    appendStatistic(details, text.targets, formatCounts(strategy.targets));
    if (strategy.recon_targets) appendStatistic(details, text.reconTargets, formatCounts(strategy.recon_targets));
    if (Number.isFinite(strategy.enemy_units_losing_supply_after_capture)) {
      appendStatistic(details, text.supplyLosses, String(strategy.enemy_units_losing_supply_after_capture));
    }
    if (strategy.aviation) {
      const air = strategy.aviation;
      appendStatistic(details, text.aviationDamage, String(air.enemy_hp_lost));
      appendStatistic(details, text.aviationLoss, String(air.own_hp_lost));
      appendStatistic(details, text.aviationFuel, String(air.fuel_reserved_liters - air.fuel_refunded_liters));
      appendStatistic(details, text.aviationIntel, String(air.identified_units));
    }
    appendStatistic(details, text.remaining, match.units_left + ' × ' + match.opponent_units_left);
    return details;
  }

  function renderCandidates(candidates, epochKey, open) {
    const list = createDetails(epochKey + ':candidates', text.candidates + ' · ' + candidates.length, open);
    const note = document.createElement('p');
    note.textContent = text.candidateTieRule;
    list.append(note);
    for (const candidate of candidates) {
      const label = candidate.index ? text.candidate + ' ' + candidate.index : text.incumbent;
      const m = candidate.metrics;
      const overview = [label, m.wins + ' ' + text.wins, m.draws + ' ' + text.draws,
        m.losses + ' ' + text.losses, text.margin + ' ' + m.mean_vp_margin];
      if (candidate.index) overview.push(text.candidateComparison[candidate.comparison]);
      if (candidate.criterion) overview.push(text.rankingCriteria[candidate.criterion]);
      if (candidate.selected) overview.push(text.selectedCandidate);
      const entry = createDetails(epochKey + ':candidate:' + candidate.index, overview.join(' · '), open);
      const changes = Object.entries(candidate.changes).map(([key, [from, to]]) =>
        (text.weightNames[key] || key) + ' ' + from + ' → ' + to);
      appendStatistic(entry, text.weights, changes.join(' · ') || text.sameCandidate);
      for (const match of candidate.matches) {
        const outcome = match.outcome > 0 ? text.win : match.outcome < 0 ? text.loss : text.draw;
        appendStatistic(entry, match.side === 0 ? text.brazil : text.argentina,
          [outcome, match.vp_margin + ' PV', endReason(match), simulatedTime(match.ticks)].join(' · '));
      }
      list.append(entry);
    }
    return list;
  }

  function renderStrategies(history, result) {
    const container = get('trainingStrategies');
    const open = new Set([...container.querySelectorAll('details[open]')].map(details => details.dataset.detail));
    const sections = history.map(epoch => [String(epoch.epoch), text.strategyEpoch + ' ' + epoch.epoch, epoch.strategy, epoch.candidates]);
    if (result?.strategy) sections.push(['validation', text.strategyFinal, result.strategy]);
    container.replaceChildren(...sections.filter(([, , strategy]) => strategy).map(([key, name, strategy, candidates]) => {
      const details = createDetails(key, name, open);
      const reasons = {};
      for (const match of strategy.matches) {
        const reason = endReason(match);
        reasons[reason] = (reasons[reason] || 0) + 1;
      }
      appendStatistic(details, text.endReason, formatCounts(reasons));
      appendStatistic(details, text.meanWinTime, meanWinDuration(strategy.matches));
      appendStatistic(details, text.weights, Object.entries(strategy.weights)
        .map(([weight, value]) => (text.weightNames[weight] || weight) + ' ' + value).join(' · '));
      if (candidates?.length) details.append(renderCandidates(candidates, key, open));
      details.append(...strategy.matches.map((match, index) => matchDetails(match, index, key, open)));
      return details;
    }));
  }

  function renderComparison(comparison) {
    const section = get('trainingComparison');
    section.hidden = !comparison;
    if (!comparison) return;
    get('trainingComparisonTitle').textContent = text.comparisonTitle;
    get('trainingVerdict').textContent = text.verdicts[comparison.verdict]
      + (comparison.criterion ? ' · ' + text.rankingCriteria[comparison.criterion] : '');
    get('trainingComparisonNote').textContent = comparison.same_weights
      ? text.equalWeights + ' ' + text.comparable : text.comparable;
    const headers = [text.metric, text.initialProfile, text.finalProfile].map(label => {
      const cell = document.createElement('th');
      cell.scope = 'col';
      cell.textContent = label;
      return cell;
    });
    get('trainingComparisonColumns').replaceChildren(...headers);
    const fields = [
      [text.declaredWins, summary => summary.declared_wins],
      [text.declaredLosses, summary => summary.declared_losses],
      [text.cutoff, summary => summary.tick_limits],
      [text.pointsWins, summary => summary.wins - summary.declared_wins],
      [text.averageMargin, summary => summary.mean_vp_margin.toLocaleString(document.documentElement.lang)],
      [text.meanWinTime, summary => summary.mean_win_ticks == null ? '–' : simulatedTime(summary.mean_win_ticks)],
      [text.rankingCriteria.hp, summary => summary.mean_hp_margin?.toLocaleString(document.documentElement.lang) ?? '–'],
    ];
    get('trainingComparisonRows').replaceChildren(...fields.map(([label, value]) => {
      const row = document.createElement('tr');
      const name = document.createElement('th');
      name.scope = 'row';
      name.textContent = label;
      row.append(name);
      for (const profile of [comparison.initial, comparison.final]) {
        const cell = document.createElement('td');
        cell.textContent = value(profile);
        row.append(cell);
      }
      return row;
    }));
  }

  function renderTraining() {
    const status = report?.status;
    const inProgress = status === 'running' || status === 'cancelling';
    const history = report?.history || [];
    renderTrainingSource();
    trainCancel.disabled = status !== 'running' || trainingBusy;
    for (const input of trainForm.querySelectorAll('input, select')) input.disabled = inProgress;
    progress.hidden = !report;
    progress.max = report?.epochs || 1;
    progress.value = history.length;
    trainStatus.textContent = status === 'running'
      ? text.training + ' · ' + history.length + '/' + report.epochs
      : report?.message || text[status] || '';
    get('trainingResults').hidden = !history.length;
    const rows = history.map(entry => {
      const row = document.createElement('tr');
      const m = entry.metrics;
      const speed = Number.isFinite(entry.speed_x)
        ? entry.speed_x.toLocaleString(document.documentElement.lang) + '×'
        : '–';
      for (const value of [entry.epoch, entry.total, m.wins, m.draws, m.losses, m.mean_vp_margin, simulatedTime(entry.elapsed), speed]) {
        const cell = document.createElement('td');
        cell.textContent = value;
        row.append(cell);
      }
      return row;
    });
    get('trainingRows').replaceChildren(...rows);
    const result = report?.result;
    renderStrategies(history, result);
    renderComparison(result?.comparison);
    get('trainingProfileActions').hidden = !result;
    const m = result?.profile.validation;
    get('trainingValidation').textContent = result
      ? [text.validation, result.total + ' ' + text.matches, m.wins + ' ' + text.wins,
        m.draws + ' ' + text.draws, m.losses + ' ' + text.losses,
        text.margin + ' ' + m.mean_vp_margin, result.accepted + ' ' + text.accepted,
        result.rejected + ' ' + text.rejected].join(' · ')
      : '';
  }

  async function trainingRequest(options) {
    if (trainingBusy) return;
    clearTimeout(trainingTimer);
    trainingBusy = true;
    let failure;
    renderTraining();
    try {
      if (options?.method === 'DELETE') await request(options, '/training');
      report = await request(options?.method === 'POST' ? options : undefined, '/training');
    } catch (error) {
      failure = error.message;
    } finally {
      trainingBusy = false;
      renderTraining();
      if (failure) trainStatus.textContent = failure;
      if (report?.status === 'running' || report?.status === 'cancelling') {
        trainingTimer = setTimeout(() => trainingRequest(), 1500);
      }
    }
  }

  trainForm.addEventListener('submit', event => {
    event.preventDefault();
    const settings = Object.fromEntries([...new FormData(trainForm)].map(([key, value]) => [key, Number(value)]));
    if (trainingSource.value === 'selected') settings.seed_profile = profile;
    if (trainingSource.value === 'last') settings.seed_profile = report?.result?.profile;
    if (trainingMode.value !== '') {
      if (!settings.seed_profile) return;
      settings.specialist_side = Number(trainingMode.value);
    }
    trainingRequest({ method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(settings) });
  });
  trainingSource.addEventListener('change', renderTrainingSource);
  trainingMode.addEventListener('change', renderTrainingSource);
  trainCancel.addEventListener('click', () => trainingRequest({ method: 'DELETE' }));
  get('trainingUse').addEventListener('click', () => {
    if (!report?.result) return;
    profile = report.result.profile;
    file.value = '';
    render();
    feedback.textContent = text.chosen;
    scenario.focus();
  });
  get('trainingDownload').addEventListener('click', () => {
    if (!report?.result) return;
    const url = URL.createObjectURL(new Blob([JSON.stringify(report.result.profile, null, 2)], { type: 'application/json' }));
    const link = document.createElement('a');
    link.href = url;
    const side = report.result.specialist_side;
    link.download = side === 0 ? 'boss-brasil.json' : side === 1 ? 'boss-argentina.json' : 'boss-policy.json';
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  });
  renderTrainingSource();
  document.querySelector('[data-section="botsPanel"]').addEventListener('click', () => {
    load();
    trainingRequest();
    duelRequest();
  });
})();

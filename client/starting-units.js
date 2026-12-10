(() => {
  const countrySelect = document.getElementById('lineupCountry');
  const countryMenu = document.getElementById('lineupCountryMenu');
  const form = document.getElementById('lineupForm');
  const rows = document.getElementById('lineupRows');
  const total = document.getElementById('lineupTotal');
  const status = document.getElementById('lineupStatus');
  const addButton = document.getElementById('lineupAdd');
  const saveButton = document.getElementById('lineupSave');
  const countries = new Map();
  const drafts = new Map();
  const categories = {
    Infantry: 'Infantaria', Mechanized: 'Mecanizada', Tank: 'Blindado',
    Artillery: 'Artilharia', AntiAir: 'Antiaérea', Aircraft: 'Aeronave', Navy: 'Embarcação',
  };
  const options = new Map();
  let selected = null;

  function showStatus(message, error = false) {
    status.textContent = message;
    status.className = `status ${error ? 'error' : 'success'}`;
  }

  function readRows() {
    return Array.from(rows.children, row => ({
      unit: row.querySelector('select').value,
      count: row.querySelector('input').valueAsNumber,
    }));
  }

  function refreshTotal() {
    const count = readRows().reduce((sum, row) => sum + (row.count || 0), 0);
    total.textContent = `${count} ${count === 1 ? 'unidade' : 'unidades'}`;
  }

  function unitRow(unit, count) {
    const row = document.createElement('div');
    row.className = 'lineup-row';
    const unitLabel = document.createElement('label');
    unitLabel.textContent = 'Unidade';
    const select = document.createElement('select');
    for (const [category, entries] of options) {
      const group = document.createElement('optgroup');
      group.label = category;
      for (const [value, name] of entries) group.append(new Option(name, value));
      select.append(group);
    }
    if (unit && !Array.from(select.options).some(option => option.value === unit)) {
      select.append(new Option(`Modelo ausente (${unit.slice(6)})`, unit));
    }
    select.value = unit;
    unitLabel.append(select);
    const countLabel = document.createElement('label');
    countLabel.textContent = 'Quantidade';
    const input = document.createElement('input');
    Object.assign(input, { type: 'number', min: '1', step: '1', required: true, value: String(count) });
    countLabel.append(input);
    const remove = document.createElement('button');
    Object.assign(remove, { type: 'button', className: 'edit-btn', textContent: 'Remover' });
    input.addEventListener('input', refreshTotal);
    remove.addEventListener('click', () => {
      row.remove();
      refreshTotal();
    });
    row.append(unitLabel, countLabel, remove);
    return row;
  }

  function groupUnits(country) {
    const counts = new Map();
    for (const unit of [
      ...country.starting_units.map(kind => `kind:${kind}`),
      ...country.starting_unit_models.map(id => `model:${id}`),
    ]) counts.set(unit, (counts.get(unit) || 0) + 1);
    return Array.from(counts, ([unit, count]) => ({ unit, count }));
  }

  function countryLabel(country) {
    const code = ISO3_TO_ISO2[country.iso3];
    const flag = document.createElement('span');
    flag.className = code ? `lineup-country-flag flag flag-${code}` : 'lineup-country-flag';
    flag.setAttribute('aria-hidden', 'true');
    return [flag, country.name];
  }

  function closeCountries() {
    countryMenu.hidden = true;
    countrySelect.setAttribute('aria-expanded', 'false');
  }

  function selectCountry(id) {
    if (selected) drafts.set(selected, readRows());
    selected = id;
    const country = countries.get(id);
    countrySelect.replaceChildren(...countryLabel(country));
    for (const option of countryMenu.children) {
      option.setAttribute('aria-current', String(option.dataset.country === id));
    }
    rows.replaceChildren(...(drafts.get(id) ?? groupUnits(country)).map(
      ({ unit, count }) => unitRow(unit, count || 1),
    ));
    refreshTotal();
    status.textContent = '';
  }

  function openCountries() {
    countryMenu.hidden = false;
    countrySelect.setAttribute('aria-expanded', 'true');
    countryMenu.querySelector('[aria-current="true"]')?.focus();
  }

  countrySelect.addEventListener('click', () => {
    if (countryMenu.hidden) openCountries();
    else closeCountries();
  });
  countrySelect.addEventListener('keydown', event => {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    openCountries();
  });
  countryMenu.addEventListener('click', event => {
    const option = event.target.closest('button[data-country]');
    if (!option) return;
    selectCountry(option.dataset.country);
    closeCountries();
    countrySelect.focus();
  });
  countryMenu.addEventListener('keydown', event => {
    const option = event.target.closest('button[data-country]');
    if (!option) return;
    const target = {
      ArrowDown: option.nextElementSibling,
      ArrowUp: option.previousElementSibling,
      Home: countryMenu.firstElementChild,
      End: countryMenu.lastElementChild,
    }[event.key];
    if (event.key === 'Escape') {
      event.preventDefault();
      closeCountries();
      countrySelect.focus();
    } else if (target) {
      event.preventDefault();
      target.focus();
    }
  });
  countrySelect.parentElement.addEventListener('focusout', event => {
    if (event.relatedTarget && !countrySelect.parentElement.contains(event.relatedTarget)) closeCountries();
  });
  document.addEventListener('pointerdown', event => {
    if (!countrySelect.parentElement.contains(event.target)) closeCountries();
  });

  addButton.addEventListener('click', () => {
    const row = unitRow('kind:Infantry', 1);
    rows.append(row);
    row.querySelector('select').focus();
    refreshTotal();
  });

  form.addEventListener('submit', async event => {
    event.preventDefault();
    const country = countries.get(selected);
    const update = { starting_units: [], starting_unit_models: [] };
    try {
      const units = readRows();
      const bytes = units.reduce((sum, { unit, count }) =>
        sum + count * (new TextEncoder().encode(unit).length + 3), 64);
      if (bytes > 64 * 1024) throw new Error('A lista é grande demais. Reduza as quantidades.');
      for (const { unit, count } of units) {
        const [type, id] = unit.split(/:(.*)/s);
        const target = type === 'kind' ? update.starting_units : update.starting_unit_models;
        for (let index = 0; index < count; index++) target.push(id);
      }
      countrySelect.disabled = true;
      saveButton.disabled = true;
      addButton.disabled = true;
      rows.inert = true;
      const reply = await fetch(`/api/admin/starting-units/${country.id}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(update),
      });
      if (!reply.ok) throw new Error((await reply.json()).error || `HTTP ${reply.status}`);
      Object.assign(country, update);
      drafts.delete(selected);
      showStatus(`${country.name} salvo. A configuração vale para partidas novas.`);
    } catch (error) {
      showStatus(error.message, true);
    } finally {
      rows.inert = false;
      countrySelect.disabled = false;
      saveButton.disabled = false;
      addButton.disabled = false;
    }
  });

  async function load() {
    try {
      const [countryReply, catalogReply] = await Promise.all([
        fetch('/api/admin/starting-units'), fetch('/api/troops'),
      ]);
      if (!countryReply.ok) throw new Error((await countryReply.json()).error || `HTTP ${countryReply.status}`);
      if (!catalogReply.ok) throw new Error('Catálogo indisponível.');
      const catalog = (await catalogReply.json()).sort((a, b) => a.name.localeCompare(b.name, 'pt-BR'));
      const list = (await countryReply.json()).sort((a, b) => a.name.localeCompare(b.name, 'pt-BR'));
      options.set('Categorias genéricas', Object.entries(categories).map(([id, name]) => [`kind:${id}`, name]));
      options.set('Modelos do catálogo', catalog.map(troop => [`model:${troop.id}`, troop.name]));
      if (!list.length) throw new Error('Nenhum país disponível.');
      countryMenu.replaceChildren(...list.map(country => {
        const id = String(country.id);
        countries.set(id, country);
        const option = document.createElement('button');
        option.type = 'button';
        option.className = 'lineup-country-choice';
        option.dataset.country = id;
        option.append(...countryLabel(country));
        return option;
      }));
      countrySelect.disabled = false;
      form.hidden = false;
      selectCountry(String(list[0].id));
    } catch (error) {
      showStatus(error.message, true);
    }
  }

  load();
})();

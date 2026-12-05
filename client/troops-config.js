(() => {
  const labels = { Infantry:'Infantaria', Mechanized:'Mecanizada', Tank:'Tanque', Artillery:'Artilharia', AntiAir:'Antiaérea', Aircraft:'Aeronave', Navy:'Marinha' };
  const buildings = ['', 'Barracks', 'Factory', 'Airbase', 'Port', 'SupplyDepot', 'Fortification', 'RadarStation'];
  const numberFields = [
    ['max_hp','Vida máxima'], ['attack','Ataque'], ['defense','Defesa'], ['build_ticks','Tempo de produção'],
    ['speed_km_per_tick','Velocidade (km/tick)'], ['sea_speed_percent','Velocidade no mar (%)'], ['vision_range','Alcance de visão']
  ];
  let units = {}, technologies = [];
  const token = () => document.querySelector('#token').value.trim();
  const status = (message, error=false) => { const el=document.querySelector('#configStatus'); el.textContent=message; el.className='status '+(error?'error':'success'); };
  const num = (card, name) => Number(card.querySelector(`[name="${name}"]`).value);
  const field = (name, label, value, min=0) => `<label>${label}<input name="${name}" type="number" min="${min}" step="1" value="${value}"></label>`;

  function render() {
    const grid=document.querySelector('#configGrid'); grid.innerHTML='';
    for (const [kind, data] of Object.entries(units)) {
      const card=document.createElement('article'); card.className='config-card'; card.dataset.kind=kind;
      const stats=numberFields.map(([key,label]) => field(key,label,data[key],key==='max_hp'||key==='build_ticks'||key==='speed_km_per_tick'||key==='sea_speed_percent'?1:0)).join('');
      const costs=['money','metal','oil'].map(key=>field(`cost_${key}`,`Custo: ${key}`,data.cost[key])).join('');
      const upkeep=['money','metal','oil'].map(key=>field(`upkeep_${key}`,`Manutenção: ${key}`,data.upkeep[key])).join('');
      const options=buildings.map(value=>`<option value="${value}" ${data.required_building===value?'selected':''}>${value||'Nenhuma'}</option>`).join('');
      const techOptions=['<option value="">Nenhuma</option>',...technologies.map(tech=>`<option value="${tech.id}" ${data.required_tech===tech.id?'selected':''}>${tech.name} (${tech.id})</option>`)].join('');
      card.innerHTML=`<h3>${labels[kind]||kind}</h3><div class="stat-grid">${stats}${costs}${upkeep}<label>Construção exigida<select name="required_building">${options}</select></label><label class="config-wide">Tecnologia exigida<select name="required_tech">${techOptions}</select></label><label class="config-wide">Bônus contra classes (JSON)<textarea class="bonus-box" name="bonus_vs">${JSON.stringify(data.bonus_vs||{},null,2)}</textarea></label></div><div class="config-actions"><small>Alteração aplicada somente a partidas novas.</small><button>SALVAR ${labels[kind].toUpperCase()}</button></div>`;
      card.querySelector('button').onclick=()=>save(card, kind);
      grid.append(card);
    }
  }

  async function load() {
    if (!token()) return status('Informe o token administrativo.',true);
    status('Carregando...',false);
    try {
      const response=await fetch('/api/admin/unit-config',{headers:{'X-Admin-Token':token()}});
      const body=await response.json(); if(!response.ok) throw new Error(body.error||`HTTP ${response.status}`);
      units=body.units; technologies=body.techs||[]; sessionStorage.setItem('adminToken',token()); render(); status('Configurações carregadas.');
    } catch(error) { status(error.message,true); }
  }

  async function save(card, kind) {
    if (!token()) return status('Informe o token administrativo.',true);
    const data=structuredClone(units[kind]);
    for(const [key] of numberFields) data[key]=num(card,key);
    for(const key of ['money','metal','oil']) { data.cost[key]=num(card,`cost_${key}`); data.upkeep[key]=num(card,`upkeep_${key}`); }
    data.required_building=card.querySelector('[name="required_building"]').value||null;
    data.required_tech=card.querySelector('[name="required_tech"]').value.trim()||null;
    try { data.bonus_vs=JSON.parse(card.querySelector('[name="bonus_vs"]').value||'{}'); }
    catch { return status('O campo de bônus precisa conter um JSON válido.',true); }
    status(`Salvando ${labels[kind]}...`,false);
    try {
      const response=await fetch(`/api/admin/unit-config/${kind}`,{method:'PUT',headers:{'Content-Type':'application/json','X-Admin-Token':token()},body:JSON.stringify(data)});
      const body=await response.json(); if(!response.ok) throw new Error(body.error||`HTTP ${response.status}`);
      units[kind]=body.stats; sessionStorage.setItem('adminToken',token()); status(`${labels[kind]} salva. A mudança valerá nas próximas partidas.`);
    } catch(error) { status(error.message,true); }
  }

  document.querySelector('#loadConfig').addEventListener('click',load);
})();

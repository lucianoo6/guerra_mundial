(() => {
  const categoryKinds={infantry:'Infantry',mechanized:'Mechanized',tank:'Tank',artillery:'Artillery',antiair:'AntiAir',aircraft:'Aircraft',navy:'Navy'};
  const categoryLabels={infantry:'Infantaria',mechanized:'Mecanizada',tank:'Tanque',artillery:'Artilharia',antiair:'Antiaérea',aircraft:'Aeronave',navy:'Marinha'};
  const buildings=['','Barracks','Factory','Airbase','Port','SupplyDepot','Fortification','RadarStation','MunitionsPlant'];
  const numberFields=[['max_hp','Vida máxima'],['attack','Ataque'],['defense','Defesa'],['build_ticks','Tempo de produção'],['speed_km_per_hour','Velocidade (km/h)'],['fuel_liters_per_km','Combustível (L/km)'],['attack_range_km','Alcance do ataque (km; 0 desativa)'],['radar_range_km','Radar/visão (km)'],['sea_speed_percent','Velocidade no mar (%)']];
  const salvoFields=[['projectile_speed_km_per_hour','Velocidade do projétil (km/h)'],['salvo_interval_ticks','Intervalo entre salvas (ticks)']];
  let troops=[],baseUnits={},technologies=[],selectedId=null;
  const status=(message,error=false)=>{const el=document.querySelector('#configStatus');el.textContent=message;el.className='status '+(error?'error':'success')};
  const num=(card,name)=>Number(card.querySelector(`[name="${name}"]`).value);
  const field=(name,label,value,min=0,step=1)=>`<label>${label}<input name="${name}" type="number" min="${min}" step="${step}" value="${value}"></label>`;
  const effectiveStats=troop=>structuredClone(troop.stats||baseUnits[categoryKinds[troop.category]]||{});
  function renderSpecial(grid, troop) {
    const fields = {
      speed_km_per_hour: 'Velocidade (km/h)',
      damage: 'Dano em unidades (HP)',
      damage_radius_km: 'Raio de dano (km)',
    };
    const card = document.createElement('article');
    card.className = 'config-card';
    const stats = troop.special_stats || {};
    card.innerHTML = `<h3></h3><div class="stat-grid">${Object.entries(fields).map(([key, label]) =>
      field(key, label, stats[key], key === 'speed_km_per_hour' ? 1 : 0)).join('')}</div>
      <div class="config-actions"><button>Salvar atributos</button></div>`;
    card.querySelector('h3').textContent = troop.name;
    card.querySelector('button').onclick = async () => {
      const values = Object.fromEntries(Object.keys(fields).map(key => [key, num(card, key)]));
      try {
        const response = await fetch('/api/admin/troops/' + encodeURIComponent(troop.id) + '/stats', {
          method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(values),
        });
        const saved = await response.json();
        if (!response.ok) throw new Error(saved.error);
        troop.special_stats = saved.special_stats;
        status('Atributos salvos para as próximas partidas.', false);
      } catch (error) {
        status(error.message, true);
      }
    };
    grid.append(card);
  }
  function render(){
    const grid=document.querySelector('#configGrid');grid.innerHTML='';
    for(const troop of troops.filter(item => item.id === selectedId)){
      if (troop.category === "special") { renderSpecial(grid, troop); continue; }
      const data=effectiveStats(troop);if(!data.cost||!data.upkeep)continue;
      const card=document.createElement('article');card.className='config-card';
      const fuel = data.fuel_milliliters_per_km == null ? (data.fuel_liters_per_km || data.upkeep.oil || 0) : data.fuel_milliliters_per_km / 1000;
      const stats=numberFields.map(([key,label])=>field(key,label,key==='fuel_liters_per_km'?fuel:data[key]??(key==='speed_km_per_hour'?data.speed_km_per_tick:undefined),['max_hp','build_ticks','speed_km_per_hour','sea_speed_percent'].includes(key)?1:0,key==='fuel_liters_per_km'?0.001:1)).join('')+(troop.category==='aircraft'?field('flight_range_km','Autonomia de voo (km)',data.flight_range_km??data.attack_range_km??0):'');
      const costs=['money','metal','oil'].map(key=>field(`cost_${key}`,`Custo: ${key}`,data.cost[key])).join('');
      const salvoStats=troop.category==='aircraft'?'':salvoFields.map(([key,label])=>field(key,label,data[key]||(key==='salvo_interval_ticks'?(troop.category==='navy'?200:150):7200),1)).join('');
      const upkeep=['money','metal'].map(key=>field(`upkeep_${key}`,`Manutenção: ${key}`,data.upkeep[key])).join('');
      const bOpts=buildings.map(value=>`<option value="${value}" ${data.required_building===value?'selected':''}>${value||'Nenhuma'}</option>`).join('');
      const tOpts=['<option value="">Nenhuma</option>',...technologies.map(tech=>`<option value="${tech.id}" ${data.required_tech===tech.id?'selected':''}>${tech.name} (${tech.id})</option>`)].join('');
      const flightProfile = troop.category === "aircraft" ? `<label>Perfil de voo<select name="low_flight"><option value="false" ${!data.low_flight ? "selected" : ""}>Voo alto</option><option value="true" ${data.low_flight ? "selected" : ""}>Voo baixo</option></select></label>` : "";
      const launcher = `<label>Habilitar lançamento de míssil<input type="checkbox" name="can_launch_missile" ${data.can_launch_missile ? "checked" : ""}></label>`;
      const bombs = troop.category === 'aircraft' ? `<label>Habilitar bombardeio<input type="checkbox" name="can_bombard" ${data.bombing_radius_km > 0 ? 'checked' : ''}></label>${field('bombing_radius_km','Raio do bombardeio (km)',data.bombing_radius_km || 0)}` : '';
      const sOpts=`<option value="false" ${!data.stealth?'selected':''}>Não</option><option value="true" ${data.stealth?'selected':''}>Sim (Furtivo)</option>`;
      card.innerHTML=`<h3></h3><p>${categoryLabels[troop.category]||troop.category} · ${troop.stats?'Configuração própria':'Herdando a categoria'}</p><fieldset class="config-section"><legend>Combate e movimento</legend><div class="stat-grid">${stats}${flightProfile}${bombs}${launcher}${salvoStats}</div></fieldset><fieldset class="config-section"><legend>Produção e manutenção</legend><div class="stat-grid">${costs}${upkeep}</div></fieldset><fieldset class="config-section"><legend>Requisitos e bônus</legend><div class="stat-grid"><label>Furtivo (stealth)<select name="stealth">${sOpts}</select></label><label>Construção exigida<select name="required_building">${bOpts}</select></label><label class="config-wide">Tecnologia exigida<select name="required_tech">${tOpts}</select></label><label class="config-wide">Bônus contra categorias (JSON)<textarea class="bonus-box" name="bonus_vs">${JSON.stringify(data.bonus_vs||{},null,2)}</textarea></label></div></fieldset><div class="config-actions"><small></small><button>Salvar atributos</button></div>`;
      card.querySelector('h3').textContent=troop.name;
      card.querySelector('.config-actions small').textContent='ID: '+troop.id;
      card.querySelector('button').onclick=()=>save(card,troop,data);grid.append(card);
    }
    if(!grid.childElementCount)grid.textContent='A tropa selecionada não está disponível.';
  }
  async function load(){
    status('Carregando...',false);
    try{const [cfgResponse,troopResponse]=await Promise.all([fetch('/api/admin/unit-config'),fetch('/api/troops')]);const cfg=await cfgResponse.json();if(!cfgResponse.ok)throw new Error(cfg.error||`HTTP ${cfgResponse.status}`);if(!troopResponse.ok)throw new Error(`Catálogo: HTTP ${troopResponse.status}`);baseUnits=cfg.units;technologies=cfg.techs||[];troops=await troopResponse.json();render();document.querySelector('#configStatus').textContent=''}catch(error){status(error.message,true)}
  }
  async function save(card,troop,data){
    data.can_launch_missile = card.querySelector('[name=can_launch_missile]').checked;
    if(troop.category!=='aircraft')for(const [key] of salvoFields)data[key]=num(card,key);
    data.low_flight=card.querySelector('[name="low_flight"]')?.value==='true';
    const bombRadius = card.querySelector('[name="bombing_radius_km"]');
    if (card.querySelector('[name="can_bombard"]')?.checked) {
      const radius = Number(bombRadius.value);
      if (!Number.isInteger(radius) || radius <= 0 || radius > 0xffffffff) {
        return status('Informe um raio de bombardeio maior que zero, em quilômetros inteiros.', true);
      }
      data.bombing_radius_km = radius;
    } else {
      delete data.bombing_radius_km;
    }
    const fuelInput=card.querySelector('[name="fuel_liters_per_km"]');
    const fuelMl=Math.round(Number(fuelInput.value.replace(',', '.'))*1000);
    if (!fuelInput.value || !fuelInput.checkValidity() || !Number.isSafeInteger(fuelMl) || fuelMl<0 || fuelMl>0xffffffff) {
      return status('Informe o consumo em L/km com até três casas decimais.',true);
    }
    for(const [key] of numberFields)data[key]=num(card,key);
    data.fuel_liters_per_km=0;
    data.fuel_milliliters_per_km=fuelMl;
    data.flight_range_km=troop.category==='aircraft'?num(card,'flight_range_km'):0;for(const key of ['money','metal'])data.upkeep[key]=num(card,`upkeep_${key}`);for(const key of ['money','metal','oil'])data.cost[key]=num(card,`cost_${key}`);data.upkeep.oil=0;data.stealth=card.querySelector('[name="stealth"]').value==='true';data.required_building=card.querySelector('[name="required_building"]').value||null;data.required_tech=card.querySelector('[name="required_tech"]').value||null;
    try{data.bonus_vs=JSON.parse(card.querySelector('[name="bonus_vs"]').value||'{}')}catch{return status('O campo de bônus precisa conter um JSON válido.',true)}status(`Salvando ${troop.name}...`);
    try{const response=await fetch(`/api/admin/troops/${encodeURIComponent(troop.id)}/stats`,{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});const body=await response.json();if(!response.ok)throw new Error(body.error||`HTTP ${response.status}`);troop.stats=body.stats;recordAdminSave(troop.name);if(selectedId!==troop.id)return;render();status(`${troop.name} salva. A configuração valerá nas próximas partidas.`)}catch(error){status(error.message,true)}
  }
  window.openTroopConfig = id => {
    selectedId = id;
    document.querySelector('#configGrid').replaceChildren();
    showAdminSection('configPanel');
    load();
  };
})();

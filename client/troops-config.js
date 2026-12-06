(() => {
  const categoryKinds={infantry:'Infantry',mechanized:'Mechanized',tank:'Tank',artillery:'Artillery',antiair:'AntiAir',aircraft:'Aircraft',navy:'Navy'};
  const categoryLabels={infantry:'Infantaria',mechanized:'Mecanizada',tank:'Tanque',artillery:'Artilharia',antiair:'Antiaérea',aircraft:'Aeronave',navy:'Marinha'};
  const buildings=['','Barracks','Factory','Airbase','Port','SupplyDepot','Fortification','RadarStation'];
  const numberFields=[['max_hp','Vida máxima'],['attack','Ataque'],['defense','Defesa'],['build_ticks','Tempo de produção'],['speed_km_per_hour','Velocidade (km/h)'],['sea_speed_percent','Velocidade no mar (%)'],['vision_range','Alcance de visão']];
  let troops=[],baseUnits={},technologies=[];
  const token=()=>document.querySelector('#token').value.trim();
  const status=(message,error=false)=>{const el=document.querySelector('#configStatus');el.textContent=message;el.className='status '+(error?'error':'success')};
  const num=(card,name)=>Number(card.querySelector(`[name="${name}"]`).value);
  const field=(name,label,value,min=0)=>`<label>${label}<input name="${name}" type="number" min="${min}" step="1" value="${value}"></label>`;
  const effectiveStats=troop=>structuredClone(troop.stats||baseUnits[categoryKinds[troop.category]]||{});
  function render(){
    const grid=document.querySelector('#configGrid');grid.innerHTML='';
    for(const troop of troops){
      const data=effectiveStats(troop);if(!data.cost||!data.upkeep)continue;
      const card=document.createElement('article');card.className='config-card';
      const stats=numberFields.map(([key,label])=>field(key,label,data[key]??(key==='speed_km_per_hour'?data.speed_km_per_tick:undefined),['max_hp','build_ticks','speed_km_per_hour','sea_speed_percent'].includes(key)?1:0)).join('');
      const costs=['money','metal','oil'].map(key=>field(`cost_${key}`,`Custo: ${key}`,data.cost[key])).join('');
      const upkeep=['money','metal','oil'].map(key=>field(`upkeep_${key}`,`Manutenção: ${key}`,data.upkeep[key])).join('');
      const bOpts=buildings.map(value=>`<option value="${value}" ${data.required_building===value?'selected':''}>${value||'Nenhuma'}</option>`).join('');
      const tOpts=['<option value="">Nenhuma</option>',...technologies.map(tech=>`<option value="${tech.id}" ${data.required_tech===tech.id?'selected':''}>${tech.name} (${tech.id})</option>`)].join('');
      card.innerHTML=`<h3>${troop.name}</h3><p>${categoryLabels[troop.category]||troop.category} · ${troop.stats?'Configuração própria':'Herdando a categoria'}</p><div class="stat-grid">${stats}${costs}${upkeep}<label>Construção exigida<select name="required_building">${bOpts}</select></label><label class="config-wide">Tecnologia exigida<select name="required_tech">${tOpts}</select></label><label class="config-wide">Bônus contra categorias (JSON)<textarea class="bonus-box" name="bonus_vs">${JSON.stringify(data.bonus_vs||{},null,2)}</textarea></label></div><div class="config-actions"><small>ID: ${troop.id}</small><button>SALVAR ${troop.name.toUpperCase()}</button></div>`;
      card.querySelector('button').onclick=()=>save(card,troop,data);grid.append(card);
    }
    if(!troops.length)grid.innerHTML='<div class="catalog-empty">Cadastre uma tropa visual primeiro.</div>';
  }
  async function load(){
    if(!token())return status('Informe o token administrativo.',true);status('Carregando...',false);
    try{const [cfgResponse,troopResponse]=await Promise.all([fetch('/api/admin/unit-config',{headers:{'X-Admin-Token':token()}}),fetch('/api/troops')]);const cfg=await cfgResponse.json();if(!cfgResponse.ok)throw new Error(cfg.error||`HTTP ${cfgResponse.status}`);if(!troopResponse.ok)throw new Error(`Catálogo: HTTP ${troopResponse.status}`);baseUnits=cfg.units;technologies=cfg.techs||[];troops=await troopResponse.json();sessionStorage.setItem('adminToken',token());render();status(`${troops.length} unidades específicas carregadas.`)}catch(error){status(error.message,true)}
  }
  async function save(card,troop,data){
    for(const [key] of numberFields)data[key]=num(card,key);for(const key of ['money','metal','oil']){data.cost[key]=num(card,`cost_${key}`);data.upkeep[key]=num(card,`upkeep_${key}`)}data.required_building=card.querySelector('[name="required_building"]').value||null;data.required_tech=card.querySelector('[name="required_tech"]').value||null;
    try{data.bonus_vs=JSON.parse(card.querySelector('[name="bonus_vs"]').value||'{}')}catch{return status('O campo de bônus precisa conter um JSON válido.',true)}status(`Salvando ${troop.name}...`);
    try{const response=await fetch(`/api/admin/troops/${encodeURIComponent(troop.id)}/stats`,{method:'PUT',headers:{'Content-Type':'application/json','X-Admin-Token':token()},body:JSON.stringify(data)});const body=await response.json();if(!response.ok)throw new Error(body.error||`HTTP ${response.status}`);troop.stats=body.stats;render();status(`${troop.name} salva. A configuração valerá nas próximas partidas.`)}catch(error){status(error.message,true)}
  }
  document.querySelector('#loadConfig').addEventListener('click',load);
})();

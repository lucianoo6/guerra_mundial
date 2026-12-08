// ---------- Simbologia militar vetorial original (grade 24x18, traço uniforme 1.8px) ----------
const UNIT_SYMBOLS = {
  // Infantaria: diagonais cruzadas clássicas
  Infantry: `<svg viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="square">
    <line x1="3" y1="3" x2="21" y2="15"/><line x1="21" y1="3" x2="3" y2="15"/>
  </svg>`,
  // Brigada Mecanizada: infantaria combinada com oval blindada
  Mechanized: `<svg viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="square">
    <line x1="3" y1="3" x2="21" y2="15"/><line x1="21" y1="3" x2="3" y2="15"/>
    <rect x="6" y="5" width="12" height="8" rx="4"/>
  </svg>`,
  // Blindado: oval de lagarta blindada
  Tank: `<svg viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.8">
    <rect x="4" y="4.5" width="16" height="9" rx="4.5"/>
    <line x1="9" y1="9" x2="15" y2="9"/>
  </svg>`,
  // Artilharia: ponto central de fogo pesado + miras laterais
  Artillery: `<svg viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.8">
    <circle cx="12" cy="9" r="3.4" fill="currentColor"/>
    <line x1="4" y1="9" x2="7" y2="9"/><line x1="17" y1="9" x2="20" y2="9"/>
  </svg>`,
  // Defesa Antiaérea Móvel: arco de cobertura aérea + mira vertical
  AntiAir: `<svg viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
    <path d="M4.5 14 A7.5 7.5 0 0 1 19.5 14"/>
    <line x1="12" y1="14" x2="12" y2="3.5"/>
    <polyline points="9.5,6 12,3.5 14.5,6"/>
  </svg>`,
  // Aviação: asa enflechada tática
  Aircraft: `<svg viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round">
    <path d="M12 2.5 L20.5 13 L14.5 11.5 L12 15.5 L9.5 11.5 L3.5 13 Z"/>
  </svg>`,
  // Marinha: âncora tática geométrica
  Navy: `<svg viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
    <line x1="12" y1="3" x2="12" y2="15"/>
    <line x1="8" y1="6" x2="16" y2="6"/>
    <path d="M6.5 11.5 C6.5 14.5 17.5 14.5 17.5 11.5"/>
  </svg>`,
};

const RESOURCE_ICONS = {
  Money: `<svg viewBox="0 0 20 20" fill="none" stroke="#f59e0b" stroke-width="1.7"><circle cx="10" cy="10" r="7.5"/><path d="M10 5.5v9M12.5 7.7c0-1-1.1-1.7-2.5-1.7s-2.5.7-2.5 1.7c0 2.2 5 1.1 5 3.6 0 1-1.1 1.7-2.5 1.7s-2.5-.7-2.5-1.7" stroke-linecap="round"/></svg>`,
  Metal: `<svg viewBox="0 0 20 20" fill="none" stroke="#94a3b8" stroke-width="1.7" stroke-linejoin="round"><polygon points="4,14 6.5,7 13.5,7 16,14"/><line x1="6.5" y1="10.5" x2="13.5" y2="10.5"/></svg>`,
  Oil: `<svg viewBox="0 0 20 20" fill="none" stroke="#38bdf8" stroke-width="1.7" stroke-linejoin="round"><path d="M10 3.2 C10 3.2 15 9.2 15 12.2 A5 5 0 0 1 5 12.2 C5 9.2 10 3.2 10 3.2 Z"/></svg>`,
};

const UNIT_ORDER = ['Infantry', 'Mechanized', 'Tank', 'Artillery', 'AntiAir', 'Aircraft', 'Navy'];
const UNIT_LABELS = {
  Infantry: 'Infantaria',
  Mechanized: 'Mecanizada',
  Tank: 'Blindado',
  Artillery: 'Artilharia',
  AntiAir: 'Antiaérea',
  Aircraft: 'Aviação',
  Navy: 'Marinha',
};

const UNIT_POWER_RANK = { Navy: 7, Aircraft: 6, Tank: 5, Artillery: 4, Mechanized: 3, AntiAir: 2, Infantry: 1 };

const BUILDING_ORDER = ['Barracks', 'Factory', 'Airbase', 'Port', 'SupplyDepot', 'Fortification', 'RadarStation'];
const BUILDING_LABELS = {
  Barracks: 'Quartel',
  Factory: 'Fábrica',
  Airbase: 'Base Aérea',
  Port: 'Porto Naval',
  SupplyDepot: 'Depósito',
  Fortification: 'Fortificação',
  RadarStation: 'Estação Radar',
};

const TERRAIN_INFO = {
  Plains:   { label: 'Planície', color: '#272e36', def: '+0', mov: '100%' },
  Forest:   { label: 'Floresta', color: '#222930', def: '+2', mov: '125%' },
  Jungle:   { label: 'Selva',    color: '#1d242b', def: '+3', mov: '140%' },
  Desert:   { label: 'Deserto',  color: '#303740', def: '+0', mov: '120%' },
  Mountain: { label: 'Montanha', color: '#3a424c', def: '+4', mov: '160%' },
  Tundra:   { label: 'Tundra',   color: '#343d47', def: '+1', mov: '135%' },
};

// Paleta de facções com 16 cores distintas + 4 formas (suporte a 50 nações e daltonismo) e emblemas originais
const FACTIONS = [
  { color: '#2563eb', light: '#60a5fa', shape: 'shape-rect',   emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><rect x="1" y="2" width="14" height="12" rx="1.5" fill="#1d4ed8" stroke="#93c5fd" stroke-width="1.2"/><polygon points="8,4.2 12.2,8 8,11.8 3.8,8" fill="#22c55e"/><circle cx="8" cy="8" r="1.8" fill="#f8fafc"/></svg>` },
  { color: '#dc2626', light: '#f87171', shape: 'shape-oct',    emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><polygon points="4,1.5 12,1.5 14.5,4 14.5,12 12,14.5 4,14.5 1.5,12 1.5,4" fill="#b91c1c" stroke="#fca5a5" stroke-width="1.2"/><rect x="3" y="6.5" width="10" height="3" fill="#f8fafc"/><circle cx="8" cy="8" r="1.6" fill="#f59e0b"/></svg>` },
  { color: '#059669', light: '#34d399', shape: 'shape-shield', emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><path d="M2 2h12v7c0 3.2-6 5.5-6 5.5S2 12.2 2 9V2z" fill="#047857" stroke="#6ee7b7" stroke-width="1.2"/><polygon points="8,4 9.5,9 6.5,9" fill="#f8fafc"/></svg>` },
  { color: '#d97706', light: '#fbbf24', shape: 'shape-hex',    emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><polygon points="4,2 12,2 15,8 12,14 4,14 1,8" fill="#b45309" stroke="#fde68a" stroke-width="1.2"/><circle cx="8" cy="8" r="2.6" fill="none" stroke="#fef3c7" stroke-width="1.4"/></svg>` },
  { color: '#7c3aed', light: '#a78bfa', shape: 'shape-rect',   emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><rect x="1.5" y="2" width="13" height="12" rx="2" fill="#6d28d9" stroke="#c4b5fd" stroke-width="1.2"/><line x1="4" y1="8" x2="12" y2="8" stroke="#f8fafc" stroke-width="2"/></svg>` },
  { color: '#0891b2', light: '#22d3ee', shape: 'shape-shield', emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.5" fill="#0e7490" stroke="#67e8f9" stroke-width="1.2"/><circle cx="8" cy="8" r="2.2" fill="#f8fafc"/></svg>` },
  { color: '#db2777', light: '#f472b6', shape: 'shape-oct',    emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><rect x="1.5" y="2" width="13" height="12" rx="2" fill="#be185d" stroke="#f9a8d4" stroke-width="1.2"/><circle cx="8" cy="8" r="2.5" fill="#fdf2f8"/></svg>` },
  { color: '#65a30d', light: '#a3e635', shape: 'shape-hex',    emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><polygon points="8,2 14,13 2,13" fill="#4d7c0f" stroke="#bef264" stroke-width="1.2"/><circle cx="8" cy="9.5" r="1.6" fill="#f8fafc"/></svg>` },
  { color: '#ea580c', light: '#fb923c', shape: 'shape-rect',   emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><rect x="1.5" y="2" width="13" height="12" rx="1.5" fill="#c2410c" stroke="#fdba74" stroke-width="1.2"/><path d="M4 11L8 4L12 11Z" fill="#fff7ed"/></svg>` },
  { color: '#4f46e5', light: '#818cf8', shape: 'shape-shield', emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><path d="M2 2h12v7c0 3.2-6 5.5-6 5.5S2 12.2 2 9V2z" fill="#4338ca" stroke="#a5b4fc" stroke-width="1.2"/><rect x="6" y="5" width="4" height="4" fill="#f8fafc"/></svg>` },
  { color: '#0d9488', light: '#2dd4bf', shape: 'shape-oct',    emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.2" fill="#0f766e" stroke="#5eead4" stroke-width="1.2"/><line x1="4" y1="8" x2="12" y2="8" stroke="#f8fafc" stroke-width="1.8"/></svg>` },
  { color: '#b91c1c', light: '#fca5a5', shape: 'shape-hex',    emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><polygon points="4,2 12,2 15,8 12,14 4,14 1,8" fill="#991b1b" stroke="#fecaca" stroke-width="1.2"/><line x1="8" y1="4" x2="8" y2="12" stroke="#fef2f2" stroke-width="2"/></svg>` },
  { color: '#ca8a04', light: '#fde047', shape: 'shape-rect',   emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><rect x="1.5" y="2" width="13" height="12" rx="1.5" fill="#a16207" stroke="#fef08a" stroke-width="1.2"/><polygon points="8,4 11,8 8,12 5,8" fill="#fefce8"/></svg>` },
  { color: '#9333ea', light: '#d8b4fe', shape: 'shape-shield', emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><path d="M2 2h12v7c0 3.2-6 5.5-6 5.5S2 12.2 2 9V2z" fill="#7e22ce" stroke="#e9d5ff" stroke-width="1.2"/><circle cx="8" cy="7.5" r="2" fill="#faf5ff"/></svg>` },
  { color: '#0284c7', light: '#38bdf8', shape: 'shape-oct',    emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><rect x="1.5" y="2" width="13" height="12" rx="2" fill="#0369a1" stroke="#7dd3fc" stroke-width="1.2"/><path d="M4 6h8M4 10h8" stroke="#f0f9ff" stroke-width="1.5"/></svg>` },
  { color: '#16a34a', light: '#4ade80', shape: 'shape-hex',    emblem: `<svg class="nation-emblem" viewBox="0 0 16 16"><polygon points="4,2 12,2 15,8 12,14 4,14 1,8" fill="#15803d" stroke="#86efac" stroke-width="1.2"/><circle cx="8" cy="8" r="2.2" fill="#f0fdf4"/></svg>` },
];

function factionOf(ownerId) {
  if (ownerId == null) return null;
  return FACTIONS[(ownerId - 1) % FACTIONS.length];
}

// Mapeamento ISO-3 -> ISO-2 para o sprite local flat (World-Flag-Sprites, licença MIT)
const ISO3_TO_ISO2 = {
  AFG:'af',ALA:'ax',ALD:'ax',ALB:'al',DZA:'dz',ASM:'as',AND:'ad',AGO:'ao',AIA:'ai',ATA:'aq',ATG:'ag',
  ARG:'ar',ARM:'am',ABW:'aw',AUS:'au',ATC:'au',AUT:'at',AZE:'az',BHS:'bs',BHR:'bh',BGD:'bd',BRB:'bb',
  BLR:'by',BEL:'be',BLZ:'bz',BEN:'bj',BMU:'bm',BTN:'bt',BOL:'bo',BIH:'ba',BWA:'bw',BRA:'br',BRI:'br',
  BRN:'bn',BGR:'bg',BFA:'bf',BDI:'bi',KHM:'kh',CMR:'cm',CAN:'ca',CPV:'cv',CYM:'ky',CAF:'cf',
  TCD:'td',CHL:'cl',CHN:'cn',CXR:'cx',CCK:'cc',COL:'co',COM:'km',COG:'cg',COD:'cd',COK:'ck',
  CRI:'cr',CIV:'ci',HRV:'hr',CUB:'cu',CUW:'cw',CYP:'cy',CYN:'cy',CZE:'cz',DNK:'dk',DJI:'dj',DMA:'dm',
  DOM:'do',ECU:'ec',EGY:'eg',SLV:'sv',GNQ:'gq',ERI:'er',EST:'ee',ETH:'et',FLK:'fk',FRO:'fo',
  FJI:'fj',FIN:'fi',FRA:'fr',PYF:'pf',ATF:'tf',CLP:'fr',GAB:'ga',GMB:'gm',GEO:'ge',DEU:'de',GHA:'gh',
  GIB:'gi',GRC:'gr',GRL:'gl',GRD:'gd',GUM:'gu',GTM:'gt',GGY:'gg',GIN:'gn',GNB:'gw',GUY:'gy',
  HTI:'ht',HND:'hn',HKG:'hk',HUN:'hu',HMD:'au',ISL:'is',IND:'in',IDN:'id',IOA:'au',IOT:'gb',IRN:'ir',IRQ:'iq',IRL:'ie',
  IMN:'im',ISR:'il',ITA:'it',JAM:'jm',JPN:'jp',JEY:'je',JOR:'jo',KAZ:'kz',KAS:'in',KEN:'ke',KIR:'ki',
  PRK:'kp',KOR:'kr',KWT:'kw',KGZ:'kg',LAO:'la',LVA:'lv',LBN:'lb',LSO:'ls',LBR:'lr',
  LBY:'ly',LIE:'li',LTU:'lt',LUX:'lu',MAC:'mo',MKD:'mk',MDG:'mg',MWI:'mw',MYS:'my',MDV:'mv',
  MLI:'ml',MLT:'mt',MHL:'mh',MRT:'mr',MUS:'mu',MYT:'yt',MEX:'mx',FSM:'fm',MDA:'md',MCO:'mc',
  MNG:'mn',MNE:'me',MSR:'ms',MAR:'ma',MOZ:'mz',MMR:'mm',NAM:'na',NRU:'nr',NPL:'np',NLD:'nl',
  NCL:'nc',NZL:'nz',NIC:'ni',NER:'ne',NGA:'ng',NIU:'nu',NFK:'nf',MNP:'mp',NOR:'no',OMN:'om',
  PAK:'pk',PLW:'pw',PSE:'ps',PSX:'ps',PAN:'pa',PNG:'pg',PRY:'py',PER:'pe',PHL:'ph',PCN:'pn',
  POL:'pl',PRT:'pt',PRI:'pr',QAT:'qa',ROU:'ro',RUS:'ru',RWA:'rw',BLM:'bl',SHN:'sh',KNA:'kn',
  LCA:'lc',MAF:'mf',SPM:'fr',VCT:'vc',WSM:'ws',SMR:'sm',STP:'st',SAU:'sa',SEN:'sn',SRB:'rs',
  SYC:'sc',SLE:'sl',SGP:'sg',SVK:'sk',SVN:'si',SLB:'sb',SOM:'so',SOL:'so',ZAF:'za',SGS:'gs',
  SSD:'ss',SDS:'ss',ESP:'es',LKA:'lk',SDN:'sd',SUR:'sr',SWZ:'sz',SWE:'se',CHE:'ch',SYR:'sy',
  TWN:'tw',TJK:'tj',TZA:'tz',THA:'th',TLS:'tl',TGO:'tg',TKL:'tk',TON:'to',TTO:'tt',TUN:'tn',
  TUR:'tr',TKM:'tm',TCA:'tc',TUV:'tv',UGA:'ug',UKR:'ua',ARE:'ae',GBR:'gb',ESB:'gb',WSB:'gb',
  USA:'us',UMI:'us',USG:'us',URY:'uy',UZB:'uz',VUT:'vu',VAT:'va',VEN:'ve',VNM:'vn',VGB:'vg',VIR:'vi',
  WLF:'wf',ESH:'eh',SAH:'eh',YEM:'ye',ZMB:'zm',ZWE:'zw',CSI:'au',
};

function flagHtmlForIso3(iso3, size = 'sm', extraCls = '') {
  if (!iso3) return '';
  const iso2 = ISO3_TO_ISO2[String(iso3).toUpperCase()];
  if (!iso2) return '';
  const cls = extraCls ? `flag-box flag-${size} ${extraCls}` : `flag-box flag-${size}`;
  return `<span class="${cls}"><span class="flag flag-${iso2}"></span></span>`;
}

function playerIso3(ownerId) {
  if (ownerId == null || !state) return null;
  const pl = state.players?.[ownerId];
  if (pl?.home_province != null && provMeta[pl.home_province]?.country) {
    return provMeta[pl.home_province].country;
  }
  for (const pid in state.provinces) {
    if (state.provinces[pid]?.owner === ownerId && provMeta[pid]?.country) {
      return provMeta[pid].country;
    }
  }
  return null;
}

function flagHtmlForPlayer(ownerId, size = 'sm', extraCls = '') {
  const real = flagHtmlForIso3(playerIso3(ownerId), size, extraCls);
  if (real) return real;
  const fac = factionOf(ownerId);
  return fac ? fac.emblem : '';
}


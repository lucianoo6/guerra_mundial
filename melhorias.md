# Melhorias

Este arquivo registra as correções aplicadas ao projeto, com uma descrição simples do comportamento alterado.

## 06/12/2026 — Combustível medido em litros por quilômetro

- O consumo deixou de ser calculado pelo número de ticks e passou a usar a distância real das rotas.
- Cada unidade possui o atributo `fuel_liters_per_km`, editável no painel como **Combustível (L/km)**.
- O gasto terrestre e naval corresponde aos quilômetros efetivamente avançados multiplicados pelo consumo do grupo.
- Velocidade altera somente o tempo da viagem; percorrer a mesma distância consome a mesma quantidade de combustível.
- Aeronaves reservam antecipadamente os litros necessários para ida e volta; patrulhas incluem a distância estimada durante o período sobre o alvo.
- A renda de petróleo e o estoque inicial foram convertidos para uma escala em litros.
- Tropas antigas sem o novo atributo usam temporariamente o antigo valor de petróleo como compatibilidade de configuração.
- Foram adicionados testes com consumo exato por distância para tanques e aeronaves.

## 06/12/2026 — Ataque iniciado no meio da estrada

- Emitir uma ordem de ataque para uma unidade parada ou em movimento no meio de um trecho preserva sua posição visual e lógica.
- O progresso já percorrido no trecho é mantido; a contagem de chegada não recomeça a partir da província de origem.
- A pausa e o ponto de parada anterior são removidos quando o ataque começa, permitindo que a unidade continue daquele ponto.
- Foi adicionado um teste automatizado específico para impedir o retorno desse teleporte.

## 06/12/2026 — Combustível consumido durante o deslocamento

### Petróleo

- Unidades paradas não consomem petróleo, mesmo quando há muitas tropas ativas no país.
- Tropas terrestres e navios consomem combustível somente enquanto estão se deslocando.
- Se o petróleo acabar durante o trajeto, a força permanece no ponto atual e retoma automaticamente quando houver combustível novamente.
- Navios podem ficar imobilizados no oceano enquanto aguardam a recuperação do estoque.
- O petróleo deixou de fazer parte da manutenção automática cobrada de todas as unidades.

### Aeronaves

- Antes da decolagem, o servidor calcula e reserva o combustível necessário para a missão.
- Ataques e reconhecimentos exigem combustível suficiente para a ida e o retorno à base.
- Patrulhas também incluem no cálculo o tempo previsto sobre o alvo.
- Reposicionamentos entre bases aéreas reservam o combustível necessário antes da partida.
- Depois que a aeronave decola, o retorno permanece garantido pela reserva já descontada.

### Metal

- A falta de metal não impede deslocamentos, mudanças de rota ou recuos.
- O metal continua sendo consumido normalmente e ainda é necessário para iniciar ataques, ataques aéreos e bombardeios navais.
- Tropas sem metal continuam podendo se defender quando atacadas.

### Partidas existentes

- A mudança foi tratada como uma regra nova, sem adaptações especiais para partidas antigas.
- As partidas em andamento podem ser encerradas para que os testes sejam feitos em salas novas.

## 05/12/2026 — Regras de petróleo, metal e suprimentos

### Petróleo em zero

- Unidades motorizadas não conseguem se mover.
- A regra também afeta a infantaria, pois ela utiliza caminhões para se deslocar.
- A falta de petróleo não causa mais dano automático às unidades.
- Quando o jogador recupera petróleo, os deslocamentos interrompidos podem continuar.

### Metal em zero

- O jogador não consegue iniciar invasões ou novos ataques.
- Ataques aéreos e bombardeios navais também ficam bloqueados.
- Tropas paradas continuam se defendendo e contra-atacando normalmente quando são atacadas.

### Suprimentos

- A falta de recursos não provoca mais um colapso global de suprimentos.
- Tropas cercadas ou realmente desconectadas da linha de suprimento continuam sofrendo atrito.

### Validação

- As novas regras foram verificadas pela suíte automatizada do projeto.
- Todos os 92 testes passaram.

## 05/12/2026 — Conquista de território somente por infantaria

### Ocupação de províncias

- Somente unidades de infantaria podem ocupar e conquistar uma província.
- Tanques, mecanizados, artilharia e antiaéreas podem atacar e apoiar o combate, mas não alteram o controle territorial sozinhos.
- Aeronaves e navios também não conquistam território.
- A conquista acontece quando existe pelo menos uma infantaria viva na província e não há forças inimigas no local.

### Validação

- Foram adicionados testes para confirmar que tanques não conquistam províncias e que a chegada da infantaria efetiva a ocupação.
- Todos os 93 testes passaram após a alteração.

## 05/12/2026 — Seleção independente e comandos de ataque unificados

### Seleção no mapa

- Clicar em uma província seleciona somente a província e não envia ordens para a unidade anteriormente selecionada.
- Clicar em uma unidade seleciona somente a unidade, sem selecionar simultaneamente a província onde ela está.
- Uma unidade só recebe uma ordem de deslocamento depois que o jogador escolhe explicitamente **Mover**, **Atacar**, **Rota** ou **Recuar**.

### Ataque unificado

- Os botões redundantes **Ataque Aéreo** e **Bombardeio Naval** foram removidos.
- O botão **Atacar** identifica automaticamente o tipo da força selecionada.
- Aeronaves executam ataque aéreo ao usar **Atacar**.
- Navios em uma zona marítima executam bombardeio naval ao atacar uma costa adjacente.
- Forças terrestres continuam usando o ataque terrestre normal.
- O reconhecimento aéreo permanece separado, pois é uma missão de observação e não um ataque.

### Validação

- A sintaxe JavaScript da interface foi validada após a remoção dos controles redundantes.
- Todos os 93 testes do projeto continuaram passando.

## 05/12/2026 — Territórios escuros e alcance visual das unidades

### Aparência do mapa

- Territórios inimigos agora usam um vermelho mais denso e escuro.
- Áreas desconhecidas receberam uma névoa bem mais escura, facilitando a distinção entre regiões conhecidas e não exploradas.
- Ao avançar por território inimigo ou desconhecido, a unidade exibe um halo claro que representa seu alcance visual.

### Detecção de inimigos

- Unidades inimigas dentro do alcance visual de uma tropa própria ou aliada passam a ser exibidas.
- O alcance considera o valor de visão de cada tipo de unidade e seus bônus tecnológicos.
- Um invasor continua sendo revelado imediatamente ao cruzar a fronteira do território do jogador, mesmo sem uma unidade de radar próxima.
- Inimigos envolvidos em combate com tropas amigas também continuam sempre visíveis.

### Validação

- Foi incluído um teste específico para a detecção de inimigos dentro do alcance visual de tropas amigas.
- Os testes anteriores de invasão pela fronteira, combate e ocultação de rotas inimigas continuam passando.
- Todos os 94 testes do projeto passaram após a alteração.

## 05/12/2026 — Alcance de visão por distância e círculos de sensores

### Correção da revelação distante

- A visão deixou de usar saltos inteiros entre províncias, que podiam revelar uma região vizinha inteira mesmo quando o inimigo estava muito distante.
- O alcance agora considera as distâncias em quilômetros existentes nas rotas do mapa.
- Cada nível de visão equivale a 450 km: infantaria e blindados comuns alcançam 450 km; unidades com visão 2 alcançam 900 km.
- Estações de radar operacionais possuem alcance de 1.800 km e detectam contatos sem revelar automaticamente sua composição.

### Indicação visual

- Todas as unidades próprias e aliadas exibem uma área circular clara correspondente ao alcance de visão.
- Estações de radar próprias e aliadas exibem uma área circular amarela correspondente à cobertura do radar.
- Inimigos fora dessas áreas permanecem ocultos, exceto quando invadem território amigo ou entram em combate com uma tropa amiga.

### Validação

- Foi adicionado um teste garantindo que a infantaria não revele inimigos além do alcance definido em quilômetros.
- Os testes de contato de radar, invasão de território e combate continuam passando.
- Todos os 95 testes do projeto passaram após a correção.

## 05/12/2026 — Visão reduzida e concentração de unidades

- O alcance de visão de todas as unidades foi reduzido em 50%.
- Cada nível de visão passou de 450 km para 225 km.
- O alcance das estações de radar passou de 1.800 km para 900 km.
- Unidades concentradas na mesma posição agora compartilham um único círculo visual, evitando que a sobreposição deixe a área branca.
- O círculo azul pequeno que ficava diretamente sob o sprite das unidades foi removido.

## 05/12/2026 — Radar revela tropas dentro da cobertura

- A cobertura amarela do radar passou a revelar as tropas inimigas que estiverem dentro do alcance.
- O comportamento do servidor agora corresponde ao círculo mostrado no mapa.
- Tropas fora do radar e da visão das unidades continuam ocultas, exceto durante invasões de território amigo ou combates.
- O comportamento foi coberto por teste automatizado e todos os 95 testes continuaram passando.

## 05/12/2026 — Movimento terrestre, conquista e construções

### Alcance dos sensores

- Todos os alcances foram reduzidos novamente em 50%.
- Cada nível de visão passou para 112 km e estações de radar passaram para 450 km.

### Encontro na estrada

- Forças terrestres hostis em sentidos opostos da mesma estrada entram em combate quando suas posições se encontram, mesmo que tenham velocidades diferentes.
- Uma força terrestre mais rápida também não pode ultrapassar um inimigo que esteja seguindo no mesmo sentido ou pausado na estrada.
- Aeronaves continuam podendo sobrevoar forças terrestres sem iniciar combate automaticamente.

### Construções

- Combates terrestres, ataques aéreos, bombardeios navais e mísseis não destroem mais construções.
- As construções da província são removidas somente quando a província é efetivamente conquistada.

### Redirecionamento e conquista

- Uma unidade que recebe um novo destino durante o deslocamento preserva o progresso do trecho atual, sem voltar visualmente ao ponto inicial.
- O comando **Pausar** fixa a unidade no ponto atual do trecho, permitindo preparar uma emboscada na entrada de uma fronteira.
- Tropas terrestres pausadas na estrada continuam bloqueando e iniciam combate quando o inimigo as alcança.
- A conquista por infantaria é processada em cada província alcançada durante uma rota, mesmo quando a unidade continua marchando.

### Validação

- Foram adicionados testes para encontros terrestres com velocidades diferentes, emboscada com tropa pausada, redirecionamento durante a marcha e conquista de províncias intermediárias.
- Todos os 99 testes do projeto passaram após as alterações.

## 05/12/2026 — Painel de configuração das tropas

- O painel administrativo passou a editar os atributos reais das sete classes de tropa: infantaria, mecanizada, tanque, artilharia, antiaérea, aeronave e marinha.
- Podem ser configurados vida, ataque, defesa, velocidade, produção, visão, custos, manutenção, requisitos e bônus contra outras classes.
- As alterações são salvas em `data/config.json`, que continua sendo a fonte de configuração do jogo.
- O novo balanceamento é aplicado automaticamente às partidas criadas depois da alteração; partidas já em andamento preservam suas regras iniciais.
- O requisito de tecnologia agora é escolhido em uma lista com as tecnologias disponíveis, sem precisar digitar o identificador manualmente.

## 05/12/2026 — Configuração por modelo de unidade

- Cada tropa cadastrada no arsenal passou a poder ter vida, ataque, defesa, velocidade, visão, custos, manutenção, requisitos e bônus próprios.
- A categoria genérica continua existindo como base de compatibilidade, domínio e terreno; unidades sem personalização herdam seus valores antigos.
- O menu de produção das partidas novas mostra os modelos cadastrados pelo nome e produz o modelo escolhido, preservando sua identidade e imagem no mapa.
- Saves antigos continuam válidos: unidades sem identificador específico usam automaticamente a configuração da categoria.
- Os novos sprites das construções receberam versionamento de URL para impedir que o cache do navegador continue mostrando as imagens antigas após uma atualização.
- Missões aéreas agora seguem uma linha direta entre a base e o alvo, tanto na ida quanto no retorno, sem acompanhar a malha de estradas das unidades terrestres.
- A visão das aeronaves passou a ser mostrada em verde com uma varredura rotativa de radar.
- Ao selecionar uma aeronave, um círculo branco separado mostra seu alcance máximo real de missão; esse limite não é exibido para tropas terrestres.
- O radar verde das aeronaves agora aparece somente enquanto elas estão voando; aeronaves paradas na base não exibem a varredura.
- A animação do radar aéreo recebeu um feixe principal mais definido, rastros graduais e anéis internos para facilitar a leitura sem clarear excessivamente o mapa.
- Para aeronaves em missão, os comandos **Parar** e **Recuar** agora cancelam a ação e ordenam o retorno obrigatório à base de origem.
- O comando **Pausar** mantém as aeronaves orbitando temporariamente; a espera aérea dura no máximo 30 minutos de jogo e depois inicia o retorno.
- O reconhecimento aéreo agora funciona como patrulha: a aeronave circula o alvo em um raio equivalente à visão de um tanque antes de voltar à base.
- O servidor não cria mais uma sala padrão ao iniciar sem partidas salvas; o lobby permanece vazio até um jogador criar uma sala.
- As decisões dos bots agora são distribuídas entre os ticks, evitando que dezenas de inteligências artificiais recalculando rotas simultaneamente travem partidas mundiais em 10x.
- Todas as construções passaram a levar 36.000 ticks, equivalentes a 1 hora real quando a partida está em 10x; partidas restauradas também recebem esse balanceamento.
- Partidas restauradas agora recarregam a árvore de pesquisas atual de `data/techs.json`, evitando que salas antigas continuem usando durações obsoletas como 20 segundos.
- Invadir uma província inimiga não revela mais automaticamente todas as forças nela; o defensor só aparece ao entrar no raio real da unidade, ao começar o combate ou ao invadir território do jogador.
- O botão Parar agora congela tropas terrestres no ponto exato do deslocamento, sem teleportá-las de volta à província de origem.
- Uma tropa terrestre selecionada pode receber uma parada programada clicando em qualquer ponto de seu trajeto tracejado, permitindo preparar emboscadas entre províncias.
- Ao passar o mouse sobre a rota selecionada, um marcador amarelo acompanha o ponto exato de parada e a prévia da província deixa de sobrepor o comando de emboscada.
- Depois de escolher uma parada intermediária, o tracejado passa a terminar nesse ponto e mantém um marcador branco no destino; tropas selecionadas e paradas também recebem um marcador branco.
- Uma tropa terrestre parada e selecionada agora projeta uma rota branca conforme o mouse percorre o mapa; clicar diretamente nessa linha envia a tropa até o ponto intermediário, sem exigir escolher primeiro uma província.
- Redirecionar uma tropa parada no meio de um trecho agora calcula a nova rota a partir da posição atual: conclui apenas o restante até o próximo cruzamento e substitui completamente o destino e a parada anteriores, sem misturar porcentagens das duas rotas.
- Ordenar o retorno à província de origem durante um trecho agora faz a unidade inverter imediatamente na posição atual; ela não precisa mais concluir o destino antigo antes de voltar.
- Quando a rota nova se sobrepõe à antiga, somente o comando da nova rota é processado; o clique antigo não pode mais sobrescrever a inversão. O cronômetro também passa a mostrar o tempo até o ponto intermediário, não até a província final.
- Ao selecionar uma tropa em marcha, o trecho já percorrido também aparece tracejado em branco e fica clicável; escolher um ponto atrás faz a unidade inverter imediatamente e recuar somente até aquele ponto.
# Rotas completas durante o movimento

- Ao selecionar uma unidade que já está em deslocamento e clicar em **Mover**, passar o mouse sobre outro destino mostra a prévia tracejada exata do novo trajeto, partindo da posição atual da tropa.
- A malha inteira não é acesa: somente o caminho que a unidade realmente seguirá fica destacado, igual ao funcionamento de uma tropa parada na província.

# Movimento e ataque unificados pelo tracejado

- A prévia azul de movimento e a prévia vermelha de ataque agora usam o mesmo tracejado interativo.
- É possível clicar em qualquer ponto intermediário do tracejado para parar exatamente ali; clicar no fim da linha vermelha mantém a ordem de ataque à província.
- Ao apontar para a província de origem durante um deslocamento, o trecho de retorno também aparece e aceita uma parada em qualquer ponto.

# Prévia persistente do trajeto

- Nos modos **Mover** e **Atacar**, o tracejado agora é atualizado continuamente enquanto o cursor percorre o mapa, antes de qualquer clique.
- A prévia não desaparece ao cruzar as camadas de província, rota ou mar e recebeu maior contraste para permanecer legível sobre o terreno.
- Uma unidade em movimento também mostra o tracejado restante quando o cursor aponta para a própria próxima província; anteriormente esse caso era apagado por engano.

# Visual das rotas compatível com o main

- O tracejado volta a ser criado diretamente ao passar o mouse sobre uma província, preservando o comportamento visual do `main`: azul para movimento e vermelho para ataque.
- As camadas de parada intermediária não bloqueiam mais a prévia colorida da província; a linha continua aceitando cliques em qualquer ponto.
- Corrigido o erro de escopo `reverseCurrent is not defined`, que interrompia a criação da camada visual antes de o tracejado aparecer.

# Agrupamento por domínio e ordens coletivas

- Unidades no mesmo ponto continuam representadas por um marcador com a quantidade total, mas só são agrupadas quando pertencem ao mesmo domínio: terrestre com terrestre, aéreo com aéreo e naval com naval.
- Ao selecionar esse marcador, as ordens de mover, atacar, patrulhar, bombardear, recuar ou parar em um ponto do tracejado são enviadas para todas as unidades do grupo.
- Partidas antigas que já possuíam aeronaves ou navios incorporados a um exército terrestre agora são corrigidas automaticamente ao avançar o jogo. Cada domínio volta a ter seu próprio grupo, sem perder unidades, posição ou rota.
- Jogadores e bots não podem mais formar um exército misturando domínios diferentes; a separação permanece estável nos ticks seguintes.
- Ao selecionar um marcador que representa vários exércitos do mesmo domínio no mesmo ponto, o painel agora soma e exibe todas as unidades, HP, ataque e defesa do grupo, além de listar cada exército selecionado.
- Dentro de um agrupamento visual, clicar no cabeçalho ou na linha de uma unidade agora seleciona somente aquele exército; clicar novamente no marcador do mapa volta a selecionar todo o conjunto.
- Ordens aéreas coletivas agora ignoram aeronaves que já estejam em missão, reabastecendo ou sem base operacional, evitando sequências de `InvalidTarget`; erros restantes aparecem em linguagem compreensível no painel de eventos.
- Esquadrões aéreos do mesmo jogador que pousam juntos na mesma base agora são fundidos em um exército aéreo real, com várias aeronaves dentro dele; elas podem ser marcadas e separadas novamente pelo botão **Dividir**.
- Partidas já existentes também consolidam automaticamente os esquadrões individuais que ainda estejam reabastecendo juntos, preservando o maior tempo restante antes de liberar o grupo.
- Exércitos ociosos do mesmo dono, domínio e ponto agora adotam um único agrupamento real. Quando o jogador usa **Dividir**, os grupos resultantes ficam marcados como uma separação intencional e não são unidos novamente automaticamente.
- As velocidades foram padronizadas como **km/h** em toda a configuração e na interface. As distâncias continuam sendo calculadas geograficamente entre os centroides das regiões, e o tempo usa `distância ÷ velocidade × 3600`, convertido em ticks conforme a escala da partida.
- As aeronaves personalizadas receberam velocidades operacionais baseadas nos modelos reais: F‑16 a 929 km/h, Rafale C a 1.480 km/h, F‑22 a 1.950 km/h e as versões UH‑15/AH‑15B Super Cougar a 262 km/h.
- Partidas restauradas agora recarregam as definições atuais das unidades cadastradas, garantindo que correções de velocidade também sejam aplicadas às aeronaves já existentes em saves antigos.

## 06/12/2026 — Alcance de ataque e radar em quilômetros

- O painel de tropas passou a configurar separadamente **alcance de ataque (km)** e **alcance de radar/visão (km)** para cada modelo de unidade.
- Definir o alcance de ataque como `0` desativa o ataque à distância, mantendo infantaria, tanques e outros veículos comuns no combate por encontro.
- Artilharias e navios podem atacar um contato inimigo visível sem entrar na província do alvo, desde que ele esteja dentro do alcance configurado.
- Artilharias e navios parados agora adquirem automaticamente o contato inimigo visível mais próximo dentro do alcance e abrem fogo, sem depender da marcação manual do alvo.
- O alcance entre tropas em deslocamento agora usa a distância real entre os marcadores dentro da estrada; não utiliza mais toda a distância entre os centros das províncias.
- Artilharias disparam uma salva a cada 15 segundos reais e navios a cada 20 segundos reais, considerando a partida em 10x; não causam mais dano a cada tick.
- O dano de artilharia e navios agora chega depois de um tempo calculado pela distância (`5 segundos + 1 segundo a cada 5 km`), mesmo sem animação visual nesta etapa.
- Aeronaves continuam aplicando dano ao chegar fisicamente ao alvo e agora usam 30 segundos reais de reabastecimento antes de repetir o ataque em 10x.
- Salvas que já foram disparadas permanecem em voo e atingem as unidades originalmente visadas quando o tempo de viagem termina.
- A aquisição automática de alvos deixou de recalcular toda a névoa de guerra de dezenas de países a cada tick; agora compara diretamente radar, alcance e distância real, restaurando a diferença de velocidade entre 1x e 10x.
- A aquisição de alvos agora consulta somente as províncias e os trechos dentro do raio do radar de cada artilharia ou navio, usando um índice local de unidades; as verificações também foram distribuídas entre os ticks para evitar travamentos periódicos.
- O comando **Atacar** de todas as artilharias, incluindo o Archer, não é mais recusado quando o alvo está fora do alcance: a unidade avança pela rota e para no ponto atual para bombardear assim que o alvo entra simultaneamente no radar e no alcance.
- O modo **Atacar** das aeronaves agora informa imediatamente o alcance disponível e mostra no mapa por que uma ordem foi recusada; a interface também só considera alvo aéreo uma tropa inimiga realmente visível, não apenas uma província de cor inimiga.
- Ataques aéreos contra tropas em movimento agora calculam alcance, tempo de voo e combustível até a posição real do marcador na estrada, em vez de usar o centro da província de origem da tropa.
- Criar uma nova rota para uma unidade que já está no meio de um trecho preserva o progresso da primeira perna, impedindo que Archer ou qualquer outra unidade teleporte de volta à província de origem.
- Radares móveis de aeronaves, navios e antiaéreas agora acompanham continuamente a posição interpolada durante o deslocamento, revelando contatos encontrados ao longo do caminho antes da chegada ao destino.
- Quando um exército é destruído em combate, o jogador recebe um relatório informando o número do exército e o local da perda; o marcador não desaparece mais sem explicação.
- Aeronaves só iniciam ataque contra contatos visíveis dentro do alcance configurado; elas voam diretamente ao alvo e retornam à base após a missão.
- Depois do ataque, aeronaves retornam, reabastecem e repetem automaticamente a missão enquanto o contato continuar válido; o ciclo é cancelado quando o alvo desaparece ou deixa de ser atacável.
- O botão **Parar** cancela o ciclo automático e ordena que aeronaves em voo retornem imediatamente à base; elas nunca ficam paradas no ar.
- O círculo de detecção exibido no mapa agora usa diretamente o alcance em quilômetros configurado no painel.
- Aeronaves paradas na base não revelam inimigos nem exibem radar; a detecção aérea é ativada durante o voo.
- Ao ocorrer um combate no meio de uma rota, o exército sobrevivente preserva o restante do trajeto e continua rumo ao destino após vencer, sem voltar para a província de origem.

## 07/12/2026 — Autonomia de voo separada do alcance de ataque

- O painel de tropas agora possui **Autonomia de voo (km)** exclusivamente para aeronaves, definindo até onde elas podem executar missões a partir da base.
- **Alcance do ataque (km)** voltou a representar somente o alcance do armamento e deixou de ser usado como limite de deslocamento aéreo.
- Unidades terrestres e navais sempre salvam autonomia de voo como `0`, evitando configurações sem efeito.
- O campo **Visão antiga (compatibilidade)** foi removido do painel; arquivos e partidas antigas continuam aceitos internamente.
- Aeronaves antigas que ainda não possuem autonomia configurada conservam temporariamente o comportamento anterior, sem quebrar partidas salvas.
- O círculo de alcance de missão aérea passa a usar a autonomia de voo, enquanto o radar continua usando seu próprio alcance de detecção.

## 08/12/2026 — Artilharia, suprimentos e produção dos bots

- O painel e o mapa usam a mesma escala de sprites de 1 a 10. Os cinco níveis antigos mantêm seus fatores, e o RFA Lyme Bay usa o nível 10.

- Ao selecionar uma tropa terrestre no meio da estrada, a linha aceita cliques nos dois sentidos. Um clique à frente muda o ponto de parada e um clique atrás inverte a marcha no local atual. Uma disputa no centro da província deixa de bloquear uma tropa que já está na estrada.
- Ao selecionar uma tropa terrestre parada em província própria, passar o mouse sobre uma estrada que sai do ponto da província já mostra o tracejado clicável dentro do território.
- A prévia de deslocamento acompanha a estrada sob o cursor. Para alcançar um ponto em outra estrada, o motor compara seguir em frente e voltar pela ponta mais próxima, preservando a posição atual e a parada marcada.
- Tropas terrestres dão preferência a estradas. Trechos com água pesam três vezes mais na escolha da rota, sem alterar a duração real da viagem. Travessias continuam disponíveis quando não há uma alternativa por terra próxima.
- Tropas terrestres embarcam automaticamente no RFA Lyme Bay ao entrar no mar e desembarcam ao chegar à costa. Cada operação leva 1.800 ticks (30 minutos reais a 1×). Durante o transporte, a tropa usa a defesa do navio e fica sem ataque ou captura. O cargueiro sai da lista de produção comum.
- Tropas terrestres embarcam e desembarcam nas travessias costeiras do mapa, inclusive em território ainda não conquistado. O porto de produção é dispensável para o transporte automático. Uma ordem pode terminar em alto-mar. Para sair de uma estrada rumo ao mar, a rota compara as duas pontas do trecho e mostra o traçado costeiro disponível.
- A prévia marítima oculta a ordem antiga para evitar linhas sobrepostas. O mapa mostra o Lyme Bay ou o símbolo naval no transporte, e a Central de Eventos registra embarques e desembarques mesmo em alta velocidade.
- Ligações marítimas legadas entre duas províncias terrestres deixam de ser tratadas como estradas. Jogadores e bots usam as travessias costeiras e as zonas marítimas do mapa.

- Relatórios de baixa informam os exércitos envolvidos quando identificáveis. Uma força oculta pela névoa de guerra aparece como origem inimiga não identificada.
- O toast de baixa mostra só o local e a quantidade quando há várias baixas. A identificação do atacante fica na Central de Eventos.

- Tropas com parada programada no meio da estrada deixam de trocar dano corpo a corpo com unidades recém-produzidas no centro da província. Encontros na estrada continuam entrando em combate.

- O painel de tropas configura velocidade do projétil em km/h e intervalo entre salvas em ticks. O tempo de impacto segue a distância e a velocidade configurada, sem o atraso fixo anterior.
- Para comparar o comportamento em partida, foi reativado temporariamente o tempo antigo de voo das salvas com `legacy_salvo_travel`. A cadência continua configurável por tropa.
- Aeronaves em missão deixam de contar como força terrestre para bloquear suprimento em províncias sobrevoadas.

- Salvas próprias de artilharia e navios contra unidades visíveis aparecem como riscos animados no mapa, com duração baseada no tempo de voo calculado pelo servidor.
- Os riscos da rajada têm comprimento fixo na tela e viajam desde o disparo até o alvo.
- Os projéteis têm brilho e permanecem visíveis até o tick de impacto confirmado, mesmo quando uma atualização intermediária deixa de listar uma salva já exibida.

- Dano de combate bloqueia a recuperação de HP da unidade atingida por 300 ticks. Cada novo impacto reinicia a contagem, inclusive em bombardeios à distância.

- Baixas inimigas confirmadas e perdas de unidades próprias geram um toast com caveira. Conquistas mantêm o toast com bandeira.
- Alertas de baixas são processados ao receber a atualização da partida. Baixas simultâneas no mesmo local são agrupadas com a quantidade, e o histórico disponível é carregado na Central de Eventos ao entrar.

- Traslados entre bases aéreas operacionais usam um trecho direto até a pista de destino. A autonomia de combate não limita a transferência, que cobra QAV suficiente para a ida.

- Alertas de ordens aéreas informam o motivo do bloqueio, incluindo reabastecimento, missão em andamento, falta de base operacional e QAV insuficiente.

- Ataques aéreos podem ser ordenados contra uma província sem contato inimigo visível. A reserva de QAV cobre ida e volta e, em missões com órbita, inclui o tempo de patrulha convertido pela mesma escala do deslocamento aéreo.

- Corrigida a conquista indevida ao inverter uma rota no meio do trecho. A infantaria precisa chegar ao ponto da província para ocupá-la.

- Em ordens de **Mover** ou **Atacar**, a artilharia pausa no ponto atual ao detectar um inimigo dentro do radar e do alcance de disparo. Quando o alvo é destruído ou sai do alcance, a unidade retoma a rota e pode repetir o ciclo até o destino. A pausa manual e a retirada continuam sob controle do jogador.
- A perda por falta de suprimento caiu de **5 para 1 HP por unidade a cada 60 ticks**. Partidas novas carregam o valor atualizado. Partidas salvas conservam o valor registrado no save.
- Um teste passou a verificar que os bots só encomendam tropas quando podem pagar e que o motor desconta o custo. Bots e humanos seguem as mesmas regras de renda e produção, tanto com saves em JSON quanto com PostgreSQL.

- Teste de ritmo em 1×. Velocidade de deslocamento multiplicada por 24 em relação aos valores anteriores ao teste, com um ajuste inicial de 4× seguido de 6× nas categorias e configurações individuais das tropas.

- Ao dividir um exército durante a marcha, os dois grupos conservam a posição no trecho e a ordem de movimento. Cada grupo pode receber novas ordens após a divisão.

- Grupos próprios separados pelo comando Dividir aparecem lado a lado no mapa, inclusive enquanto percorrem o mesmo trecho, e podem ser selecionados individualmente.

- Os projéteis dos ataques à distância chegam até 24 vezes mais rápido que antes dos ajustes de velocidade. A cadência de disparo continua igual.

- Marcadores de tropas deixam o mapa receber o clique em ordens de mover ou atacar e nos pontos selecionáveis da rota.

- Marcadores de exércitos hostis que se sobrepõem no mapa ganham espaço lateral para seleção individual durante o confronto.

- Durante o bombardeio, o marcador mostra o sinal de combate. Se a marcha estiver interrompida pelo ataque, a etiqueta também indica Em combate.

- Cliques nos 5% finais de um trecho encaixam a ordem no centro da província, permitindo ocupar o destino quando as regras de conquista forem atendidas.

- Removida a estrada direta entre a Malásia (Bornéu) e a Tailândia. As demais conexões continuam disponíveis.

- O anel de alcance de voo fica centrado na base de decolagem durante a missão. A cobertura dos sensores continua acompanhando a aeronave.

- Aeronaves podem voar até um ponto livre em linha reta e retornar à base. Mover perto do centro de uma base aliada continua transferindo o esquadrão. Reconhecimento pode patrulhar o ponto clicado. A ordem valida alcance e reserva de combustível.

- No voo livre, o sprite aponta para as coordenadas reais do trecho de ida ou retorno e usa o ângulo disponível mais próximo.

- Ataque, reconhecimento e patrulha aérea reservam QAV para até 20 minutos reais em 1×, incluindo o retorno. Mudanças de rumo em voo usam o saldo da mesma saída. Patrulhas repetem depois do reabastecimento e aceitam vários pontos pelo botão Rota. Parar cancela a ordem e manda retornar à base.
- O limite de refino passou de 50 para 100 barris por ciclo, com o mesmo rendimento por barril.

- Com uma aeronave selecionada, um clique no mapa inicia patrulha naquele ponto. Ataques exigem selecionar o modo Atacar.

- Limite de refino elevado para 1.000 barris por ciclo para testar a oferta de QAV, com o mesmo rendimento por barril.

- O radar aéreo usa a distância até a posição do alvo. Aviões identificam contatos aéreos e mostram apenas um ponto anônimo para forças de superfície. Aeronaves com perfil Voo baixo identificam também forças de superfície em seu alcance. O perfil é editável no painel de tropas.

- Na patrulha aérea, o círculo de interceptação fica no ponto da missão e o radar acompanha a órbita da aeronave. Cliente e servidor calculam a posição da órbita pelo mesmo tick.

- Aeronaves em órbita não contam como forças paradas no solo para revelar tropas ou marcar combate terrestre na província.

- Aeronaves em patrulha podem receber a ordem Atacar na própria província sobrevoada. A nova rota parte da posição do avião na órbita.

- A Central de Eventos mostra a unidade abatida, o exército atingido e o HP efetivamente perdido no golpe final. Contatos ocultos continuam anônimos. O log combat em nível debug registra também ataques sem baixa e a origem do dano.

- A patrulha aérea agressiva dispara rajadas contra forças de superfície detectadas dentro do alcance de ataque e radar. O disparo sai da posição atual da aeronave, usa a cadência da unidade e causa dano no impacto.

- Desvios de voo respeitam a distância máxima à base de decolagem. A órbita diminui perto da borda para permanecer dentro do alcance.

- Rajadas aéreas que causam dano sem abater a unidade agora mostram o HP perdido na Central de Eventos.

- Cenários aceitam starting_unit_models com IDs do catálogo para criar modelos específicos nas tropas iniciais da capital, junto com as categorias de starting_units.

- O painel de tropas permite escolher o país e salvar as quantidades iniciais de categorias e modelos do catálogo para partidas novas do cenário mundial.

- O seletor de países mostra a imagem da bandeira antes de cada nome na lista e no campo selecionado.

- Partidas novas distribuem um estoque inicial configurável de 10.000 em dinheiro, 1.500 em minério e 2.000 barris de petróleo bruto por país.

- Países de uma província recebem no início a diferença positiva de cinco horas de renda líquida em 1×, calculada por recurso em relação à mediana dos países com várias províncias.

- Reajustadas as estradas Suécia–Finlândia e Chile–Peru para cruzarem a fronteira por terra, com distância recalculada e traçado usado pelos marcadores e pela mira de parada. Removidas as estradas diretas Bornéu–Singapura e Nunavut–Québec que atravessavam o mar.

- Removida a estrada direta Finlândia–Noruega. O caminho terrestre entre elas passa pela Suécia.

## 10/12/2026 — Entroncamentos terrestres

- O gerador verifica o mapa inteiro e conecta as estradas nos cruzamentos em terra. O mapa mundial atual ganhou 41 entroncamentos, incluindo conexões em rotas ligadas ao Chile.
- A tropa pode mudar de estrada no cruzamento e continuar até um ponto do outro trecho. Os entroncamentos não têm dono, renda ou pontos de vitória.


## 10/12/2026 - Modelos e atributos das tropas

- Tropas genericas usam o simbolo da categoria. O sprite de um modelo exige um vinculo explicito com ele.
- O tanque inicial da Suecia usa o Carro de Combate Medio e seus atributos. A ficha do exercito usa os atributos dos modelos vinculados.

## 10/12/2026 — Modelos do catálogo nas tropas iniciais e na produção

- Os 50 países usam modelos do catálogo nas tropas iniciais. As quantidades e categorias foram mantidas.
- O painel de tropas iniciais, a produção do jogador e a produção dos bots selecionam modelos do catálogo.

## 10/12/2026 — Combate ao inverter uma rota

- Tropas entre pontos de uma estrada não sofrem combate de contato na província de referência ao inverter ou alterar a rota.
- O encontro de tropas inimigas na mesma estrada continua iniciando combate.

## 10/12/2026 — Direção do navio de transporte

- O navio usa a direção da saída marítima durante o embarque e a da chegada durante o desembarque.
- O catálogo inclui a revisão dos sprites para que, ao recarregar o jogo, as imagens editadas no painel sejam pedidas com uma URL atualizada.

## 10/12/2026 — Composição inicial compartilhada pelo painel

- O cenário Brasil × Argentina carrega a composição inicial de cada país salva no painel, como no cenário mundial. Alterações e listas vazias valem a partir da próxima partida.

## 11/12/2026 — Helicóptero e base aérea iniciais

- Cada país começa com um UH-15 Super Cougar adicional nas novas partidas. A base aérea é criada na capital pelo cenário ao iniciar com uma aeronave.

- No cenário Brasil × Argentina, a base aérea e o helicóptero ficam no Distrito Federal (Brasília) e em Ciudad de Buenos Aires. No cenário mundial, a França usa a província da França metropolitana. Países de província única usam essa província.

## 11/12/2026 — Consumo fracionário de combustível

- O painel aceita consumo em L/km com até três casas decimais. A Infantaria Motorizada Brasileira usa 0,25 L/km nas partidas novas. O motor acumula os mililitros de deslocamento sem perder as frações entre trechos.

## 11/12/2026 — Visibilidade de invasores na fronteira

- Tropas em estradas terrestres são reveladas pelo território que ocupam ao cruzar a fronteira do mapa. O servidor usa o traçado da estrada e os polígonos das províncias. Visão e reconhecimento continuam podendo detectar tropas do outro lado.

## 11/12/2026 — Balanceamento dos custos das tropas

- Os custos de aquisição do catálogo foram rebalanceados com valores reais de 2026 como referência para a economia do jogo.

## 11/12/2026 — Construções conquistadas

- As construções passam para o novo dono e perdem 25% da vida máxima a cada conquista. Uma construção é destruída quando seu HP chega a zero.
- Um míssil tático que atinge diretamente uma província hostil danifica suas construções. O combate entre tropas não causa dano estrutural.

## 11/12/2026 — Aeronaves pousadas

- Helicópteros e aviões pousados podem receber dano e ser destruídos, mas não contra-atacam. As defesas de outras unidades continuam funcionando.

## 12/12/2026 — Bombardeio aéreo e fábrica de munições

- O B-2 estreia com raio de bombardeio de 25 km. O painel permite habilitar a função e ajustar o raio de cada aeronave. A missão atinge forças hostis de superfície no raio e retorna à base.
- As pesquisas de bombas aéreas e mísseis táticos liberam a produção correspondente na Fábrica de Munições. Cada aeronave usa uma bomba ao decolar em missão de bombardeio e cada lançamento tático usa um míssil.

- Bombardeio causa 60 HP de dano por bomba a cada construção inimiga no raio, medido até o ponto da província.

- Painel administrativo organizado por catálogo, cadastro e tropas por país, com edição direta de visual e atributos e registro do último salvamento no navegador.

- Ajustado o custo de produção do B-2 Spirit para 2,4 bilhões em dinheiro do jogo.

- Adicionado treinador offline em Python com simulação Rust, métricas por época e perfil JSON. A aba Bots associa um perfil treinado a um país e cenário para as próximas partidas.

- Aba Bots inicia e cancela treinamento offline, mostra progresso por época e validação, e permite selecionar ou baixar o perfil gerado.

- Treinamento pode partir de um perfil JSON existente ou do último resultado do painel. Os campos de treino explicam o efeito de cada parâmetro ao passar o mouse ou focar com o teclado.

- A tabela de treino mostra a velocidade equivalente de cada época, calculada com os ticks efetivamente simulados e o tempo real daquela época.

- O treino mostra a estratégia do melhor perfil por época e na validação, incluindo tropas produzidas, alvos, ordens e motivos de recusa por partida.

- O bot usa a validação oficial de autonomia, tempo de voo, combustível e bases ao ordenar patrulhas e transferências. O relatório de treino destaca vitórias declaradas e partidas encerradas pelo limite de ticks.

- O HUD mostra o tempo real acumulado da partida, separado da velocidade e dos ticks. O relatório do treinador também mostra tempo real por simulação.

- O relatório de treino exibe o tempo dentro do jogo por partida e a média até a vitória declarada, sem contar as partidas interrompidas no limite de ticks.

- O relatório de treino apresenta o tempo real em horas, minutos e segundos nas partidas e na tabela de épocas.

- O treino compara o perfil de entrada com o perfil final contra o bot padrão na mesma validação, destacando vitórias declaradas, placar e tempo para vencer.

- Durante o combate, o recuo terrestre pode seguir para outra província própria vizinha, desde que tenha rota direta compatível e esteja livre de inimigos.

- O duelo Brasil × Argentina usa uma meta de 59 PV. O relatório final indica se a meta foi atingida ou se os adversários foram eliminados.

- O bot chefe compara alvos visíveis, composição da força, requisitos, produção, custo e combustível ao recrutar. Também pode ordenar interceptação e bombardeio com a aeronave e os recursos adequados.

- O chefe calcula litros restantes nas rotas e reserva combustível de aviação para patrulhas. O treino ajusta margem de reserva terrestre, margem de QAV e prioridade de receita dos derivados.

- O relatório de cada época mostra todos os candidatos, pesos alterados, comparação com o perfil de entrada, resultado por lado e qual perfil foi selecionado.

## 13/12/2026 — Edição de rotas terrestres

- A rota da tropa selecionada destaca as províncias intermediárias com círculos claros.
- Em **Editar rota**, é possível arrastar um ponto ou trecho até outra província ou cruzamento terrestre e conferir a previsão de chegada antes de aplicar.
- O destino e o trecho já iniciado são preservados. Alterações concorrentes na rota invalidam a edição.


## 13/12/2026 — Renderização do mapa limitada à área visível

- O cliente desenha marcadores de tropas, contatos de radar e rotas que alcançam a área visível do mapa, com folga nas bordas.
- Radares e rotas que cruzam a área continuam aparecendo mesmo com a tropa fora da tela. A filtragem é visual e mantém os dados da visão compartilhada e os comandos disponíveis.

## 13/12/2026 — Reconhecimento e suprimento no treino do chefe

- O chefe estima se uma conquista pode cortar o suprimento de tropas inimigas identificadas. O peso dessa prioridade pode evoluir com o treino.
- Aeronaves de voo baixo podem reconhecer diferentes pontos da frente e dos caminhos das tropas. As missões usam a validação de alcance, base e combustível do jogo.
- O painel registra os locais de reconhecimento e as unidades inimigas que passaram a ficar sem suprimento após uma conquista.


## 13/12/2026 — Resultados das missões aéreas do chefe

- O motor registra dano causado e recebido pela aviação do chefe, QAV reservado e devolvido e unidades inimigas identificadas pelos sensores aéreos próprios.
- O treinador exibe os totais da aviação por partida. O chefe considera as perdas observadas ao escolher os próximos pontos de reconhecimento.


## 13/12/2026 — Duelo Chefe × Chefe

- A aba Bots aceita dois perfis exportados e compara os dois em duas partidas com a mesma semente, trocando Brasil e Argentina na revanche.
- O placar informa os PV de cada perfil, o tempo simulado e se o jogo declarou um vencedor ou terminou no limite de ticks.


## 13/12/2026 — Critérios de desempate dos perfis de chefe

- Treino, validação e duelo comparam vitórias declaradas, margem de PV, tempo de vitória comparável e saldo de HP restante, nessa ordem.
- No treino e na validação, o tempo só entra quando os perfis venceram pelo mesmo lado e com a mesma semente. No duelo, compara a vitória e a revanche quando os dois venceram pelo mesmo país.

## 14/12/2026 — Treino especializado por país

- A aba Bots pode especializar um perfil no Brasil ou na Argentina. Os candidatos jogam só pelo país escolhido contra os pesos do perfil base.
- A validação compara o candidato e o perfil inicial no mesmo lado, contra o mesmo adversário e com sementes reservadas para essa etapa. Cada especialista tem seu próprio arquivo JSON.


## 14/12/2026 — Operações especiais e mísseis no mapa

- O Exocet AM39 foi registrado em Operações especiais para uso visual, sem entrada na produção de tropas.
- O míssil tático existente pode usar o sprite direcional durante o voo.
- O painel de atributos permite habilitar o disparo por modelo. Aeronaves disparam em voo e lançadores terrestres ou navais disparam parados. O motor valida alvo, alcance, pesquisa e estoque.

## 14/12/2026 — Configuração e alvo dos mísseis guiados

- Objetos especiais têm atributos de velocidade, dano em HP e raio de dano em quilômetros no painel.
- O disparo por aeronave ou lançador usa uma tropa inimiga visível como alvo. O impacto acompanha a tropa selecionada e aplica o raio configurado a outras tropas hostis próximas.
- Lançamentos de instalações continuam mirando a província.

- A mira do míssil guiado acompanha a posição da tropa inimiga sob o cursor e desaparece quando ela deixa de ser alvo.

- A mira verde de alvo válido aparece na frente do sprite da tropa.

- Ao perder a trava do alvo, o míssil cai no último ponto observado e só atinge forças hostis dentro do raio.

- Selecionar uma tropa deixa o mapa em modo de seleção. Prévia e ordens de movimento exigem o comando Mover, inclusive para aeronaves.

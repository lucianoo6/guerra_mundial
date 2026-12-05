# Melhorias

Este arquivo registra as correções aplicadas ao projeto, com uma descrição simples do comportamento alterado.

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

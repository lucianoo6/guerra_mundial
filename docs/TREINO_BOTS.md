# Treino de bot chefe

Use Python 3.10+ e o toolchain Rust do projeto. Rode os comandos na raiz do checkout que executa o servidor.

```powershell
cargo build --release -p server --bin bot_sim
python tools/train_bot.py --simulator target/release/bot_sim.exe --name "Chefe Argentina" --output boss-policy.json
```

O simulador usa o motor do jogo e as tropas cadastradas no Teatro Sul-Americano. Não precisa abrir o jogo nem iniciar o servidor. Em cada época, o Python compara pesos candidatos para expansão, preferência por território inimigo, penalidade por distância e força mínima para atacar. Cada candidato joga com os dois países contra o bot padrão. O chefe avalia forças inimigas com a visão filtrada do jogador.

O terminal mostra o total de partidas, vitórias, empates, derrotas, saldo médio de PV e tempo decorrido. Quando a partida termina pelo limite de ticks do treino, o placar de PV decide o resultado daquela simulação. A última avaliação usa sementes separadas e pode usar um limite maior. Os resultados de validação vão no mesmo JSON que os pesos.

Use as opções `--epochs`, `--population`, `--pairs`, `--ticks` e `--validation-ticks` para regular o tamanho do treino. A primeira versão ajusta a escolha de alvos terrestres. Economia, pesquisa, produção e demais decisões usam a lógica existente. A validação mede o confronto Brasil e Argentina, mesmo se o perfil for ativado em outro país ou cenário.

No painel **Arsenal → Bots**, escolha o cenário e o país, selecione o JSON exportado e clique em **Ativar chefe**. O país escolhido entra como bot nas próximas partidas daquele cenário. Um humano ainda pode assumir a vaga pelo lobby. O botão **Desativar chefe** remove o vínculo de partidas futuras.

A configuração local fica em `data/boss-profile.local.json`. Em um ambiente com PostgreSQL, as partidas continuam usando o armazenamento configurado. O vínculo administrativo ainda é um arquivo local. Defina `BOSS_PROFILE_PATH` num volume gravável e persistente quando necessário.

## Treinar pelo Arsenal

Abra **Bots → Treinar bot**, escolha os parâmetros e clique em **Iniciar treino**. O painel mostra o progresso por época e a validação separada. Use **Selecionar perfil treinado** para levar o resultado ao formulário de ativação acima ou **Baixar JSON** para guardar o perfil. **Cancelar** encerra a simulação em andamento.

O servidor executa um treino por vez e usa um processo simulador por treino. No Windows, o treinador é iniciado em prioridade abaixo da normal. O relatório mais recente concluído, cancelado ou com erro fica salvo junto à configuração de bots em bot-training.local.json. Os dados parciais de uma execução ativa não são retomados após reiniciar o servidor.

Para habilitar o botão, instale Python 3.10+ e compile os binários server e bot_sim. O servidor procura bot_sim ao lado do próprio executável, ou no caminho em BOT_TRAIN_SIMULATOR. Use BOT_TRAIN_PYTHON para apontar para um Python fora do PATH. Inicie o servidor na raiz do checkout para que ele encontre tools/train_bot.py e os dados. Sem ADMIN_TOKEN, o endpoint de treino aceita apenas conexões de loopback.

Para continuar um perfil, selecione o JSON no formulário superior ou use o último treino concluído. Em **Perfil inicial**, escolha a origem e clique em **Continuar treino deste perfil**. As épocas informadas são adicionais e o relatório mede somente a nova execução. No terminal, o equivalente é passar --resume caminho/do/perfil.json.

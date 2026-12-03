# Backup e Recuperação de Desastres (A5)

Este guia descreve como fazer backups periódicos das partidas/contas e como recuperar o serviço após perda total do banco de dados ou disco.

## 1. Gerar backup

### Modo arquivo local (`data/saves`)
```bash
python3 tools/backup_restore.py backup --saves data/saves --out backups
```
Gera `backups/guerra_files_<TIMESTAMP>.tar.gz` e o arquivo `.sha256` correspondente.

### Modo PostgreSQL (`DATABASE_URL`)
```bash
python3 tools/backup_restore.py backup \
  --database-url "postgres://guerra:SENHA@localhost:5432/guerra" \
  --out backups
```
Executa `pg_dump --format=custom --compress=9` e grava o checksum `.sha256`.

### Agendamento recomendado (produção)
- Linux (`cron`): rodar a cada 1 hora e copiar `backups/` para armazenamento externo (S3/R2/Backblaze) com retenção de 14 dias.
  ```cron
  0 * * * * cd /opt/guerra-mundial && python3 tools/backup_restore.py backup --out /var/backups/guerra
  ```

## 2. Procedimento de recuperação ("banco perdido")

1. **Pare o servidor** (se ainda estiver ativo) para evitar escrita concorrente:
   ```bash
   docker compose stop server
   ```
2. **Recrie o banco vazio** (se estiver usando PostgreSQL):
   ```bash
   docker compose up -d postgres
   ```
3. **Valide o checksum e restaure o backup mais recente**:
   - Modo arquivo local:
     ```bash
     python3 tools/backup_restore.py restore \
       --archive backups/guerra_files_<TIMESTAMP>.tar.gz \
       --saves data/saves
     ```
   - Modo PostgreSQL:
     ```bash
     python3 tools/backup_restore.py restore \
       --archive backups/guerra_pg_<TIMESTAMP>.dump \
       --database-url "postgres://guerra:SENHA@localhost:5432/guerra"
     ```
4. **Suba o servidor novamente**:
   ```bash
   docker compose up -d server
   ```
5. **Verifique a saúde e as partidas restauradas**:
   ```bash
   curl http://localhost:3000/health
   curl http://localhost:3000/api/matches
   ```
   O servidor aplica automaticamente migrações de schema (`schema_version`) e retoma cada partida do último tick salvo.

## 3. Teste automatizado de recuperação

Para validar o fluxo de perda + restauração sem afetar dados reais:
```bash
python3 tools/backup_restore.py self-test
```

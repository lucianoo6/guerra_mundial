#!/usr/bin/env python3
"""Rotina de backup e recuperação do Guerra Mundial (A5).

Suporta persistência em disco (`data/saves`) via tar.gz + SHA-256 e PostgreSQL via
`pg_dump`/`pg_restore` quando `--database-url` (ou `DATABASE_URL`) é informado.

Uso:
  python3 tools/backup_restore.py backup  --saves data/saves --out backups
  python3 tools/backup_restore.py restore --archive backups/guerra_....tar.gz --saves data/saves
  python3 tools/backup_restore.py backup  --database-url postgres://... --out backups
  python3 tools/backup_restore.py restore --archive backups/guerra_....dump --database-url postgres://...
  python3 tools/backup_restore.py self-test
"""
import argparse
import datetime
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def write_checksum(archive: Path) -> Path:
    digest = sha256_file(archive)
    ck = archive.with_suffix(archive.suffix + ".sha256")
    ck.write_text(f"{digest}  {archive.name}\n", encoding="utf-8")
    return ck


def verify_checksum(archive: Path, allow_missing: bool = False) -> None:
    ck = archive.with_suffix(archive.suffix + ".sha256")
    if not ck.exists():
        if allow_missing:
            print(f"Aviso: arquivo de checksum {ck.name} ausente; prosseguindo por --allow-missing-checksum.")
            return
        raise RuntimeError(f"Arquivo de checksum ausente: {ck.name}")
    parts = ck.read_text(encoding="utf-8").strip().split()
    if not parts:
        raise RuntimeError(f"Arquivo de checksum vazio: {ck.name}")
    expected = parts[0]
    actual = sha256_file(archive)
    if expected != actual:
        raise RuntimeError(f"Checksum divergente! esperado={expected} obtido={actual}")
    print(f"Checksum SHA-256 validado: {actual[:16]}...")


def backup_files(saves_dir: Path, out_dir: Path) -> Path:
    if not saves_dir.exists():
        raise FileNotFoundError(f"Pasta de saves não encontrada: {saves_dir}")
    out_dir.mkdir(parents=True, exist_ok=True)
    ts = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    archive = out_dir / f"guerra_files_{ts}.tar.gz"
    with tarfile.open(archive, "w:gz") as tar:
        tar.add(saves_dir, arcname="saves")
    ck = write_checksum(archive)
    print(f"Backup criado: {archive} ({archive.stat().st_size} bytes) | checksum: {ck.name}")
    return archive


def restore_files(archive: Path, saves_dir: Path, allow_missing_checksum: bool = False) -> None:
    verify_checksum(archive, allow_missing=allow_missing_checksum)
    saves_dir.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=saves_dir.parent) as tmp:
        tmp_path = Path(tmp).resolve()
        with tarfile.open(archive, "r:gz") as tar:
            # Proteção estrita contra path traversal, symlinks e hardlinks antes de extrair.
            for member in tar.getmembers():
                if member.issym() or member.islnk() or member.isdev():
                    raise RuntimeError(f"Entrada não permitida (link/dispositivo) no backup: {member.name}")
                target = (tmp_path / member.name).resolve()
                if not target.is_relative_to(tmp_path):
                    raise RuntimeError(f"Entrada insegura no backup: {member.name}")
            tar.extractall(tmp_path, filter="data")
        extracted = tmp_path / "saves"
        if not extracted.exists() or not extracted.is_dir():
            raise RuntimeError("Backup não contém diretório raiz 'saves/'")

        # Só substitui o diretório ativo após extração e validação 100% bem-sucedidas.
        backup_old = tmp_path / "saves_previous"
        if saves_dir.exists():
            shutil.move(str(saves_dir), str(backup_old))
        try:
            shutil.move(str(extracted), str(saves_dir))
        except Exception:
            if backup_old.exists() and not saves_dir.exists():
                shutil.move(str(backup_old), str(saves_dir))
            raise
    print(f"Backup restaurado em {saves_dir.resolve()}")


def _pg_env_and_url(db_url: str) -> tuple[dict[str, str], str]:
    """Remove senha da URL passada via argv e injeta em PGPASSWORD para não vazar na tabela de processos."""
    from urllib.parse import urlparse, urlunparse, unquote

    env = os.environ.copy()
    parsed = urlparse(db_url)
    if parsed.password:
        env["PGPASSWORD"] = unquote(parsed.password)
        host = parsed.hostname or ""
        port = f":{parsed.port}" if parsed.port else ""
        user = f"{parsed.username}@" if parsed.username else ""
        netloc = f"{user}{host}{port}"
        clean_url = urlunparse(parsed._replace(netloc=netloc))
        return env, clean_url
    return env, db_url


def backup_postgres(db_url: str, out_dir: Path) -> Path:
    out_dir.mkdir(parents=True, exist_ok=True)
    ts = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    archive = out_dir / f"guerra_pg_{ts}.dump"
    env, clean_url = _pg_env_and_url(db_url)
    cmd = ["pg_dump", "--format=custom", "--compress=9", "--file", str(archive), "--", clean_url]
    subprocess.run(cmd, env=env, check=True)
    ck = write_checksum(archive)
    print(f"Backup PostgreSQL criado: {archive} | checksum: {ck.name}")
    return archive


def restore_postgres(archive: Path, db_url: str, allow_missing_checksum: bool = False) -> None:
    verify_checksum(archive, allow_missing=allow_missing_checksum)
    env, clean_url = _pg_env_and_url(db_url)
    cmd = ["pg_restore", "--clean", "--if-exists", "--no-owner", "--dbname", clean_url, "--", str(archive)]
    subprocess.run(cmd, env=env, check=True)
    print("Backup PostgreSQL restaurado com sucesso.")


def self_test() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        saves = root / "saves"
        (saves / "matches").mkdir(parents=True)
        sample = {"schema_version": 2, "id": "dr-test", "name": "Recuperacao", "state": {"tick": 42}}
        (saves / "matches" / "dr-test.json").write_text(json.dumps(sample), encoding="utf-8")
        (saves / "accounts.json").write_text('{"accounts":{},"sessions":{}}', encoding="utf-8")

        archive = backup_files(saves, root / "backups")

        # Simula perda total do diretório de saves.
        shutil.rmtree(saves)
        assert not saves.exists()

        # Restaura e valida integridade.
        restore_files(archive, saves)
        restored = json.loads((saves / "matches" / "dr-test.json").read_text(encoding="utf-8"))
        assert restored == sample, restored
        assert (saves / "accounts.json").exists()
        print("SELF-TEST DE BACKUP E RECUPERACAO: OK")


def main() -> int:
    ap = argparse.ArgumentParser(description="Backup e restauração do Guerra Mundial")
    sub = ap.add_subparsers(dest="cmd", required=True)

    b = sub.add_parser("backup", help="Cria um backup com checksum SHA-256")
    b.add_argument("--saves", default="data/saves", help="Pasta de saves em disco")
    b.add_argument("--database-url", default=os.environ.get("DATABASE_URL", ""), help="URL PostgreSQL")
    b.add_argument("--out", default="backups", help="Pasta de destino dos backups")

    r = sub.add_parser("restore", help="Valida checksum e restaura um backup")
    r.add_argument("--archive", required=True, help="Arquivo .tar.gz ou .dump")
    r.add_argument("--saves", default="data/saves", help="Pasta de destino (modo arquivo)")
    r.add_argument("--database-url", default=os.environ.get("DATABASE_URL", ""), help="URL PostgreSQL")

    sub.add_parser("self-test", help="Executa teste automatizado de perda e restauração")

    args = ap.parse_args()
    if args.cmd == "self-test":
        self_test()
        return 0
    if args.cmd == "backup":
        if args.database_url:
            backup_postgres(args.database_url, Path(args.out))
        else:
            backup_files(Path(args.saves), Path(args.out))
        return 0
    if args.cmd == "restore":
        if args.database_url:
            restore_postgres(Path(args.archive), args.database_url)
        else:
            restore_files(Path(args.archive), Path(args.saves))
        return 0
    return 1


if __name__ == "__main__":
    sys.exit(main())

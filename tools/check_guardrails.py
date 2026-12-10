#!/usr/bin/env python3
"""Verifica as regras automáticas do AGENTS.md (marcadas com 🔒).

Uso: python3 tools/check_guardrails.py   (a partir de qualquer diretório)
Sai com código 1 e lista cada violação quando alguma regra é quebrada.
Os limites ficam em tools/guardrails.json.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONFIG_PATH = ROOT / "tools" / "guardrails.json"
INDEX_HTML = ROOT / "client" / "index.html"
CLIENT_PAGE_RS = ROOT / "server" / "src" / "client_page.rs"

# Padrão proibido -> motivo. Aplicados conforme o tipo de arquivo.
FORBIDDEN_JS = {
    re.compile(r"\bconsole\.(log|debug)\s*\("): "console.log/console.debug no cliente",
    re.compile(r"^\s*debugger\s*;?\s*$", re.M): "debugger no cliente",
}
FORBIDDEN_RUST = {
    re.compile(r"\bdbg!\s*\("): "dbg! esquecido",
    re.compile(r"\btodo!\s*\("): "todo! (código incompleto)",
    re.compile(r"\bunimplemented!\s*\("): "unimplemented! (código incompleto)",
}
FORBIDDEN_GAME_CORE = {
    re.compile(r"\be?println!\s*\("): "println!/eprintln! no game-core (motor puro, sem I/O)",
}
INLINE_HANDLER = re.compile(r"\son[a-z]+\s*=\s*\"[^\"]*\"", re.I)
# Único handler inline consolidado no modelo: botão de fechar modal.
ALLOWED_INLINE_HANDLER = re.compile(r"onclick=\"closeModal\('[A-Za-z0-9_-]+'\)\"")
MARKER_LINE =re.compile(r"^(//@include js/\S+\.js|/\*@include css/\S+\.css\*/)$")


def rel(path: Path) -> str:
    return path.relative_to(ROOT).as_posix()


def source_files(config: dict) -> list[Path]:
    extensions = set(config["source_extensions"])
    excluded_dirs = config["excluded_dirs"]
    excluded_files = set(config["excluded_files"])
    found: set[Path] = set()
    for root in config["source_roots"]:
        for path in (ROOT / root).rglob("*"):
            if not path.is_file() or path.suffix not in extensions:
                continue
            relative = rel(path)
            parts = relative.split("/")
            if path.name in excluded_files:
                continue
            if any(d in parts or relative.startswith(d + "/") for d in excluded_dirs):
                continue
            found.add(path)
    return sorted(found)


def check_file_sizes(config: dict, files: list[Path]) -> list[str]:
    errors = []
    max_lines = config["max_lines"]
    ceilings = config["oversized_files"]
    for path in files:
        relative = rel(path)
        lines = len(path.read_text(encoding="utf-8").splitlines())
        limit = ceilings.get(relative, max_lines)
        if lines > limit:
            kind = "teto congelado" if relative in ceilings else "teto"
            errors.append(
                f"{relative}: {lines} linhas > {kind} {limit}. "
                "Extraia um módulo em vez de crescer o arquivo (AGENTS.md §7)."
            )
    for relative in ceilings:
        if not (ROOT / relative).is_file():
            errors.append(f"tools/guardrails.json cita arquivo inexistente: {relative}")
    return errors


def check_forbidden_patterns(files: list[Path]) -> list[str]:
    errors = []
    for path in files:
        relative = rel(path)
        rules: dict = {}
        if path.suffix == ".js" and relative.startswith("client/"):
            rules = FORBIDDEN_JS
        elif path.suffix == ".rs":
            rules = dict(FORBIDDEN_RUST)
            if relative.startswith("game-core/"):
                rules.update(FORBIDDEN_GAME_CORE)
        if not rules:
            continue
        text = path.read_text(encoding="utf-8")
        for pattern, reason in rules.items():
            for match in pattern.finditer(text):
                line = text.count("\n", 0, match.start()) + 1
                errors.append(f"{relative}:{line}: {reason}")
    return errors


def inline_blocks(html: str) -> list[tuple[str, int, list[str]]]:
    """Blocos <style> e <script> sem src: (tag, linha inicial, linhas internas)."""
    blocks = []
    opener = re.compile(r"<(style|script)(\s[^>]*)?>", re.I)
    for match in opener.finditer(html):
        tag, attrs = match.group(1).lower(), match.group(2) or ""
        if tag == "script" and "src=" in attrs.lower():
            continue
        end = html.find(f"</{tag}>", match.end())
        body = html[match.end() : end if end != -1 else len(html)]
        start_line = html.count("\n", 0, match.start()) + 1
        blocks.append((tag, start_line, body.splitlines()))
    return blocks


def check_index_template() -> list[str]:
    errors = []
    html = INDEX_HTML.read_text(encoding="utf-8")
    for tag, start_line, lines in inline_blocks(html):
        for offset, line in enumerate(lines):
            stripped = line.strip()
            if stripped and not MARKER_LINE.match(stripped):
                errors.append(
                    f"client/index.html:{start_line + offset}: código inline em <{tag}>; "
                    "mova para client/css ou client/js (AGENTS.md §5)"
                )
    for match in INLINE_HANDLER.finditer(html):
        if ALLOWED_INLINE_HANDLER.fullmatch(match.group(0).strip()):
            continue
        line = html.count("\n", 0, match.start()) + 1
        errors.append(
            f"client/index.html:{line}: handler inline {match.group(0).strip()!r}; "
            "registre o evento em client/js (só closeModal('id') é aceito inline)"
        )
    return errors


def check_client_parts() -> list[str]:
    errors = []
    html = INDEX_HTML.read_text(encoding="utf-8")
    registered = set(re.findall(r'"((?:css|js)/[^"]+)"', CLIENT_PAGE_RS.read_text(encoding="utf-8")))
    for folder in ("css", "js"):
        for path in sorted((ROOT / "client" / folder).glob(f"*.{folder}")):
            part = f"{folder}/{path.name}"
            if part not in registered:
                errors.append(f"client/{part}: não registrado em PARTS (server/src/client_page.rs)")
            markers = len(re.findall(rf"@include {re.escape(part)}\b", html))
            if markers != 1:
                errors.append(f"client/{part}: {markers} marcadores no index.html (esperado 1)")
        included = re.findall(rf"@include ({folder}/[^\s*]+)", html)
        if included != sorted(included):
            errors.append(
                f"client/index.html: marcadores de {folder}/ fora da ordem dos nomes; "
                "a ordem NN-* dos arquivos é a ordem de execução (AGENTS.md §5)"
            )
    return errors


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    config = json.loads(CONFIG_PATH.read_text(encoding="utf-8"))
    files = source_files(config)
    errors = (
        check_file_sizes(config, files)
        + check_forbidden_patterns(files)
        + check_index_template()
        + check_client_parts()
    )
    if errors:
        print(f"Guardrails: {len(errors)} violação(ões) — ver AGENTS.md\n")
        for error in errors:
            print(f"  - {error}")
        return 1
    print(f"Guardrails OK ({len(files)} arquivos-fonte verificados).")
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Claude Code PreToolUse hook: block AI edits and generation commands for Drizzle migrations.

Reads the hook payload on stdin. Exit 2 blocks the tool call and feeds stderr back to Claude.
"""

from __future__ import annotations

import json
import re
import sys

MIGRATIONS_SEGMENT = "/drizzle/migrations"
DENY_MESSAGE = (
    "Drizzle migrations are read-only for AI assistants. "
    "Edit schema in src/packages/database/src/schema/, then run "
    "`make migrations name=<name>` manually after review."
)
DENY_SHELL_MESSAGE = (
    "Do not run migration generation commands or shell commands touching "
    "drizzle/migrations. Tell the user to run `make migrations name=<name>` manually."
)

MIGRATION_SHELL_PATTERNS = (
    re.compile(r"\bmake\s+migrations\b"),
    re.compile(r"\bdrizzle-kit\s+generate\b"),
    re.compile(r"\bbun\b[^\n]*\bdrizzle-kit\b[^\n]*\bgenerate\b"),
    re.compile(r"\bbun\s+run\b[^\n]*@ndb/database\b[^\n]*\bgenerate\b"),
)

FILE_WRITE_TOOLS = {"Write", "Edit", "MultiEdit", "NotebookEdit"}


def is_migration_path(path: str) -> bool:
    if not path:
        return False
    normalized = path.replace("\\", "/")
    return MIGRATIONS_SEGMENT in normalized or normalized.startswith(
        "drizzle/migrations"
    )


def matches_migration_shell_command(command: str) -> bool:
    return any(pattern.search(command) for pattern in MIGRATION_SHELL_PATTERNS)


def deny(message: str) -> None:
    print(message, file=sys.stderr)
    sys.exit(2)


def main() -> None:
    try:
        data = json.load(sys.stdin)
    except json.JSONDecodeError:
        sys.exit(0)

    tool_name = data.get("tool_name", "")
    tool_input = data.get("tool_input") or {}
    if not isinstance(tool_input, dict):
        sys.exit(0)

    if tool_name in FILE_WRITE_TOOLS:
        path = tool_input.get("file_path") or tool_input.get("notebook_path") or ""
        if is_migration_path(path):
            deny(DENY_MESSAGE)

    if tool_name == "Bash":
        command = tool_input.get("command", "")
        if matches_migration_shell_command(command) or is_migration_path(command):
            deny(DENY_SHELL_MESSAGE)

    sys.exit(0)


if __name__ == "__main__":
    main()

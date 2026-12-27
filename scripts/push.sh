#!/usr/bin/env bash
# Создает репозиторий и загружает каждый файл отдельным коммитом и отдельной отправкой.
# Запуск из корня проекта: bash scripts/push.sh [название]
# Ключ запрашивается при запуске и никуда не записывается.
set -euo pipefail

name="${1:-quillforge}"
[ -e .git ] && { echo "Папка .git уже есть, скрипт предназначен для первой загрузки"; exit 1; }
if [ -z "${GH_TOKEN:-}" ]; then
  read -rsp "Ключ GitHub: " GH_TOKEN; echo
fi
export GH_TOKEN

api() { printf 'Authorization: Bearer %s' "$GH_TOKEN" | curl -sS --fail-with-body -H @- "$@"; }

if [ -z "${REMOTE:-}" ]; then
  reply=$(api https://api.github.com/user/repos -d "{\"name\":\"$name\",\"private\":true}") || { echo "$reply"; exit 1; }
  REMOTE=$(printf '%s' "$reply" | sed -n 's/.*"clone_url": *"\([^"]*\)".*/\1/p' | head -n 1)
fi

git init -q -b main
git remote add origin "$REMOTE"
helper='!f() { echo username=x-access-token; echo "password=$GH_TOKEN"; }; f'

push_one() {
  git add -- "$1"
  git commit -q -m "Добавить $1"
  git -c credential.helper= -c "credential.helper=$helper" push -q -u origin main
  echo "Загружен $1"
}

# Файл автоматической сборки идет последним: для него ключу нужно право workflow.
workflow=.github/workflows/build.yml
while IFS= read -r -d '' file; do
  [ "$file" = "$workflow" ] || push_one "$file"
done < <(git ls-files -z --others --exclude-standard)
push_one "$workflow" || echo "Не загружен $workflow: дайте ключу право workflow"

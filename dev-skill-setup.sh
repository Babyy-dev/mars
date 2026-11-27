#!/usr/bin/env bash
# Links the repo's skills (.agents/skills/<name>/SKILL.md) into the folder each agent reads.
# Codex and Gemini read .agents/skills themselves; Claude Code and Pi need links.
#   ./dev-skill-setup.sh              ask for each agent that needs links
#   ./dev-skill-setup.sh claude pi    link for these
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

declare -A skill_dir=([claude]=.claude/skills [pi]=.pi/skills)
reads_it_itself=(codex gemini)
skills=(.agents/skills/*/SKILL.md)

link_for() {
  local dir=${skill_dir[$1]} link name made=0
  mkdir -p "$dir"
  for link in "$dir"/*; do
    if [[ -L $link && $(readlink "$link") == ../../.agents/skills/* && ! -e $link ]]; then
      rm "$link"
      echo "  $1: removed $(basename "$link") (gone from .agents/skills)"
    fi
  done
  for name in "${skills[@]}"; do
    [[ -e $name ]] || continue
    name=$(basename "$(dirname "$name")")
    link=$dir/$name
    if [[ -e $link && ! -L $link ]]; then
      echo "  $1: kept your own $link (not a link), $name not linked"
      continue
    fi
    ln -sfn "../../.agents/skills/$name" "$link"
    made=$((made + 1))
  done
  echo "$1: $made skills linked in $dir"
}

chosen=()
if (( $# == 0 )); then
  for agent in claude pi; do
    default=n
    command -v "$agent" >/dev/null && default=y
    read -rp "Link skills for $agent? [$( [[ $default == y ]] && echo Y/n || echo y/N )] " answer
    [[ ${answer:-$default} == [yY]* ]] && chosen+=("$agent")
  done
else
  chosen=("$@")
fi

for agent in "${chosen[@]}"; do
  if [[ -n ${skill_dir[$agent]:-} ]]; then
    link_for "$agent"
  elif [[ " ${reads_it_itself[*]} " == *" $agent "* ]]; then
    echo "$agent: reads .agents/skills itself, nothing to link"
  else
    echo "$agent: unknown (known: ${!skill_dir[*]} ${reads_it_itself[*]})" >&2
    exit 1
  fi
done

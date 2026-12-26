#!/usr/bin/env bash
# Counts what is reported in commands of other people, which have next to no
# secrets. shellclear and gitleaks read the same files when they are installed.
set -euo pipefail

cd "$(dirname "$0")/.."
work=$PWD/target/accuracy
mkdir -p "$work/home" "$work/tldr"
program=${HISTSECRET:-$PWD/target/release/histsecret}
[ -x "$program" ] || cargo build --release --locked

fetch() {
  [ -s "$work/$2" ] || curl -fsSL "$1" -o "$work/$2"
}

fetch https://raw.githubusercontent.com/TellinaTool/nl2bash/d6b9f5bdff45621d190134e31ab63b7bf7002190/data/bash/all.cm nl2bash
fetch https://github.com/tldr-pages/tldr/releases/latest/download/tldr-pages.en.zip tldr.zip
fetch https://zenodo.org/api/records/8136017/files/data.zip/content training.zip

unzip -qo "$work/tldr.zip" -d "$work/tldr"
find "$work/tldr/common" "$work/tldr/linux" "$work/tldr/osx" -name '*.md' -print0 | LC_ALL=C sort -z | xargs -0 cat |
  sed -n 's/^`\(.*\)`$/\1/p' | sed 's/{{\([^{}|]*\)[^{}]*}}/\1/g; s/\[\([^][|]*\)|[^][]*\]/\1/g' > "$work/tldr_history"
unzip -qo "$work/training.zip" -d "$work/training"
find "$work/training" -name '*.json' -print0 | LC_ALL=C sort -z | xargs -0 cat |
  jq -r '.. | objects | select(has("cmd")) | .cmd' 2> /dev/null > "$work/training_history" || true
cp "$work/nl2bash" "$work/nl2bash_history"

for name in nl2bash tldr training; do
  file=$work/${name}_history
  printf '%s: %s commands\n' "$name" "$(wc -l < "$file" | tr -d ' ')"
  HOME=$work/home "$program" find --json --program bash "$file" > "$work/$name.json" 2> /dev/null || true
  printf '  histsecret  %s certain, %s possible\n' \
    "$(jq -s 'map(select(.certain)) | length' "$work/$name.json")" \
    "$(jq -s 'map(select(.certain | not)) | length' "$work/$name.json")"
  if command -v shellclear > /dev/null; then
    HOME=$work/home shellclear find --file "$file" --shell bash --format json > "$work/$name.shellclear" || true
    printf '  shellclear  %s\n' "$(jq '.summary.commands' "$work/$name.shellclear")"
  fi
  if command -v gitleaks > /dev/null; then
    gitleaks dir --no-banner --log-level error --exit-code 0 --report-format json --report-path "$work/$name.gitleaks" "$file"
    printf '  gitleaks    %s\n' "$(jq 'length' "$work/$name.gitleaks")"
  fi
done

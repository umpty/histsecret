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

# The commands in the documents of a repository at one commit.
documents() {
  local name=$1 address=$2 commit=$3
  shift 3
  if [ ! -s "$work/${name}_history" ]; then
    git init -q "$work/$name"
    git -C "$work/$name" sparse-checkout set --no-cone "$@"
    git -C "$work/$name" fetch -q --depth 1 --filter=blob:none "https://github.com/$address" "$commit"
    git -C "$work/$name" -c remote.origin.url="https://github.com/$address" -c remote.origin.promisor=true checkout -q FETCH_HEAD
    find "$work/$name" -path '*/.git' -prune -o -type f -print0 | LC_ALL=C sort -z | xargs -0 cat |
      LC_ALL=C awk -f tests/commands.awk > "$work/${name}_history"
  fi
}

documents aws aws/aws-cli 2c1e118978d07f4fa9ac5306cad9f29c907df6f3 '/awscli/examples/**/*.rst'
documents azure Azure/azure-cli c5ba71e8ca0ca9c8c6365582a9902ac2658daa0c '/src/azure-cli/azure/cli/command_modules/**/_help.py'
documents docker docker/docs 5103ce13ce3cd0bf242f0bc278d2fe2f50e21e60 '/content/**/*.md'
documents google GoogleCloudPlatform/professional-services fbe7e95f05032f9d2840fc6955d71470b2242ede '*.md' '*.sh'
documents helm helm/helm-www 25911ba879bbdc9f5329a2b185d5aa92127290a3 '/docs/**/*.md' '/docs/**/*.mdx'
documents kubernetes kubernetes/website 0efa660f0f281d34ef268eb54c2d8bd5d333a4dd '/content/en/**/*.md'
documents terraform hashicorp/web-unified-docs 9327005dd778fa4541973b72a8fc9d79b8ff4adb '/content/terraform/v1.12.x/**/*.mdx' '/content/terraform-docs-common/**/*.mdx'

for name in nl2bash tldr training aws azure docker google helm kubernetes terraform; do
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

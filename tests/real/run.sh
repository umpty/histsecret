#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."
target="$(uname -m | sed 's/arm64/aarch64/')-unknown-linux-musl"
rustup target add "$target" > /dev/null
messages=$(cargo test --locked --test real --no-run --target "$target" --message-format json)
tests=$(jq -r 'select(.target.name == "real" and .executable != null) | .executable' <<< "$messages")
directory=$PWD/target/$target

apt='export DEBIAN_FRONTEND=noninteractive; apt-get update -qq && apt-get install -y -qq --no-install-recommends'
quiet='> /dev/null 2>&1'
utilities=bsdutils
postgres='mkdir -p /run/pg && chown postgres /run/pg && su postgres -s /bin/sh -c "PATH=$PATH; initdb -A trust /tmp/pg && pg_ctl -D /tmp/pg -w start" > /dev/null'
mysql='mkdir -p /run/mysqld /run/mariadb; chown mysql /run/mysqld /run/mariadb'

run() {
  local image=$1 required=$2 prepare=$3
  shift 3
  echo "== $image: $required"
  docker run --rm --cpus 2 --memory 2g --volume "$directory:$directory:ro" \
    --env THROWN_AWAY=yes --env "REQUIRED=$required" "$@" --entrypoint sh "$image" \
    -c "($prepare) && exec '$tests' --test-threads 1" || failed="$failed $image"
}

failed=
only=${1:-}
wants() { [ -z "$only" ] || [[ $1 == *"$only"* ]]; }

wants ubuntu:22.04 && run ubuntu:22.04 "bash zsh fish python3 sqlite3 redis-cli node less strace" \
  "($apt $utilities strace bash zsh fish python3 sqlite3 redis-server nodejs less) $quiet; redis-server --daemonize yes $quiet" --env REDIS_SERVER=yes
wants debian:12 && run debian:12 "bash zsh fish python3 sqlite3 redis-cli node less strace" \
  "($apt $utilities strace bash zsh fish python3 sqlite3 redis-server nodejs less) $quiet; redis-server --daemonize yes $quiet" --env REDIS_SERVER=yes
wants alpine:edge && run alpine:edge "bash zsh fish python3 sqlite3 valkey-cli node less" \
  "apk add -q bash zsh fish python3 sqlite valkey valkey-cli nodejs less util-linux-misc coreutils; valkey-server --daemonize yes $quiet" --env VALKEY_SERVER=yes
wants almalinux:8 && run almalinux:8 "bash zsh python3 sqlite3 less" \
  "dnf install -y -q zsh python3 sqlite less util-linux $quiet"
wants fedora && run fedora:latest "bash zsh fish python3 sqlite3 node less" \
  "dnf install -y -q zsh fish python3 sqlite nodejs less util-linux-script $quiet || dnf install -y -q zsh fish python3 sqlite nodejs less util-linux $quiet"
for version in 3.2 4.4 5.0 5.3; do
  wants bash && run "bash:$version" bash "apk add -q util-linux coreutils"
done
wants python && run python:3.14-slim python3 "command -v script"
wants postgres && run postgres:14 psql "$postgres" --env PSQL_SERVER=yes
wants postgres && run postgres:17-alpine psql "apk add -q util-linux-misc coreutils; $postgres" --env PSQL_SERVER=yes
wants mariadb && run mariadb:10.11 mariadb \
  "$mysql; mariadb-install-db --auth-root-authentication-method=normal --user=mysql $quiet; (mariadbd-safe --user=mysql $quiet &); until mariadb -e 'select 1' $quiet; do sleep 1; done" --env MARIADB_SERVER=yes
wants mariadb && run mariadb:12 mariadb \
  "$mysql; mariadb-install-db --auth-root-authentication-method=normal --user=mysql $quiet; (mariadbd-safe --user=mysql $quiet &); until mariadb -e 'select 1' $quiet; do sleep 1; done" --env MARIADB_SERVER=yes
wants mysql && run mysql:8.4 mysql \
  "microdnf install -y util-linux $quiet; $mysql; mysqld --initialize-insecure --user=mysql $quiet; (mysqld --user=mysql $quiet &); until mysql -u root -e 'select 1' $quiet; do sleep 1; done" --env MYSQL_SERVER=yes
wants powershell && run mcr.microsoft.com/powershell:lts-debian-12 pwsh "command -v script"

if [ -n "$failed" ]; then
  echo "failed:$failed" >&2
  exit 1
fi

#!/usr/bin/env bash
# Spike 01 ölçüm betiği: bir modu demo ile çalıştırır, sonra boşta ölçer.
# Kullanım: spikes/01-dcomp-pencere/olc.sh <a|b|c> <boşta_sn> <toggles> <interval_ms> [ek argümanlar...]
set -u
mode=$1; idle=$2; toggles=$3; interval=$4; shift 4
extra="$*"
root=$(cd "$(dirname "$0")/../.." && pwd)
exe="$root/target/release/spike-01-dcomp.exe"
meas="$root/target/release/ng-measure.exe"
log=$(mktemp)
"$exe" --mode "$mode" --toggles "$toggles" --interval-ms "$interval" $extra 2>"$log" &
pid=$!
until grep -q "demo bitti" "$log" 2>/dev/null; do
  if ! kill -0 "$pid" 2>/dev/null; then echo "süreç beklenmedik biçimde çıktı"; cat "$log"; exit 1; fi
  sleep 0.5
done
cat "$log"
sleep 5
"$meas" --name spike-01-dcomp.exe --secs "$idle" --scenario "spike 01 mod $mode $extra, boşta"
taskkill //IM spike-01-dcomp.exe //F >/dev/null 2>&1
rm -f "$log"

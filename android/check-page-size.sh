#!/usr/bin/env bash
# Fails if a 64-bit native library in an APK or AAB cannot load on a phone with 16 KB
# memory pages, which Google Play requires.
set -euo pipefail

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
unzip -q "$1" '*.so' -d "$dir"

bad=0
while IFS= read -r lib; do
    while read -r align; do
        if (( align < 16384 )); then
            echo "not 16 KB aligned: ${lib#"$dir"/}"
            bad=1
            break
        fi
    done < <(readelf -lW "$lib" | awk '$1 == "LOAD" { print $NF }')
done < <(find "$dir" -name '*.so')
(( bad == 0 )) && echo "All native libraries are 16 KB aligned."
exit "$bad"

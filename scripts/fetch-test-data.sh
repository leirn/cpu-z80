#!/usr/bin/env bash
# Download the conformance test data into test-data/ (not stored in this
# repository: the suites are large, and zexdoc/zexall are GPL-2.0).
#
#   test-data/zex/zexdoc.com, zexall.com   Frank Cringle's exercisers
#   test-data/sst/*.json                   SingleStepTests
#
# By default only a subset of SingleStepTests is fetched (see SST_FILES):
# the instructions with the most special cases. Set SST_ALL=1 for all
# 1,604 files (about 1.5 GB).
#
# Sources are pinned to fixed commits.
set -euo pipefail

ZEX_COMMIT=8f71d418bae69a476a5a0e5c6e122c8801b8d9f4
SST_COMMIT=ebe1875d48f374bcfd4b505d8eb8ee751568b5f7

# DAA, SCF/CCF (Q), ADD HL, DJNZ, EX (SP),HL, IN/OUT (n), BIT n,(HL) (WZ),
# rotations, ADC/SBC HL, LD A,I (P), block instructions (repeated ones
# included), (IX+d), LD (IX+d),n, IXH, DDCB/FDCB, SCF after a prefix.
SST_FILES=(
    "00" "09" "10" "27" "37" "3f" "d3" "db" "e3"
    "cb 06" "cb 1e" "cb 46" "cb 7e" "cb c6"
    "ed 4a" "ed 52" "ed 57" "ed 67" "ed a1" "ed b0" "ed b1" "ed b2" "ed b3"
    "dd 34" "dd 36" "dd 66" "dd 7c" "dd 37" "fd e3"
    "dd cb __ 06" "dd cb __ 46" "fd cb __ 01" "fd cb __ fe"
)

cd "$(dirname "$0")/.."
DATA=test-data

download() {
    local url="$1" target="$2"
    if [ ! -s "$target" ]; then
        mkdir -p "$(dirname "$target")"
        curl -sSfL --retry 3 -o "$target.part" "$url"
        mv "$target.part" "$target"
    fi
}

for program in zexdoc zexall; do
    download "https://raw.githubusercontent.com/agn453/ZEXALL/${ZEX_COMMIT}/${program}.com" \
        "$DATA/zex/${program}.com"
done

if [ "${SST_ALL:-0}" = 1 ]; then
    SST_FILES=()
    for i in $(seq 0 255); do
        opcode=$(printf "%02x" "$i")
        case "$opcode" in cb | dd | ed | fd) ;; *) SST_FILES+=("$opcode") ;; esac
        SST_FILES+=("cb $opcode" "ed $opcode" "dd $opcode" "fd $opcode" "dd cb __ $opcode" "fd cb __ $opcode")
    done
fi
for name in "${SST_FILES[@]}"; do
    target="$DATA/sst/${name}.json"
    if [ ! -s "$target" ]; then
        mkdir -p "$DATA/sst"
        # Not every prefixed opcode has a file (undefined ED opcodes, prefix chains)
        curl -sSfL --retry 3 -o "$target.part" \
            "https://raw.githubusercontent.com/SingleStepTests/z80/${SST_COMMIT}/v1/${name// /%20}.json" \
            && mv "$target.part" "$target" || rm -f "$target.part"
    fi
done

echo "Test data ready in $DATA/"

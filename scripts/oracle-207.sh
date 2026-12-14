#!/usr/bin/env bash
# Oráculo vivo: compara las 207 operaciones de nuestro servidor contra el
# `serve` del rival instalado. Requiere AFLYX_COMPETITOR_BIN.
set -euo pipefail
: "${AFLYX_COMPETITOR_BIN:?define AFLYX_COMPETITOR_BIN con la ruta al binario del rival}"
export AFLYX_COMPETITOR_BIN
cargo test --test differential_real api_207_operaciones_coinciden_en_forma_con_el_rival -- --nocapture

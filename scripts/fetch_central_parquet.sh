#!/usr/bin/env bash
# Download ONLY the Central Acts Parquet file from vaquill/open-india-law.
set -euo pipefail

DEST="${1:-data/raw/in_central_legislation.parquet}"
URL="https://huggingface.co/datasets/vaquill/open-india-law/resolve/main/in_central_legislation.parquet?download=true"

if [[ -f "$DEST" ]]; then
  echo "Already present: $DEST"
  exit 0
fi
mkdir -p "$(dirname "$DEST")"

if [[ -n "${HF_TOKEN:-}" ]]; then
  echo "Downloading with HF_TOKEN..."
  curl -L --fail --retry 3 --retry-delay 2 \
    -H "Authorization: Bearer ${HF_TOKEN}" -o "$DEST" "$URL"
else
  echo "Downloading public dataset (no HF_TOKEN set)..."
  curl -L --fail --retry 3 --retry-delay 2 -o "$DEST" "$URL"
fi
echo "Saved $DEST ($(wc -c < "$DEST") bytes)"

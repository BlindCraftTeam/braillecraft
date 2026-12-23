#!/bin/bash
# Gets the two model files the PDF import's text recognition reads (plan line D10, bc-ocr): the ocrs text
# detection and text recognition models by Robert Knight (CC-BY-SA-4.0, trained on HierText), from the
# address ocrs publishes them at, pinned by checksum (the checksums vendor/pdfcraft-ocr checks again when it loads
# them). A file already there with the right checksum is left as it is.
# Used by packaging/assemble.sh, the Build workflow's web job and linux/install.sh; for a program run from its build
# tree, run it with target/ocr-models.
#
# Usage: packaging/ocr-models.sh <folder>
set -euo pipefail
mkdir -p "$1"
cd "$1"
check() {
  # sha256sum where the shell has it (Linux, Windows Git Bash), else shasum (macOS).
  if command -v sha256sum > /dev/null; then echo "$2  $1" | sha256sum -c - > /dev/null 2>&1; else echo "$2  $1" | shasum -a 256 -c - > /dev/null 2>&1; fi
}
get() {
  check "$1" "$2" && return 0
  curl -fsSL -o "$1.part" "https://ocrs-models.s3-accelerate.amazonaws.com/$1"
  if ! check "$1.part" "$2"; then
    rm -f "$1.part"
    echo "$1: the downloaded file is not the pinned model (checksum differs)." >&2
    exit 1
  fi
  mv "$1.part" "$1"
}
get text-detection.onnx a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe
get text-recognition.onnx 86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5

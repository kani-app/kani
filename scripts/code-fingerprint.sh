#!/usr/bin/env bash
# Prints one hash of every tracked file that can change a Rust build, lint, or test result.
# Prose is left out, except the two Markdown files that Rust code includes.
set -euo pipefail
cd "$(dirname "$0")/.."

{
  git ls-files -s -- . ':(exclude)docs' ':(exclude,glob)**/*.md'
  git ls-files -s -- SPECIFICATION.md CHANGELOG.md
} | sha256sum | cut -d' ' -f1

#!/bin/bash
# Makes a release in two steps. Each one checks everything, shows what it will do, and asks first.
#   scripts/release.sh prepare 0.1.0-preview.2   the version and its notes, as a pull request
#   scripts/release.sh publish                   after the merge: the tag, and the release workflow
# Either can be started again at any point, and goes on from there. See docs/releasing.md.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
exec python3 -I scripts/release_steps.py "$@"

# shellcheck shell=bash
# Shared setup for the packaging scripts. Source it: `. "$(dirname "$0")/../env.sh"`.
#
# Exports:
#   ROOT              workspace root
#   VERSION           the app's version, from crates/spline-airfoil-designer-gui/Cargo.toml
#                     (override: SPLINE_AIRFOIL_DESIGNER_VERSION)
#   DIST              output directory for release artifacts (default: $ROOT/dist/release)
#   BUILD_DATE        UTC build date, YYYY-MM-DD
#   CARGO_TARGET_DIR  cargo's target dir (default: $ROOT/target)
#   APP_ID            the desktop id: Wayland app_id / X11 class, .desktop and icon name
#   BIN_NAME          the executable's name
#   ASSET_NAME        what every release file's name starts with, before the version
#   PACKAGE_NAME      the name in lowercase: the .deb and .rpm package and its doc folder

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export ROOT

# The version lives in one place: [package] version of the GUI crate.
app_version() {
  awk '
    /^\[/ { in_pkg = ($0 == "[package]"); next }
    in_pkg && $1 == "version" { gsub(/[" ]/, "", $3); print $3; exit }
  ' "$ROOT/crates/spline-airfoil-designer-gui/Cargo.toml"
}

VERSION="${SPLINE_AIRFOIL_DESIGNER_VERSION:-$(app_version)}"
if [ -z "$VERSION" ]; then
  echo "error: could not read the version from crates/spline-airfoil-designer-gui/Cargo.toml" >&2
  exit 1
fi
export VERSION

DIST="${DIST:-$ROOT/dist/release}"
mkdir -p "$DIST"
DIST="$(cd "$DIST" && pwd)"
export DIST

export BUILD_DATE="${BUILD_DATE:-$(date -u +%Y-%m-%d)}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
# Must match .with_app_id(...) in crates/spline-airfoil-designer-gui/src/main.rs, or Wayland shows no icon.
export APP_ID=SplineAirfoilDesigner
export BIN_NAME=SplineAirfoilDesigner
export ASSET_NAME=SplineAirfoilDesigner
export APP_NAME=SplineAirfoilDesigner
# Keep in sync with `name:` in linux/nfpm.yaml.
export PACKAGE_NAME=spline-airfoil-designer
export ICON_PNG="$ROOT/crates/spline-airfoil-designer-gui/assets/app_icon.png"

warn() {
  if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::warning::$*"; else echo "warning: $*" >&2; fi
}

# The licence and readme into a package directory, with the licence of the
# fonts the app carries (the SIL Open Font License travels with the fonts).
copy_docs() {
  local dest="$1" f
  for f in README.md LICENSE crates/spline-airfoil-designer-gui/assets/fonts/OFL-B612.txt; do
    if [ -f "$ROOT/$f" ]; then cp "$ROOT/$f" "$dest/"; fi
  done
}

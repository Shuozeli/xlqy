# Release builds must not embed the build machine's absolute paths (home
# directory, Cargo registry, rustup toolchain, this checkout) in panic and log
# locations. Source this file, then call
#
#   xlqy_release_rustflags <repo root>
#
# to export CARGO_ENCODED_RUSTFLAGS with `--remap-path-prefix` for
#   $HOME -> /home  $CARGO_HOME -> /cargo  $RUSTUP_HOME -> /rustup  <root> -> /src
# (rustc applies the last matching prefix, so the specific ones win over
# /home). The encoded form keeps paths with spaces intact; words of an
# existing RUSTFLAGS are kept in front. Only the release build scripts use
# it, so ordinary dev builds and their caches are untouched.
# The Windows launcher build does the same in build-release-windows.ps1.

xlqy_release_rustflags() {
  _xlqy_sep=$(printf '\037')
  _xlqy_flags=
  for _xlqy_word in ${RUSTFLAGS:-}; do
    _xlqy_flags="$_xlqy_flags$_xlqy_word$_xlqy_sep"
  done
  _xlqy_home=$(cd "$HOME" && pwd -P)
  _xlqy_cargo=${CARGO_HOME:-$HOME/.cargo}
  [ -d "$_xlqy_cargo" ] && _xlqy_cargo=$(cd "$_xlqy_cargo" && pwd -P)
  _xlqy_rustup=${RUSTUP_HOME:-$HOME/.rustup}
  [ -d "$_xlqy_rustup" ] && _xlqy_rustup=$(cd "$_xlqy_rustup" && pwd -P)
  _xlqy_root=$(cd "$1" && pwd -P)
  for _xlqy_map in "$_xlqy_home=/home" "$_xlqy_cargo=/cargo" "$_xlqy_rustup=/rustup" "$_xlqy_root=/src"; do
    _xlqy_flags="$_xlqy_flags--remap-path-prefix=$_xlqy_map$_xlqy_sep"
  done
  CARGO_ENCODED_RUSTFLAGS=${_xlqy_flags%"$_xlqy_sep"}
  export CARGO_ENCODED_RUSTFLAGS
  unset _xlqy_sep _xlqy_flags _xlqy_word _xlqy_home _xlqy_cargo _xlqy_rustup _xlqy_root _xlqy_map
}

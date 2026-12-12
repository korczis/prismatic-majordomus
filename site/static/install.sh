#!/bin/sh
# GENERATED FILE — DO NOT EDIT DIRECTLY
#   Source:    share/install/install.sh.in (behaviour) and share/distribution.yaml (facts)
#   Generator: majordomus generate --target distribution
#
# Majordomus installer.
#
#   curl -fsSL https://majordomus.dev/install.sh | sh
#
# It downloads one archive for this machine, verifies its SHA-256 against the release
# metadata, unpacks it into a versioned directory under a prefix in your home, and writes
# two launchers. It needs no git, no Rust, no Node, no Python and no root, and it never
# runs sudo. Nothing outside the prefix and the launchers is touched.
#
# The trust path is: the release metadata this script fetches over HTTPS names an artifact
# and its digest; the artifact is verified against that digest before anything is unpacked;
# the unpacked tree is inspected and its executable is run once, in a temporary directory,
# to prove it reports the version that was resolved; only then is a launcher replaced, by
# an atomic rename. A failure anywhere before that leaves the previous installation exactly
# as it was, and a kill at any point at all leaves launchers that run the previous version or
# the new one; the next run takes over the lock and the leftovers a stopped one left.
#
# Read it before running it, if you like:
#
#   curl -fsSL https://majordomus.dev/install.sh -o install.sh
#   less install.sh && sh install.sh
#
# This file has two halves. The block below is generated from share/distribution.yaml and
# holds every platform, name and URL; everything after it is behaviour and states no fact
# of its own. See docs/DISTRIBUTION.md.

set -eu

# >>> generated from share/distribution.yaml — do not edit here >>>
# Every value below comes from share/distribution.yaml. Change the model and run
# `just derive`; editing this region is undone by the next generation and refused by CI.
MJ_BINARY='majordomus'
MJ_REPOSITORY='korczis/prismatic-majordomus'
MJ_BASE_URL='https://majordomus.dev'
MJ_DOWNLOAD_PREFIX='https://github.com/korczis/prismatic-majordomus/releases/download/'
MJ_ARCHIVE_EXTENSION='tar.gz'
MJ_DEFAULT_INSTALL_DIR="$HOME/.local/bin"
MJ_DEFAULT_PREFIX="$HOME/.local/share/majordomus"

# One line per target: <os> <arch> <libc or -> <rust target> <status>
MJ_TARGETS='macos aarch64 - aarch64-apple-darwin supported
macos x86_64 - x86_64-apple-darwin supported
linux x86_64 gnu x86_64-unknown-linux-gnu supported
linux x86_64 musl x86_64-unknown-linux-musl supported
linux aarch64 gnu aarch64-unknown-linux-gnu supported
linux aarch64 musl aarch64-unknown-linux-musl supported
windows x86_64 - x86_64-pc-windows-msvc unavailable'

# The supported platforms, as the unsupported-platform message lists them
MJ_SUPPORTED_TITLES='macOS ARM64
macOS x86_64
Linux x86_64 glibc
Linux x86_64 musl
Linux ARM64 glibc
Linux ARM64 musl'

# Why a declared target is not built: <rust target> <reason>
MJ_UNAVAILABLE='x86_64-pc-windows-msvc The command a person runs is bash: bin/majordomus and lib/*.sh are POSIX shell, and the archive carries them beside the executable. Until that half has a Windows answer, publishing a Windows archive would ship an executable nothing can drive.'
# <<< generated <<<

# --------------------------------------------------------------------------- output

MJ_PROGRAM='majordomus installer'

mj_colour_on=''
mj_colour_off=''
if [ -t 2 ] && [ -z "${NO_COLOR:-}" ] && [ -z "${CI:-}" ]; then
  mj_colour_on=$(printf '\033[1m')
  mj_colour_off=$(printf '\033[0m')
fi

say() { printf '%s\n' "$*" >&2; }
step() { printf '%s%s%s\n' "$mj_colour_on" "$*" "$mj_colour_off" >&2; }
debug() { [ "$MJ_VERBOSE" = 1 ] && printf '  %s\n' "$*" >&2 || true; }

# Every failure names what failed, what was involved, and what is still intact.
fail() {
  printf '\n%s: %s\n' "$MJ_PROGRAM" "$1" >&2
  shift
  for line in "$@"; do printf '  %s\n' "$line" >&2; done
  if [ "$MJ_INSTALLED_ANYTHING" = 0 ]; then
    printf '\nNothing was installed or replaced; any existing installation is untouched.\n' >&2
  fi
  exit 1
}

# --------------------------------------------------------------------------- usage

usage() {
  cat <<USAGE
$MJ_PROGRAM — install $MJ_BINARY

usage:
  curl -fsSL $MJ_BASE_URL/install.sh | sh
  curl -fsSL $MJ_BASE_URL/install.sh | sh -s -- [options]

options:
  --version <VERSION>   install this exact release (v0.2.0 or 0.2.0); the default is the
                        latest stable release
  --install-dir <DIR>   where the launchers go (default: \$MAJORDOMUS_INSTALL_DIR or
                        $MJ_DEFAULT_INSTALL_DIR)
  --prefix <DIR>        where the versioned trees go (default: \$MAJORDOMUS_PREFIX or
                        $MJ_DEFAULT_PREFIX)
  --init                run '$MJ_BINARY init' in the current directory afterwards
  --personal            run '$MJ_BINARY init --personal' in the current directory afterwards:
                        a layer of your own in a repository other people share. Nothing
                        shared is changed, and the install fails unless 'git status'
                        reads the same after it as before
  --dry-run             resolve and report; change nothing
  --force               install even when the same or a newer version is already there
  --verbose             say what is being decided, and why
  --help                this text

environment:
  MAJORDOMUS_VERSION, MAJORDOMUS_INSTALL_DIR, MAJORDOMUS_PREFIX — the same as the options
  MAJORDOMUS_REQUIRE_PROVENANCE=1 — refuse to install unless the archive's provenance
                        is verified (needs the GitHub CLI, signed in)
  MAJORDOMUS_GH         the GitHub CLI to verify provenance with (default: gh)
  MAJORDOMUS_LOCK_WAIT  seconds to wait for another installation into the same prefix
                        that is still running (default: 120)
  NO_COLOR, CI — plain output

Documentation: $MJ_BASE_URL/docs/install/
USAGE
}

# --------------------------------------------------------------------------- arguments

MJ_VERBOSE=0
MJ_DRY_RUN=0
MJ_INIT=0
MJ_PERSONAL=0
MJ_FORCE=0
MJ_INSTALLED_ANYTHING=0
MJ_HTTP_STATUS=''
MJ_WANTED_VERSION="${MAJORDOMUS_VERSION:-}"
MJ_INSTALL_DIR="${MAJORDOMUS_INSTALL_DIR:-$MJ_DEFAULT_INSTALL_DIR}"
MJ_PREFIX="${MAJORDOMUS_PREFIX:-$MJ_DEFAULT_PREFIX}"

parse_arguments() {
  while [ $# -gt 0 ]; do
    case "$1" in
      --version) [ $# -ge 2 ] || fail "--version needs a value"; MJ_WANTED_VERSION=$2; shift 2 ;;
      --version=*) MJ_WANTED_VERSION=${1#--version=}; shift ;;
      --install-dir) [ $# -ge 2 ] || fail "--install-dir needs a value"; MJ_INSTALL_DIR=$2; shift 2 ;;
      --install-dir=*) MJ_INSTALL_DIR=${1#--install-dir=}; shift ;;
      --prefix) [ $# -ge 2 ] || fail "--prefix needs a value"; MJ_PREFIX=$2; shift 2 ;;
      --prefix=*) MJ_PREFIX=${1#--prefix=}; shift ;;
      --init) MJ_INIT=1; shift ;;
      --personal) MJ_INIT=1; MJ_PERSONAL=1; shift ;;
      --dry-run) MJ_DRY_RUN=1; shift ;;
      --force) MJ_FORCE=1; shift ;;
      --verbose|-v) MJ_VERBOSE=1; shift ;;
      --help|-h) usage; exit 0 ;;
      *) usage >&2; fail "unknown option: $1" ;;
    esac
  done
}

# --------------------------------------------------------------------------- detection

# uname -s, normalised. An unknown value is passed through so that the refusal can name it.
detect_os() {
  case "$(uname -s 2>/dev/null || echo unknown)" in
    Darwin) echo macos ;;
    Linux) echo linux ;;
    *) uname -s 2>/dev/null || echo unknown ;;
  esac
}

# uname -m, normalised. The two spellings of each architecture, and nothing guessed.
detect_arch() {
  case "$(uname -m 2>/dev/null || echo unknown)" in
    x86_64|amd64) echo x86_64 ;;
    aarch64|arm64) echo aarch64 ;;
    *) uname -m 2>/dev/null || echo unknown ;;
  esac
}

# The C library, on Linux only, from whichever evidence answers first. No single command
# is trusted: musl's ldd exits non-zero, Alpine has no getconf, and a container may have
# neither. The loader on disk is the most direct evidence there is, so it is asked first.
detect_libc() {
  [ "$MJ_OS" = linux ] || { echo none; return; }
  for loader in /lib/ld-musl-*.so.1 /lib/ld-musl-*; do
    [ -e "$loader" ] && { echo musl; return; }
  done
  for loader in /lib*/ld-linux*.so.* /lib/*-linux-gnu/ld-linux*.so.*; do
    [ -e "$loader" ] && { echo gnu; return; }
  done
  if command -v getconf >/dev/null 2>&1 && getconf GNU_LIBC_VERSION >/dev/null 2>&1; then
    echo gnu; return
  fi
  if command -v ldd >/dev/null 2>&1; then
    case "$(ldd --version 2>&1 || true)" in
      *musl*) echo musl; return ;;
      *GNU*|*GLIBC*|*glibc*) echo gnu; return ;;
    esac
  fi
  echo unknown
}

# The Rust target for this machine, from the generated table. A machine whose C library
# could not be determined is given the statically linked artifact, which runs either way;
# that is a stated fallback, not a guess about the machine.
resolve_target() {
  os=$1 arch=$2 libc=$3
  [ "$libc" = unknown ] && libc=musl
  [ "$libc" = none ] && libc='-'
  MJ_TARGET=''
  MJ_TARGET_STATUS=''
  while read -r t_os t_arch t_libc t_triple t_status; do
    [ -n "${t_os:-}" ] || continue
    [ "$t_os" = "$os" ] || continue
    [ "$t_arch" = "$arch" ] || continue
    [ "$t_libc" = "$libc" ] || continue
    MJ_TARGET=$t_triple
    MJ_TARGET_STATUS=$t_status
    break
  done <<TARGETS
$MJ_TARGETS
TARGETS
}

# Why a declared target is not built, when the machine resolved to one that is not.
unavailable_reason() {
  triple=$1
  while read -r u_triple u_reason; do
    [ -n "${u_triple:-}" ] || continue
    if [ "$u_triple" = "$triple" ]; then printf '%s\n' "$u_reason"; return; fi
  done <<UNAVAILABLE
$MJ_UNAVAILABLE
UNAVAILABLE
}

refuse_platform() {
  detail=$1
  {
    printf '\n%s does not provide a prebuilt binary for:\n\n' "$MJ_BINARY"
    printf '  operating system: %s (uname -s: %s)\n' "$MJ_OS" "$(uname -s 2>/dev/null || echo '?')"
    printf '  architecture:     %s (uname -m: %s)\n' "$MJ_ARCH" "$(uname -m 2>/dev/null || echo '?')"
    [ "$MJ_LIBC" = none ] || printf '  C library:        %s\n' "$MJ_LIBC"
    [ -n "$detail" ] && printf '\n%s\n' "$detail"
    printf '\nSupported platforms:\n\n'
    while read -r title; do [ -n "$title" ] && printf '  %s\n' "$title"; done <<TITLES
$MJ_SUPPORTED_TITLES
TITLES
    printf '\nBuilding from source is documented for contributors at\n'
    printf '  %s/docs/install/\n' "$MJ_BASE_URL"
    printf '  https://github.com/%s\n' "$MJ_REPOSITORY"
    printf 'This installer does not build from source: it would need a toolchain it promises not to require.\n'
  } >&2
  exit 1
}

# --------------------------------------------------------------------------- network

# The base the release metadata is read from. Overridable so that the tests can serve
# fixtures; a base that is not HTTPS is refused unless the override is stated twice.
resolve_base_url() {
  MJ_RESOLVED_BASE=${MAJORDOMUS_RELEASE_BASE_URL:-$MJ_BASE_URL}
  MJ_SECURE=1
  case "$MJ_RESOLVED_BASE" in
    https://*) ;;
    *)
      if [ "${MAJORDOMUS_INSECURE_BASE_URL:-0}" = 1 ]; then
        MJ_SECURE=0
        say "warning: reading release metadata from $MJ_RESOLVED_BASE over an insecure transport, because MAJORDOMUS_INSECURE_BASE_URL=1"
      else
        fail "release metadata base is not HTTPS: $MJ_RESOLVED_BASE" \
             "Set MAJORDOMUS_INSECURE_BASE_URL=1 as well if this is deliberate; it is meant for the installer's own tests."
      fi
      ;;
  esac
}

have() { command -v "$1" >/dev/null 2>&1; }

# Fetch a URL into a file. Answers with the HTTP status where the downloader reports one,
# so that a 404 is told apart from a network that is not there.
http_get() {
  url=$1 dest=$2
  case "$url" in
    https://*) ;;
    http://*) [ "$MJ_SECURE" = 0 ] || fail "refusing a plain-HTTP URL: $url" ;;
    *) fail "refusing a URL that is neither http nor https: $url" ;;
  esac
  if have curl; then
    if [ "$MJ_SECURE" = 1 ]; then
      set -- --proto '=https' --proto-redir '=https'
    else
      set --
    fi
    code=$(curl -sSL "$@" --connect-timeout 15 --max-time 600 \
             -w '%{http_code}' -o "$dest" "$url" 2>"$MJ_TMP/curl.err") || {
      fail "download failed: $url" "$(cat "$MJ_TMP/curl.err" 2>/dev/null || true)" \
           "Check that the machine is online and that $MJ_RESOLVED_BASE is reachable."
    }
    debug "GET $url -> HTTP $code"
    MJ_HTTP_STATUS=$code
    [ "$code" = 200 ] || return 1
    return 0
  fi
  if have wget; then
    if [ "$MJ_SECURE" = 1 ]; then set -- --https-only; else set --; fi
    MJ_HTTP_STATUS=''
    wget -q "$@" --timeout=30 -O "$dest" "$url" && { debug "GET $url -> ok (wget)"; return 0; }
    return 1
  fi
  fail "no downloader found" \
       "This installer needs curl or wget. Install either and run it again."
}

# --------------------------------------------------------------------------- metadata

# One field of the release metadata. The document is generated with one artifact per line
# and every value is checked against the shape it must have, so that nothing read over the
# network reaches a command line, a path, or the shell.
metadata_field() {
  file=$1 key=$2
  sed -n "s/^  \"$key\": \"\\([^\"]*\\)\".*/\\1/p" "$file" | head -n 1
}

artifact_field() {
  file=$1 triple=$2 key=$3
  sed -n "s/^    \"$triple\": .*\"$key\": \"\\([^\"]*\\)\".*/\\1/p" "$file" | head -n 1
}

artifact_size() {
  file=$1 triple=$2
  sed -n "s/^    \"$triple\": .*\"size\": \\([0-9][0-9]*\\).*/\\1/p" "$file" | head -n 1
}

# Every value read out of the release metadata is checked against the shape it must have
# before it is used. The patterns are literal character classes, so nothing read over the
# network can be interpreted as a glob, an option, a path or a command.
is_digits() { case "${1:-}" in '' | *[!0-9]*) return 1 ;; esac; }

is_hex64() {
  case "${1:-}" in '' | *[!0-9a-f]*) return 1 ;; esac
  [ "${#1}" -eq 64 ]
}

is_filename() {
  case "${1:-}" in '' | *[!A-Za-z0-9._-]* | -* | .*) return 1 ;; esac
}

# Three numbers, optionally a pre-release suffix from the same safe alphabet.
is_version() {
  v=${1:-}
  case "$v" in '' | *[!0-9A-Za-z.-]*) return 1 ;; esac
  core=${v%%-*}
  case "$core" in *[!0-9.]* | .* | *. | *..*) return 1 ;; esac
  case "$core" in *.*.*.*) return 1 ;; *.*.*) ;; *) return 1 ;; esac
}

refuse_metadata() {
  what=$1 value=${2:-}
  if [ -z "$value" ]; then shown=missing; else shown="\"$value\""; fi
  fail "the release metadata is not usable" \
       "$what is $shown" \
       "Metadata: $MJ_METADATA_URL" \
       "Nothing was downloaded from it."
}

resolve_release() {
  if [ -n "$MJ_WANTED_VERSION" ]; then
    case "$MJ_WANTED_VERSION" in v*) tag=$MJ_WANTED_VERSION ;; *) tag=v$MJ_WANTED_VERSION ;; esac
    is_version "${tag#v}" || fail "that is not a version this installer can resolve" \
      "requested: $MJ_WANTED_VERSION" \
      "A version is three numbers, such as v0.2.0, optionally with a pre-release suffix."
    MJ_METADATA_URL="$MJ_RESOLVED_BASE/releases/$tag.json"
    MJ_PINNED=1
  else
    MJ_METADATA_URL="$MJ_RESOLVED_BASE/releases/latest.json"
    MJ_PINNED=0
  fi
  debug "release metadata: $MJ_METADATA_URL"
  if ! http_get "$MJ_METADATA_URL" "$MJ_TMP/release.json"; then
    # A 404 is the project's own answer and means the release is not published. Any other
    # status is the network or the host between here and it, and the two deserve different
    # sentences: one is a fact about the project, the other is a fact about this connection.
    # With wget, which reports no status, neither can be claimed and the older wording stands.
    if [ "$MJ_PINNED" = 1 ]; then
      if [ "${MJ_HTTP_STATUS:-}" = 404 ]; then
        fail "no release ${MJ_WANTED_VERSION} is published" \
             "There is no release metadata at $MJ_METADATA_URL (HTTP 404)." \
             "Every published release is listed at $MJ_BASE_URL/docs/install/."
      fi
      fail "the metadata for ${MJ_WANTED_VERSION} could not be retrieved" \
           "$MJ_METADATA_URL answered${MJ_HTTP_STATUS:+ HTTP $MJ_HTTP_STATUS}, not the release metadata." \
           "This is a failure to reach the release metadata, not a statement that the release" \
           "does not exist. Try again, or check $MJ_BASE_URL/docs/install/."
    fi
    if [ "${MJ_HTTP_STATUS:-}" = 404 ]; then
      fail "no stable release is currently published" \
           "The installer itself is available, but there is no stable release for it to install yet." \
           "Release metadata: $MJ_METADATA_URL (HTTP 404)" \
           "Published releases, when there are any: $MJ_BASE_URL/docs/install/"
    fi
    fail "the release metadata could not be retrieved" \
         "$MJ_METADATA_URL answered${MJ_HTTP_STATUS:+ HTTP $MJ_HTTP_STATUS}, not the release metadata." \
         "This says nothing about whether a release exists; it says this machine could not" \
         "read the metadata that would name it."
  fi
  MJ_VERSION=$(metadata_field "$MJ_TMP/release.json" version)
  MJ_TAG=$(metadata_field "$MJ_TMP/release.json" tag)
  is_version "$MJ_VERSION" || refuse_metadata "the resolved version" "$MJ_VERSION"
  is_version "${MJ_TAG#v}" || refuse_metadata "the resolved tag" "$MJ_TAG"
  [ "$MJ_TAG" = "v$MJ_VERSION" ] || fail "the release metadata is not usable" \
    "the tag \"$MJ_TAG\" and the version \"$MJ_VERSION\" do not agree" \
    "Metadata: $MJ_METADATA_URL"
  # A pre-release is installed only by name. The latest release is never one, so metadata that
  # resolves to one without being asked is a mistake upstream, not an offer (I2829).
  case "$MJ_PINNED:$MJ_VERSION" in
    0:*-*) fail "the release metadata is not usable" \
             "it resolves to the pre-release $MJ_TAG, and the latest release is never a pre-release" \
             "Install a pre-release by name: --version $MJ_TAG" \
             "Metadata: $MJ_METADATA_URL" ;;
  esac
  resolve_artifact
}

# The artifact the resolved release publishes for $MJ_TARGET. Called again by main when the
# glibc build does not start here and the target becomes the musl one, against the same
# metadata.
resolve_artifact() {
  MJ_ARTIFACT=$(artifact_field "$MJ_TMP/release.json" "$MJ_TARGET" name)
  MJ_URL=$(artifact_field "$MJ_TMP/release.json" "$MJ_TARGET" url)
  MJ_SHA256=$(artifact_field "$MJ_TMP/release.json" "$MJ_TARGET" sha256)
  MJ_SIZE=$(artifact_size "$MJ_TMP/release.json" "$MJ_TARGET")
  [ -n "$MJ_ARTIFACT" ] || fail "release $MJ_TAG publishes no artifact for $MJ_TARGET" \
    "The release metadata names no artifact for this machine's target." \
    "Metadata: $MJ_METADATA_URL"
  is_filename "$MJ_ARTIFACT" || refuse_metadata "the artifact name" "$MJ_ARTIFACT"
  is_hex64 "$MJ_SHA256" || refuse_metadata "the artifact digest" "$MJ_SHA256"
  is_digits "$MJ_SIZE" || refuse_metadata "the artifact size" "$MJ_SIZE"
  # The URL may only address this project's own release assets.
  case "$MJ_URL" in
    "$MJ_DOWNLOAD_PREFIX$MJ_TAG/$MJ_ARTIFACT") ;;
    *) if [ "$MJ_SECURE" = 0 ] && [ "${MJ_URL#"$MJ_RESOLVED_BASE"}" != "$MJ_URL" ]; then
         debug "artifact served from the test base"
       else
         fail "the release metadata is not usable" \
              "the artifact URL is \"$MJ_URL\"" \
              "It must be $MJ_DOWNLOAD_PREFIX$MJ_TAG/$MJ_ARTIFACT and nothing else." \
              "Nothing was downloaded from it."
       fi ;;
  esac
  MJ_ROOT="${MJ_ARTIFACT%".$MJ_ARCHIVE_EXTENSION"}"
  [ "$MJ_ROOT" != "$MJ_ARTIFACT" ] || fail "the release metadata is not usable" \
    "the artifact $MJ_ARTIFACT is not a .$MJ_ARCHIVE_EXTENSION archive"
}

# --------------------------------------------------------------------------- versions

# Compare two versions. Answers 0 when the first is greater or equal. A pre-release sorts
# below the release of the same numbers; nothing else about the suffix is interpreted.
version_ge() {
  a=$1 b=$2
  a_pre=''; b_pre=''
  case "$a" in *-*) a_pre=${a#*-}; a=${a%%-*} ;; esac
  case "$b" in *-*) b_pre=${b#*-}; b=${b%%-*} ;; esac
  i=1
  while [ "$i" -le 3 ]; do
    x=$(printf '%s' "$a" | cut -d. -f"$i"); y=$(printf '%s' "$b" | cut -d. -f"$i")
    x=${x:-0}; y=${y:-0}
    case "$x$y" in *[!0-9]*) x=0; y=0 ;; esac
    [ "$x" -gt "$y" ] && return 0
    [ "$x" -lt "$y" ] && return 1
    i=$((i + 1))
  done
  [ -z "$a_pre" ] && return 0
  [ -z "$b_pre" ] && return 1
  [ "$a_pre" = "$b_pre" ]
}

installed_version() {
  launcher="$MJ_INSTALL_DIR/$MJ_BINARY"
  [ -x "$launcher" ] || return 1
  out=$("$launcher" version 2>/dev/null) || return 1
  printf '%s\n' "$out" | sed -n "s/^$MJ_BINARY \\([0-9][0-9.]*[0-9A-Za-z.-]*\\)\$/\\1/p" | head -n 1
}

# --------------------------------------------------------------------------- digests

# sha256sum where the system has it (Linux, and macOS ships one), openssl otherwise, whose
# "SHA256(file)= <hash>" and "SHA2-256(file)= <hash>" both end in the digest. Never shasum:
# on macOS it is a Perl script, and this installer needs nothing but sh.
sha256_of() {
  file=$1
  if have sha256sum; then sha256sum "$file" | cut -d' ' -f1; return; fi
  if have openssl; then openssl dgst -sha256 "$file" | sed 's/^.*= *//'; return; fi
  return 1
}

# Fails closed: without a digest tool, or with a digest that is not one, nothing is installed.
# The check is never skipped.
verify_checksum() {
  file=$1 expected=$2
  have sha256sum || have openssl || fail "no way to compute a SHA-256 digest" \
    "This installer needs sha256sum or openssl. It will not install anything it cannot verify."
  actual=$(sha256_of "$file") || actual=""
  case $actual in *[!0-9a-f]*) actual="" ;; esac
  [ "${#actual}" -eq 64 ] || fail "the digest of the download could not be computed" \
    "artifact: $MJ_ARTIFACT" \
    "The digest tool printed no SHA-256. Nothing was installed."
  debug "sha256 expected $expected"
  debug "sha256 actual   $actual"
  [ "$actual" = "$expected" ] || fail "the downloaded archive does not match its digest" \
    "artifact: $MJ_ARTIFACT" \
    "expected: $expected" \
    "actual:   $actual" \
    "The download was discarded and nothing was installed. Try again; if it keeps failing, do not force it."
}

# --------------------------------------------------------------------------- provenance

# The digest binds the archive to the metadata; it cannot say who built either, because both
# come from the same publisher. Every release archive since provenance was introduced is
# attested by the release workflow (GitHub artifact attestations), and an attestation is
# found by the archive's digest. Where the GitHub CLI is installed and signed in it is asked
# whether this archive was built by this repository's workflow; anywhere else the install
# rests on the digest alone, and the closing report says which of the two was verified.
# A release older than its attestations, or an archive that is not the one the workflow
# built, is answered the same way by GitHub (no attestation for that digest), so a refusal
# is not fatal by default — MAJORDOMUS_REQUIRE_PROVENANCE=1 makes it fatal.
MJ_VERIFIED='checksum only'
verify_provenance() {
  file=$1
  gh_cli="${MAJORDOMUS_GH:-gh}"
  why=''
  # A plain-HTTP origin is a local fixture (it needs MAJORDOMUS_INSECURE_BASE_URL=1): no
  # attestation describes its archives, and asking GitHub about them would put a network
  # call into every test of this installer. Naming a CLI explicitly still asks it.
  if [ "$MJ_SECURE" = 0 ] && [ -z "${MAJORDOMUS_GH:-}" ]; then
    why="the release origin is plain HTTP (a local fixture), which no attestation describes"
  elif ! have "$gh_cli"; then
    why="the GitHub CLI ($gh_cli) is not installed"
  elif ! "$gh_cli" auth status >/dev/null 2>&1; then
    why="the GitHub CLI is not signed in (gh auth login)"
  elif "$gh_cli" attestation verify "$file" --repo "$MJ_REPOSITORY" >"$MJ_TMP/attestation.out" 2>&1; then
    MJ_VERIFIED="provenance (built by github.com/$MJ_REPOSITORY) and checksum"
    debug "attestation verified for $MJ_ARTIFACT"
    return 0
  else
    why="gh attestation verify refused it: $(grep -v '^[[:space:]]*$' "$MJ_TMP/attestation.out" | tail -n 1)"
  fi
  if [ "${MAJORDOMUS_REQUIRE_PROVENANCE:-0}" = 1 ]; then
    fail "the archive's provenance could not be verified" \
      "artifact: $MJ_ARTIFACT" \
      "reason:   $why" \
      "MAJORDOMUS_REQUIRE_PROVENANCE=1 asks for verified provenance. Nothing was installed."
  fi
  MJ_VERIFIED="checksum only — provenance not verified: $why"
}

# --------------------------------------------------------------------------- archive

# Every entry of the archive, before anything is written. Only ordinary files and
# directories under the archive's own root are allowed: no absolute path, no traversal,
# no link of any kind, no device.
validate_archive() {
  file=$1 root=$2
  tar -tzvf "$file" > "$MJ_TMP/listing" 2>/dev/null || fail "the archive is not readable" \
    "artifact: $MJ_ARTIFACT" \
    "It downloaded and matched its digest, and tar cannot read it. Nothing was installed."
  [ -s "$MJ_TMP/listing" ] || fail "the archive is empty" "artifact: $MJ_ARTIFACT"
  bad=0
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    case "$line" in
      -*|d*) ;;
      *) say "refused archive entry (not a file or directory): $line"; bad=1; continue ;;
    esac
    name=$(printf '%s\n' "$line" | sed 's/^.*[0-9][0-9]:[0-9][0-9] //')
    case "$name" in
      /*) say "refused archive entry (absolute path): $name"; bad=1 ;;
      *..*) say "refused archive entry (traversal): $name"; bad=1 ;;
      "$root"|"$root"/*) ;;
      *) say "refused archive entry (outside $root/): $name"; bad=1 ;;
    esac
  done < "$MJ_TMP/listing"
  [ "$bad" = 0 ] || fail "the archive contains entries this installer will not unpack" \
    "artifact: $MJ_ARTIFACT" \
    "Every refused entry is listed above. Nothing was unpacked and nothing was installed."
}

# --------------------------------------------------------------------------- install

# An installation can be stopped at any point — a kill, a reboot, a timeout in the self
# update that ran it — and no trap runs then. What it leaves must neither break the
# installation that was there nor stop the next one: the lock names the process that holds
# it, so a lock whose holder is gone is taken over at once rather than waited on, and
# everything an installation writes beside the installed trees carries its process id and
# is swept by the next one that holds the lock (I3178).
#
# The lock is held by whoever creates its pid file, not by whoever `mkdir` answers 0: the
# pid is written without clobbering (noclobber opens it O_EXCL, in every POSIX sh), so of
# every installation that reaches it exactly one names itself. `mkdir`'s exit status cannot
# decide it alone, because uutils coreutils 0.8.0, the `mkdir` of Ubuntu 26.04, exits 0 when
# the directory already exists (uutils #13970, fixed after 0.8.0), and every waiter would
# take a live lock (I5162).
take_lock() {
  mkdir "$MJ_LOCK" 2>/dev/null || return 1
  ( set -C; printf '%s\n' "$$" > "$MJ_LOCK/pid" ) 2>/dev/null
}

lock_prefix() {
  MJ_LOCK="$MJ_PREFIX/.lock"
  lock_wait=${MAJORDOMUS_LOCK_WAIT:-120}
  is_digits "$lock_wait" || fail "MAJORDOMUS_LOCK_WAIT is not a number of seconds: $lock_wait"
  waited=0
  while ! take_lock; do
    if lock_stale "$MJ_LOCK"; then
      break_stale_lock
      continue
    fi
    lock_by='an installation that names no process'
    [ -n "$MJ_LOCK_HOLDER" ] && lock_by="process $MJ_LOCK_HOLDER, which is still running"
    [ "$waited" -ge "$lock_wait" ] && fail "another installation is in progress" \
      "$MJ_LOCK has been held for $waited seconds by $lock_by." \
      "Wait for it to finish, or stop it: a lock whose process is gone is taken over by itself."
    if [ "$waited" = 0 ]; then
      say "waiting for another installation into $MJ_PREFIX (held by $lock_by) ..."
    fi
    sleep 1
    waited=$((waited + 1))
  done
  MJ_HOLD_LOCK=1
}

# The process a lock names, or nothing when it names none (an installer older than the pid,
# or one stopped between taking the lock and writing it).
lock_holder() {
  lock_line=$(sed -n 1p "$1/pid" 2>/dev/null || true)
  if is_digits "$lock_line"; then printf '%s\n' "$lock_line"; fi
}

# A process is alive when a signal can be sent to it, or when the process table still
# lists it (a process of another user refuses the signal and is no less alive).
pid_alive() {
  kill -0 "$1" 2>/dev/null && return 0
  if have ps; then
    ps -p "$1" >/dev/null 2>&1
    return
  fi
  [ -d "/proc/$1" ]
}

# Answers 0 when the lock's holder is gone: the process it names is not running, or it
# names none and is over a minute old, which no running installer leaves it for.
lock_stale() {
  MJ_LOCK_HOLDER=$(lock_holder "$1")
  if [ -n "$MJ_LOCK_HOLDER" ]; then
    if pid_alive "$MJ_LOCK_HOLDER"; then return 1; fi
    return 0
  fi
  [ -n "$(find "$1" -prune -mmin +1 2>/dev/null)" ]
}

# Breaking a lock is itself serialised, by a second lock held for one decision: two
# installations that both found the lock stale must not both remove it, or the second
# removes the one the first has just taken. Under it the staleness is decided again, since
# the lock may have changed hands between the two looks.
#
# The breaker's lock names its holder as the main lock does, and whoever's pid it names holds
# it: the pid is written without clobbering, so of two processes that each believe they made
# the directory only one names it. A breaker's lock is stale when the process it names is
# gone, and by its age only when it names none (I3178).
take_break_lock() {
  mkdir "$MJ_LOCK.break" 2>/dev/null || return 1
  MJ_HOLD_BREAK=1
  ( set -C; printf '%s\n' "$$" > "$MJ_LOCK.break/pid" ) 2>/dev/null && return 0
  MJ_HOLD_BREAK=0
  return 1
}

# The breaker's lock is still this process's: it names this pid.
break_held() {
  [ "$(lock_holder "$MJ_LOCK.break")" = "$$" ]
}

# Released only while it still names this process, and by a rename to a name of its own
# first, so a lock that changed hands is never removed by the one that held it before.
release_break_lock() {
  MJ_HOLD_BREAK=0
  break_held || return 0
  mv "$MJ_LOCK.break" "$MJ_LOCK.break.done.$$" 2>/dev/null || return 0
  rm -rf "$MJ_LOCK.break.done.$$"
}

# A breaker stopped mid-decision leaves its lock behind. It is taken over by renaming it, in
# one step, to a name of this process's own, and its holder is read again there: a rename
# freezes what it names, since a holder reaches its lock only by its path. A live holder
# means the lock changed hands between the look and the rename, and it is put back where its
# holder looks for it. Answers 0 when a stopped breaker's lock was removed, or this process's
# own.
#
# A live lock that names this process is its own, put back by another installation that had
# renamed it aside while this one looked for it: this one found it gone and left it, and no
# decision of this process is under way here, so it is released. Left, it would name a live
# process forever, and both installations would wait on it without end.
take_over_breaker() {
  if ! lock_stale "$MJ_LOCK.break"; then
    [ "$MJ_LOCK_HOLDER" = "$$" ] || return 1
    say "released its own lock breaker's lock, which another installation had put back: $MJ_LOCK.break"
    release_break_lock
    return 0
  fi
  stale_break="$MJ_LOCK.break.stale.$$"
  rm -rf "$stale_break"
  mv "$MJ_LOCK.break" "$stale_break" 2>/dev/null || return 1
  stale_holder=$(lock_holder "$stale_break")
  if [ -n "$stale_holder" ] && pid_alive "$stale_holder"; then
    # A lock made in the meantime has a newer holder: this one's has lost it, and sees so.
    [ -e "$MJ_LOCK.break" ] || mv "$stale_break" "$MJ_LOCK.break" 2>/dev/null || true
    rm -rf "$stale_break"
    return 1
  fi
  break_gone='it names no process'
  [ -n "$stale_holder" ] && break_gone="process $stale_holder is gone"
  say "took over the lock of a lock breaker that was stopped: $MJ_LOCK.break ($break_gone)"
  rm -rf "$stale_break"
}

break_stale_lock() {
  if ! take_break_lock; then
    take_over_breaker || sleep 1
    return 0
  fi
  if lock_stale "$MJ_LOCK" && break_held; then
    lock_gone='it names no process'
    [ -n "$MJ_LOCK_HOLDER" ] && lock_gone="process $MJ_LOCK_HOLDER is gone"
    say "took over the lock of an installation that was stopped: $MJ_LOCK ($lock_gone)"
    rm -rf "$MJ_LOCK"
  fi
  release_break_lock
}

# Under the lock, every staging tree, replaced tree and half-written launcher that is not
# this run's own was left by an installation that was stopped. A replaced tree with no tree
# at its version is the one the launchers fall back to — its installation was stopped
# between its two renames — and is put back; every other leftover is removed. A lock
# breaker's lock whose process is gone is taken over, and the names a breaker renames its
# lock to are its own until its process is gone.
sweep_interrupted() {
  if [ -e "$MJ_LOCK.break" ]; then take_over_breaker || true; fi
  for leftover in "$MJ_PREFIX"/.staging.* "$MJ_PREFIX"/versions/.*.replaced.* \
                  "$MJ_LOCK".break.stale.* "$MJ_LOCK".break.done.* \
                  "$MJ_INSTALL_DIR/.$MJ_BINARY".[0-9]* "$MJ_INSTALL_DIR/.$MJ_BINARY-mcp".[0-9]*; do
    [ -e "$leftover" ] || continue
    case "$leftover" in *".$$") continue ;; esac
    case "$leftover" in
      "$MJ_LOCK".break.*) if pid_alive "${leftover##*.}"; then continue; fi ;;
    esac
    case "$leftover" in
      */versions/.*.replaced.*)
        left_version=${leftover##*/versions/.}
        left_version=${left_version%.replaced.*}
        if [ ! -e "$MJ_PREFIX/versions/$left_version" ]; then
          say "restoring $MJ_PREFIX/versions/$left_version, which an installation that was stopped had moved aside"
          mv "$leftover" "$MJ_PREFIX/versions/$left_version"
          continue
        fi
        ;;
    esac
    say "removing $leftover, left by an installation that was stopped"
    rm -rf "$leftover"
  done
}

# A launcher names the tree it runs by its path. While a version is reinstalled over itself
# that path is empty between two renames, so the launchers are first pointed at both: the
# tree at the version, and failing that the one moved aside.
write_launcher() {
  name=$1 target=$2 fallback=${3:-}
  tmp="$MJ_INSTALL_DIR/.$name.$$"
  {
    printf '%s\n' '#!/bin/sh' \
      '# Generated by the Majordomus installer. Reinstalling rewrites it.' \
      '# MAJORDOMUS_LAUNCHER is the path that does not move when the version does: it is what the' \
      '# tool writes into the git hook lines it asks you to add.' \
      "MAJORDOMUS_LAUNCHER=\"$MJ_INSTALL_DIR/$name\"; export MAJORDOMUS_LAUNCHER"
    if [ -n "$fallback" ]; then
      printf '[ -x "%s" ] || exec "%s" "$@"\n' "$target" "$fallback"
    fi
    printf 'exec "%s" "$@"\n' "$target"
  } > "$tmp"
  chmod 0755 "$tmp"
  mv -f "$tmp" "$MJ_INSTALL_DIR/$name"
}

install_tree() {
  version_dir="$MJ_PREFIX/versions/$MJ_VERSION"
  replaced=''
  mkdir -p "$MJ_PREFIX/versions"
  if [ -e "$version_dir" ]; then
    replaced="$MJ_PREFIX/versions/.$MJ_VERSION.replaced.$$"
    write_launcher "$MJ_BINARY" "$version_dir/bin/$MJ_BINARY" "$replaced/bin/$MJ_BINARY"
    write_launcher "$MJ_BINARY-mcp" "$version_dir/bin/$MJ_BINARY-mcp" "$replaced/bin/$MJ_BINARY-mcp"
    mv "$version_dir" "$replaced"
  fi
  mv "$MJ_STAGE/$MJ_ROOT" "$version_dir"
  MJ_INSTALLED_ANYTHING=1
  write_launcher "$MJ_BINARY" "$version_dir/bin/$MJ_BINARY"
  write_launcher "$MJ_BINARY-mcp" "$version_dir/bin/$MJ_BINARY-mcp"
  [ -n "$replaced" ] && rm -rf "$replaced"
  # Older trees are removed only once the launchers point at the new one, and only when
  # nothing runs from them: a server started before the upgrade reads its share/ (the
  # Cockpit's assets, the kinds, the schemas) for as long as it lives, and removing the
  # tree under it leaves it answering 404 for the files it was built to serve. A kept tree
  # is removed by the next install that finds it unused.
  for old in "$MJ_PREFIX"/versions/*; do
    [ -d "$old" ] || continue
    [ "$old" = "$version_dir" ] && continue
    if holders=$(tree_holders "$old"); then
      say "kept the superseded tree $old: processes still run from it"
      printf '%s\n' "$holders" | sed 's/^ */    /' >&2
      say "  Stop them and the next install removes the tree."
      continue
    fi
    debug "removing the superseded tree $old"
    rm -rf "$old"
  done
}

# Prints the processes running from a tree and answers 0 when there are any. ps where the
# system has one; /proc otherwise, which a slim Linux image has and its procps does not.
# A process table that cannot be read counts as in use: keeping a tree costs disk,
# removing one a process still needs breaks that process.
tree_holders() {
  if procs=$(ps -A -o pid= -o args= 2>/dev/null); then
    :
  elif [ -r /proc/self/cmdline ]; then
    procs=$(for d in /proc/[0-9]*; do
      if [ -r "$d/cmdline" ]; then
        printf '%s %s\n' "${d#/proc/}" "$(tr '\000' ' ' 2>/dev/null < "$d/cmdline")"
      fi
    done)
  else
    printf '(the process table could not be read)\n'
    return 0
  fi
  printf '%s\n' "$procs" | grep -F -- "$1/"
}

# --------------------------------------------------------------------------- path

path_hint() {
  case ":${PATH:-}:" in
    *":$MJ_INSTALL_DIR:"*) return 0 ;;
  esac
  return 1
}

# --------------------------------------------------------------------------- lifecycle

MJ_TMP=''
MJ_STAGE=''
MJ_PROBE_DIR=''
MJ_HOLD_LOCK=0
MJ_HOLD_BREAK=0
MJ_LOCK=''
MJ_LOCK_HOLDER=''

cleanup() {
  code=$?
  [ -n "$MJ_STAGE" ] && [ -d "$MJ_STAGE" ] && rm -rf "$MJ_STAGE"
  [ -n "$MJ_PROBE_DIR" ] && [ -d "$MJ_PROBE_DIR" ] && rm -rf "$MJ_PROBE_DIR"
  [ -n "$MJ_TMP" ] && [ -d "$MJ_TMP" ] && rm -rf "$MJ_TMP"
  if [ "$MJ_HOLD_BREAK" = 1 ] && [ -n "$MJ_LOCK" ]; then release_break_lock; fi
  if [ "$MJ_HOLD_LOCK" = 1 ] && [ -n "$MJ_LOCK" ]; then
    rm -f "$MJ_LOCK/pid"
    rmdir "$MJ_LOCK" 2>/dev/null || true
  fi
  exit "$code"
}

# Download the artifact of $MJ_TARGET, verify it, unpack it into a directory of $MJ_TMP and
# run its native executable there. Nothing under the prefix is created or locked yet: a
# refused or unusable download leaves the machine as it was, and a second installer is not
# kept waiting on the network. It is called as a plain command, never as an `if` condition,
# so `set -e` holds inside it; what the machine can run is answered in $MJ_RUNS (1 or 0).
fetch_artifact() {
  step "Downloading $MJ_ARTIFACT ..."
  http_get "$MJ_URL" "$MJ_TMP/$MJ_ARTIFACT" || fail "the artifact could not be downloaded" \
    "url: $MJ_URL" \
    "The release metadata named it, and the download did not succeed."
  actual_size=$(wc -c < "$MJ_TMP/$MJ_ARTIFACT" | tr -d ' ')
  [ "$actual_size" = "$MJ_SIZE" ] || fail "the download is not the size the release records" \
    "artifact: $MJ_ARTIFACT" \
    "expected: $MJ_SIZE bytes" \
    "received: $actual_size bytes" \
    "The download was discarded; this is what a truncated transfer looks like."

  step "Verifying the digest ..."
  verify_checksum "$MJ_TMP/$MJ_ARTIFACT" "$MJ_SHA256"
  step "Verifying the provenance ..."
  verify_provenance "$MJ_TMP/$MJ_ARTIFACT"
  validate_archive "$MJ_TMP/$MJ_ARTIFACT" "$MJ_ROOT"

  probe_root
  rm -rf "$MJ_PROBE_DIR"; mkdir -p "$MJ_PROBE_DIR"
  tar -xzf "$MJ_TMP/$MJ_ARTIFACT" -C "$MJ_PROBE_DIR" || fail "the archive could not be unpacked" \
    "artifact: $MJ_ARTIFACT" "Nothing was installed."
  check_tree "$MJ_PROBE_DIR"
  probe_native "$MJ_PROBE_DIR/$MJ_ROOT/libexec/$MJ_BINARY-cli"
}

# Where the unpacked tree is run before it is installed: $MJ_TMP, unless executables cannot
# run there (a /tmp mounted noexec, as hardened hosts and some containers have it). Then it is
# a directory beside the installed trees, which have to run anyway, and only in that case is
# the prefix created before the downloads are judged. Sets $MJ_PROBE_DIR; cleanup removes it.
probe_root() {
  if [ -z "${MJ_PROBE_BASE:-}" ]; then
    printf '#!/bin/sh\nexit 0\n' > "$MJ_TMP/exec-check"
    chmod 0755 "$MJ_TMP/exec-check"
    if "$MJ_TMP/exec-check" 2>/dev/null; then
      MJ_PROBE_BASE=$MJ_TMP
    else
      debug "executables do not run under $MJ_TMP; probing beside the installed trees"
      mkdir -p "$MJ_PREFIX" || fail "cannot create the installation prefix" \
        "prefix: $MJ_PREFIX" \
        "Choose another with --prefix. This installer never uses sudo."
      MJ_PROBE_BASE=$MJ_PREFIX
    fi
  fi
  MJ_PROBE_DIR="$MJ_PROBE_BASE/.probe.$$"
}

# Unpack the verified archive into a fresh $MJ_STAGE beside the installed trees, under the
# lock, so that moving it into place is a rename on one file system.
stage_artifact() {
  MJ_STAGE="$MJ_PREFIX/.staging.$$"
  rm -rf "$MJ_STAGE"; mkdir -p "$MJ_STAGE"
  step "Unpacking ..."
  tar -xzf "$MJ_TMP/$MJ_ARTIFACT" -C "$MJ_STAGE" || fail "the archive could not be unpacked" \
    "artifact: $MJ_ARTIFACT" "prefix: $MJ_PREFIX" "Nothing was installed."
  check_tree "$MJ_STAGE"
}

# The unpacked tree holds the launcher, and the launcher reports the release's version.
check_tree() {
  candidate="$1/$MJ_ROOT/bin/$MJ_BINARY"
  [ -f "$candidate" ] || fail "the archive holds no $MJ_ROOT/bin/$MJ_BINARY" \
    "artifact: $MJ_ARTIFACT" "Nothing was installed."
  chmod 0755 "$candidate" "$1/$MJ_ROOT/bin/$MJ_BINARY-mcp" 2>/dev/null || true
  [ -x "$candidate" ] || fail "the unpacked $MJ_BINARY is not executable" "Nothing was installed."

  reported=$("$candidate" version 2>/dev/null | sed -n "s/^$MJ_BINARY \\(.*\\)\$/\\1/p" | head -n 1)
  [ "$reported" = "$MJ_VERSION" ] || fail "the unpacked executable reports another version" \
    "release:  v$MJ_VERSION" \
    "reported: ${reported:-nothing}" \
    "This is what a mismatched release looks like. Nothing was installed."
}

# The launcher in bin/ is shell and answers `version` without loading the native
# executable, so it says nothing about whether this machine can run the release. A glibc
# build needs the glibc it was linked against or newer: Ubuntu 18.04 has 2.27, and a build
# from a current runner needs 2.32 and more, which the loader reports as
# "version `GLIBC_2.32' not found" before main. So the native executable itself is run.
# Any failure to start counts, not only the loader's: a crash or a refused exec on this
# machine is as much a reason to try the other build. $MJ_PROBE keeps what it said.
probe_native() {
  native=$1
  MJ_RUNS=1
  MJ_PROBE=''
  [ "$MJ_OS" = linux ] || return 0
  [ -f "$native" ] || fail "the archive holds no $MJ_ROOT/libexec/$MJ_BINARY-cli" \
    "artifact: $MJ_ARTIFACT" "The launcher has no executable to run. Nothing was installed."
  chmod 0755 "$native" 2>/dev/null || true
  if MJ_PROBE=$("$native" --version 2>&1 >/dev/null); then return 0; fi
  MJ_RUNS=0
  MJ_PROBE=$(printf '%s\n' "$MJ_PROBE" | grep -m 1 'GLIBC\|not found\|No such file' \
    || printf '%s\n' "$MJ_PROBE" | head -n 1)
  return 0
}

main() {
  parse_arguments "$@"
  MJ_TMP=$(mktemp -d 2>/dev/null || mktemp -d -t majordomus) || {
    printf '%s: cannot create a temporary directory\n' "$MJ_PROGRAM" >&2; exit 1; }
  trap cleanup EXIT INT TERM HUP

  MJ_OS=$(detect_os)
  MJ_ARCH=$(detect_arch)
  MJ_LIBC=$(detect_libc)
  debug "detected os=$MJ_OS arch=$MJ_ARCH libc=$MJ_LIBC"
  resolve_target "$MJ_OS" "$MJ_ARCH" "$MJ_LIBC"
  [ -n "$MJ_TARGET" ] || refuse_platform ''
  if [ "$MJ_TARGET_STATUS" = unavailable ]; then
    refuse_platform "This platform is declared and not built: $(unavailable_reason "$MJ_TARGET")"
  fi
  debug "resolved target $MJ_TARGET ($MJ_TARGET_STATUS)"

  if [ "$MJ_DRY_RUN" = 1 ]; then
    cat <<PLATFORM
$MJ_PROGRAM — dry run, nothing will be changed

  operating system    $MJ_OS (uname -s: $(uname -s 2>/dev/null || echo '?'))
  architecture        $MJ_ARCH (uname -m: $(uname -m 2>/dev/null || echo '?'))
  C library           $MJ_LIBC
  target              $MJ_TARGET ($MJ_TARGET_STATUS)
PLATFORM
    # The target above is a first choice on glibc: the probe after download decides.
    if [ "$MJ_LIBC" = gnu ]; then
      printf '  %-19s %s\n' 'probe' \
        'the glibc build is run once verified; if it does not start, the musl build is used'
    fi
  fi

  resolve_base_url
  step "Resolving the release ..."
  resolve_release

  current=$(installed_version || true)
  if [ -n "$current" ] && [ "$MJ_FORCE" = 0 ]; then
    if [ "$current" = "$MJ_VERSION" ]; then
      say "$MJ_BINARY v$MJ_VERSION is already installed at $MJ_INSTALL_DIR/$MJ_BINARY."
      # A dry run changes nothing, and initialising a repository is a change (I2942).
      if [ "$MJ_INIT" = 1 ] && [ "$MJ_DRY_RUN" = 1 ]; then
        say "dry run: would run $MJ_BINARY init$( [ "$MJ_PERSONAL" = 1 ] && echo ' --personal') in $(pwd); nothing was changed."
      elif [ "$MJ_INIT" = 1 ]; then
        run_init
      fi
      exit 0
    fi
    if [ "$MJ_PINNED" = 0 ] && version_ge "$current" "$MJ_VERSION"; then
      say "$MJ_BINARY v$current is installed and is newer than the latest stable release (v$MJ_VERSION); nothing was changed."
      say "Install it anyway with --force, or pin a version with --version v$MJ_VERSION."
      exit 0
    fi
  fi

  if [ "$MJ_DRY_RUN" = 1 ]; then
    cat <<REPORT
  release metadata    $MJ_METADATA_URL
  resolved release    $MJ_TAG$( [ "$MJ_PINNED" = 1 ] && echo ' (pinned)' || echo ' (latest stable)')
  artifact            $MJ_ARTIFACT ($MJ_SIZE bytes)
  artifact URL        $MJ_URL
  sha-256             $MJ_SHA256
  installed tree      $MJ_PREFIX/versions/$MJ_VERSION
  launchers           $MJ_INSTALL_DIR/$MJ_BINARY, $MJ_INSTALL_DIR/$MJ_BINARY-mcp
  already installed   ${current:-none}
  would run init      $( [ "$MJ_INIT" = 1 ] && { [ "$MJ_PERSONAL" = 1 ] && echo 'yes (personal)' || echo yes; } || echo no)
REPORT
    exit 0
  fi

  fetch_artifact
  if [ "$MJ_RUNS" = 0 ]; then
    [ "$MJ_LIBC" = gnu ] || fail "the release's executable does not start on this machine" \
      "artifact: $MJ_ARTIFACT" "probe: ${MJ_PROBE:-the executable did not start}" \
      "Nothing was installed."
    say "The glibc build cannot run here: ${MJ_PROBE:-its executable did not start}."
    say "Installing the statically linked musl build of the same release instead."
    rm -rf "${MJ_TMP:?}/${MJ_ARTIFACT:?}" "${MJ_PROBE_DIR:?}"
    MJ_LIBC=musl
    resolve_target "$MJ_OS" "$MJ_ARCH" "$MJ_LIBC"
    [ -n "$MJ_TARGET" ] && [ "$MJ_TARGET_STATUS" != unavailable ] || fail \
      "this machine cannot run the glibc build, and no musl build is offered for it" \
      "probe: ${MJ_PROBE:-the executable did not start}" "Nothing was installed."
    resolve_artifact
    fetch_artifact
    [ "$MJ_RUNS" = 1 ] || fail "the release's executable does not start on this machine" \
      "artifact: $MJ_ARTIFACT" "probe: ${MJ_PROBE:-the executable did not start}" \
      "Nothing was installed."
  fi

  mkdir -p "$MJ_PREFIX" || fail "cannot create the installation prefix" \
    "prefix: $MJ_PREFIX" \
    "Choose another with --prefix. This installer never uses sudo."
  [ -w "$MJ_PREFIX" ] || fail "the installation prefix is not writable" \
    "prefix: $MJ_PREFIX" \
    "Choose another with --prefix, or make it writable. This installer never uses sudo."
  mkdir -p "$MJ_INSTALL_DIR" || fail "cannot create the launcher directory" \
    "directory: $MJ_INSTALL_DIR" \
    "Choose another with --install-dir. This installer never uses sudo."
  [ -w "$MJ_INSTALL_DIR" ] || fail "the launcher directory is not writable" \
    "directory: $MJ_INSTALL_DIR" \
    "Choose another with --install-dir, or make it writable. This installer never uses sudo."

  rm -rf "$MJ_PROBE_DIR"
  lock_prefix
  sweep_interrupted
  stage_artifact

  step "Installing ..."
  install_tree

  printf '\n%s%s v%s installed successfully.%s\n\n' "$mj_colour_on" "$MJ_BINARY" "$MJ_VERSION" "$mj_colour_off" >&2
  printf 'Binary:\n  %s\n\n' "$MJ_INSTALL_DIR/$MJ_BINARY" >&2
  printf 'Verified:\n  %s\n\n' "$MJ_VERIFIED" >&2
  if path_hint; then
    printf 'Verify:\n  %s --version\n\nStart:\n  %s init\n' "$MJ_BINARY" "$MJ_BINARY" >&2
  else
    printf '%s is not on your PATH. Add it:\n\n  export PATH="%s:$PATH"\n\n' \
      "$MJ_INSTALL_DIR" "$MJ_INSTALL_DIR" >&2
    case "${SHELL:-}" in
      */fish) printf 'For fish, add to ~/.config/fish/config.fish:\n  fish_add_path %s\n\n' "$MJ_INSTALL_DIR" >&2 ;;
      */zsh)  printf 'For zsh, add that line to ~/.zshrc.\n\n' >&2 ;;
      */bash) printf 'For bash, add that line to ~/.bashrc (or ~/.bash_profile on macOS).\n\n' >&2 ;;
    esac
    printf 'Then:\n  %s --version\n  %s init\n' "$MJ_BINARY" "$MJ_BINARY" >&2
  fi
  printf '\nDocumentation: %s/docs/install/\n' "$MJ_BASE_URL" >&2

  [ "$MJ_INIT" = 1 ] && run_init
  exit 0
}

# With --personal the claim is checked twice, by two programs that share nothing: init holds
# its own result to the repository's status, and this script — which did not write the
# layer — reads the status before and after and compares them itself. A difference is a
# failed install, said where the person is still looking.
run_init() {
  printf '\n' >&2
  if [ "$MJ_PERSONAL" = 1 ]; then
    command -v git >/dev/null 2>&1 || fail "--personal needs git, and there is none on the PATH" \
      "$MJ_BINARY is installed at $MJ_INSTALL_DIR/$MJ_BINARY and works; nothing was initialised."
    git rev-parse --show-toplevel >/dev/null 2>&1 || fail "--personal needs a git repository" \
      "directory: $(pwd)" \
      "A personal layer is kept apart through the repository's own exclude file, and there is no repository here." \
      "$MJ_BINARY is installed at $MJ_INSTALL_DIR/$MJ_BINARY and works; nothing was initialised."
    personal_before=$(git status --porcelain --untracked-files=all 2>/dev/null)
    step "Running $MJ_BINARY init --personal in $(pwd) ..."
    if "$MJ_INSTALL_DIR/$MJ_BINARY" init --personal; then
      personal_after=$(git status --porcelain --untracked-files=all 2>/dev/null)
      [ "$personal_before" = "$personal_after" ] || fail "the personal install changed what this repository shows" \
        "git status read differently after '$MJ_BINARY init --personal' than before it." \
        "See it with: git status --porcelain --untracked-files=all"
      [ -z "$(git ls-files -- .ai 2>/dev/null)" ] || fail "the personal install left tracked files under .ai/" \
        "See them with: git ls-files .ai"
      printf '\nVerified (personal):\n  git status reads the same as before the install\n  nothing under .ai/ is tracked or staged\n  the cover is %s/info/exclude, which git never commits, pushes or clones\n  to propose the layer to the team later: %s init --extend --shared\n' \
        "$(git rev-parse --git-common-dir 2>/dev/null)" "$MJ_BINARY" >&2
      return 0
    fi
    code=$?
    printf '\n%s: installation succeeded; the personal initialisation did not.\n' "$MJ_PROGRAM" >&2
    printf '  %s is installed at %s and works.\n' "$MJ_BINARY" "$MJ_INSTALL_DIR/$MJ_BINARY" >&2
    printf '  "%s init --personal" exited %s in %s. Read its output above.\n' "$MJ_BINARY" "$code" "$(pwd)" >&2
    exit "$code"
  fi
  step "Running $MJ_BINARY init in $(pwd) ..."
  if "$MJ_INSTALL_DIR/$MJ_BINARY" init; then
    return 0
  fi
  code=$?
  printf '\n%s: installation succeeded; initialisation did not.\n' "$MJ_PROGRAM" >&2
  printf '  %s is installed at %s and works.\n' "$MJ_BINARY" "$MJ_INSTALL_DIR/$MJ_BINARY" >&2
  printf '  "%s init" exited %s in %s. Read its output above, then run it again where you meant to.\n' \
    "$MJ_BINARY" "$code" "$(pwd)" >&2
  exit "$code"
}

main "$@"

# majordomus-covers: none
# I5384: the installer names the C library the machine's own programs use, not any loader it
# finds. A glibc machine with the musl package holds both loaders, and the installer read
# musl's and chose the build for the other library.
#
# detect_libc is run as the installer has it, over a machine laid out under $T: its /lib and
# /bin/sh are that machine's, and getconf and ldd answer only where the machine has them.
. "$ROOT/test/lib.sh"
INSTALLER="$ROOT/site/static/install.sh"

# the installer's own function, with the paths it reads moved under $M
sed -n '/^detect_libc() {/,/^}/p' "$INSTALLER" | sed -e 's# /lib# "$M"/lib#g' -e 's#/bin/sh#"$M"/bin/sh#g' > "$T/detect.sh"
grep -q '"$M"/lib' "$T/detect.sh" || { echo "    detect_libc could not be read from the installer"; exit 1; }

machine() { # <name> <loader /bin/sh names, or -> [loaders on disk...]
  export M="$T/$1"; interp=$2; shift 2; mkdir -p "$M/bin" "$M/lib" "$M/lib64" "$M/tools"
  if [ "$interp" = - ]; then printf 'ELF\0\0static\0' > "$M/bin/sh"
  else printf 'ELF\0\1\2\377\0%s\0libc\0' "$interp" > "$M/bin/sh"; fi
  for loader in "$@"; do : > "$M$loader"; done
  for tool in tr grep head; do ln -s "$(command -v "$tool")" "$M/tools/$tool"; done
}
tool() { # <name> <script body>
  printf '#!/bin/sh\n%s\n' "$2" > "$M/tools/$1"; chmod 755 "$M/tools/$1"
}
reads() { # <what it must say> <why>
  got="$(MJ_OS="${3:-linux}" PATH="$M/tools" /bin/sh -c ". '$T/detect.sh'; detect_libc" 2>&1)"
  [ "$got" = "$1" ] || { echo "    $2 is read as '$got', not $1"; exit 1; }
}
GNU=/lib64/ld-linux-x86-64.so.2; MUSL=/lib/ld-musl-x86_64.so.1

machine glibc-with-musl "$GNU" "$GNU" "$MUSL"
reads gnu "a glibc machine that also has the musl package"
machine musl-with-glibc "$MUSL" "$GNU" "$MUSL"
reads musl "a musl machine that also has a glibc loader"
machine alpine "$MUSL" "$MUSL"
tool ldd 'echo "musl libc (x86_64)" >&2; exit 1'
reads musl "a musl machine"

# a /bin/sh that names no loader leaves the question to the C library's own tools
machine static-getconf - "$GNU" "$MUSL"
tool getconf 'echo "glibc 2.39"'
reads gnu "a glibc machine with a static /bin/sh and getconf"
machine static-ldd-gnu - "$GNU" "$MUSL"
tool ldd 'echo "ldd (Ubuntu GLIBC 2.39) 2.39"'
reads gnu "a glibc machine with a static /bin/sh and ldd"
machine static-ldd-musl - "$GNU" "$MUSL"
tool ldd 'echo "musl libc (x86_64)" >&2; exit 1'
reads musl "a musl machine with a static /bin/sh and ldd"

# with no tool either, the loaders on disk are what is left; the static build when both are
machine loaders-both - "$GNU" "$MUSL"; reads musl "a machine that says nothing and has both loaders"
machine loader-gnu - "$GNU"; reads gnu "a machine that says nothing and has glibc's loader"
machine nothing -; reads unknown "a machine that says nothing"
reads none "macOS" macos

echo "    installer: the C library is the one /bin/sh is loaded by, then what getconf and ldd say, then a loader on disk"

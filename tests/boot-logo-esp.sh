#!/bin/bash
# Runs bootlogo.rs's ROOT_SCRIPT against a fake, already-mounted ESP (PATH shims for lsblk/findmnt). No root.
set -u
rs=${1:-src/daemon/bootlogo.rs}
t=$(mktemp -d)
script=$(awk '/^const ROOT_SCRIPT: &str = r#"/{f=1; sub(/^.*r#"/, ""); print; next} f && /^"#;/{exit} f' "$rs")
mkdir -p "$t/bin" "$t/esp" "$t/esp2"
printf '#!/bin/sh\necho "/dev/fake1 c12a7328-f81f-11d2-ba4b-00a0c93ec93b 0 0"\necho "/dev/fake2 c12a7328-f81f-11d2-ba4b-00a0c93ec93b 0 0"\necho "/dev/usb c12a7328-f81f-11d2-ba4b-00a0c93ec93b 1 1"\necho "/dev/root 0fc63daf-8483-4772-8e79-3d69d8477de4 0 0"\n' > "$t/bin/lsblk"
printf '#!/bin/sh\ncase "$4" in /dev/fake1) echo %s;; /dev/fake2) echo %s;; esac\n' "$t/esp" "$t/esp2" > "$t/bin/findmnt"
chmod +x "$t/bin/"*
export PATH="$t/bin:$PATH"
printf 'GIF89a-one' > "$t/a.gif"; printf 'jpeg-two' > "$t/b.jpg"
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
sh -c "$script" sh "$t/a.gif" gif; check "apply gif exits 0" '[ $? -eq 0 ]'
check "gif on both ESPs" 'cmp -s "$t/a.gif" "$t/esp/EFI/OEM/AcerLogo.gif" && cmp -s "$t/a.gif" "$t/esp2/EFI/OEM/AcerLogo.gif"'
sh -c "$script" sh "$t/b.jpg" jpg
check "jpg replaces gif" '[ -f "$t/esp/EFI/OEM/AcerLogo.jpg" ] && [ ! -e "$t/esp/EFI/OEM/AcerLogo.gif" ] && [ ! -e "$t/esp/EFI/OEM/AcerLogo.new" ]'
sh -c "$script" sh "" ""; rc=$?
check "restore exits 0 and removes both" '[ $rc -eq 0 ] && [ -z "$(find "$t/esp/EFI/OEM" "$t/esp2/EFI/OEM" -type f)" ]'
# a full ESP: df reports 1 MiB free
printf '#!/bin/sh\necho Avail; echo 1048576\n' > "$t/bin/df"; chmod +x "$t/bin/df"
sh -c "$script" sh "$t/a.gif" gif 2>"$t/err"; rc=$?
check "low space refused, nothing written" '[ $rc -ne 0 ] && grep -q "not enough free space" "$t/err" && [ ! -e "$t/esp/EFI/OEM/AcerLogo.gif" ]'
rm "$t/bin/df"
sh -c "$script" sh "$t/a.gif" gif
printf '#!/bin/sh\nexit 1\n' > "$t/bin/cp"; chmod +x "$t/bin/cp"
sh -c "$script" sh "$t/b.jpg" jpg 2>/dev/null; rc=$?
check "failed copy keeps the old logo" '[ $rc -ne 0 ] && cmp -s "$t/a.gif" "$t/esp/EFI/OEM/AcerLogo.gif" && [ ! -e "$t/esp/EFI/OEM/AcerLogo.new" ]'
printf '#!/bin/sh\necho "/dev/root 0fc63daf-8483-4772-8e79-3d69d8477de4 0 0"\n' > "$t/bin/lsblk"
sh -c "$script" sh "$t/a.gif" gif 2>"$t/err"; rc=$?
check "no ESP is an error" '[ $rc -ne 0 ] && grep -q "no EFI system partition" "$t/err"'
rm -r "$t"
exit $fail

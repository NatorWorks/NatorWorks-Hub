#!/bin/sh
# Helfer des NatorWorks Hub. Wird nach der Passwortabfrage mit Systemrechten gestartet.
# Aufruf: hub-helper install-deb|install-rpm|remove-deb|remove-rpm  DATEI/PAKET ...
PATH=/usr/sbin:/usr/bin:/sbin:/bin
DEBIAN_FRONTEND=noninteractive
export PATH DEBIAN_FRONTEND
aktion=$1
shift
n=0
for a in "$@"; do
  case "$aktion" in
    install-*) case "$a" in /*) ;; *) echo "NWHUB FAIL $n"; n=$((n+1)); continue ;; esac ;;
    remove-*) case "$a" in ''|-*|*[!A-Za-z0-9.+_-]*) echo "NWHUB FAIL $n"; n=$((n+1)); continue ;; esac ;;
  esac
  case "$aktion" in
    install-deb) apt-get install -y --no-remove -o DPkg::Lock::Timeout=180 -o Dpkg::Options::=--force-confold "$a" ;;
    remove-deb) apt-get remove -y -o DPkg::Lock::Timeout=180 "$a" ;;
    install-rpm) if command -v dnf >/dev/null; then dnf install -y "$a"; else zypper --non-interactive --no-gpg-checks install "$a"; fi ;;
    remove-rpm) if command -v dnf >/dev/null; then dnf remove -y "$a"; else zypper --non-interactive remove "$a"; fi ;;
    *) exit 2 ;;
  esac 2>&1 </dev/null
  if [ $? -eq 0 ]; then echo "NWHUB OK $n"; else echo "NWHUB FAIL $n"; fi
  n=$((n+1))
done

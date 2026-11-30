#!/bin/sh
# Prints "<mac> <flash size in bytes>" of the ESP chip espflash connects to.
# MAC is lower case without separators. Arguments are passed on to espflash (e.g. --port).
# Connecting resets the chip, but nothing is written.
set -eu

info=$(espflash board-info "$@")
mac=$(printf '%s\n' "$info" | sed -n 's/^MAC address:[[:space:]]*//p' | tr -d ':' | tr 'A-F' 'a-f')
megabytes=$(printf '%s\n' "$info" | sed -n 's/^Flash size:[[:space:]]*\([0-9][0-9]*\)MB.*/\1/p')

if ! printf '%s' "$mac" | grep -Eq '^[0-9a-f]{12}$' || [ -z "$megabytes" ]; then
    echo "could not read MAC address and flash size from espflash board-info:" >&2
    printf '%s\n' "$info" >&2
    exit 1
fi

echo "$mac $((megabytes * 1024 * 1024))"

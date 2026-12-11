#!/bin/sh
# After installing or removing the Manager's udev rules: apply them to pedals already plugged in.
if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules || true
    udevadm trigger --subsystem-match=hidraw --subsystem-match=tty || true
fi
exit 0

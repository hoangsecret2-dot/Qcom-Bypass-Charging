#!/system/bin/sh
SKIPUNZIP=0

ARCH_VAL=$(getprop ro.product.cpu.abi)
case "$ARCH_VAL" in
  arm64*) ;;
  *) abort "! Only arm64-v8a / aarch64 devices are supported." ;;
esac

if [ ! -e /sys/class/qcom-battery/night_charging ]; then
  ui_print "! Warning: /sys/class/qcom-battery/night_charging not found on this kernel."
else
  ui_print "- Detected /sys/class/qcom-battery/night_charging (hardware bypass ready)"
fi

set_perm_recursive "$MODPATH" 0 0 0755 0644
set_perm "$MODPATH/bin/qcom_bypass" 0 0 0755
set_perm "$MODPATH/service.sh" 0 0 0755
set_perm "$MODPATH/action.sh" 0 0 0755
set_perm "$MODPATH/uninstall.sh" 0 0 0755

ui_print "- Installed Qcom Bypass Charging (no /system or /vendor mounts)"

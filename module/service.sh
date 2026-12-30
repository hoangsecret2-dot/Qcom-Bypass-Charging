#!/system/bin/sh
MODDIR=${0%/*}
BIN="$MODDIR/bin/qcom_bypass"

until [ "$(getprop sys.boot_completed)" = "1" ]; do
  sleep 2
done
sleep 3

if [ -x "$BIN" ]; then
  pkill -x qcom_bypass 2>/dev/null
  nohup "$BIN" daemon >/dev/null 2>&1 &
fi

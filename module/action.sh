#!/system/bin/sh
MODDIR=${0%/*}
BIN="$MODDIR/bin/qcom_bypass"

if [ ! -x "$BIN" ]; then
  echo "Binary missing: $BIN"
  exit 1
fi

"$BIN" cycle

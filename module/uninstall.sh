#!/system/bin/sh
pkill -x qcom_bypass 2>/dev/null
if [ -w /sys/class/qcom-battery/night_charging ]; then
  echo 0 > /sys/class/qcom-battery/night_charging
fi
rm -rf /data/adb/qcom_bypass

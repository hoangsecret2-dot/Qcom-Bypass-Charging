# Qcom Bypass Charging (SukiSU / KernelSU)

Module điều khiển **bypass sạc phần cứng (`night_charging`)** và tùy chọn **`sconfig = 10`** cho các máy Qualcomm `qcom,pmic_glink:qcom,battery_charger` (đã test 0 mA trên Xiaomi 12 / HyperOS 3).

## Thiết kế sạch cho môi trường root
- **Không** mount `/system`, `/vendor`, `/product` (không cần Metamodule / OverlayFS).
- **Không** Zygisk, **không** KPM, **không** tạo file tạm trong `/data/local/tmp`.
- Binary Rust tĩnh (`aarch64-unknown-linux-musl`, 0 crate ngoài), lắng nghe trực tiếp `NETLINK_KOBJECT_UEVENT` (`power_supply`) nên gần như **0% CPU** khi chơi game.
- Có sẵn **WebUI** trong SukiSU và nút **Action** chuyển nhanh chế độ (`Auto` -> `Bypass` -> `Charge 100%`).

## Cách build qua GitHub Actions
1. Tạo repo mới trên GitHub và push toàn bộ thư mục này lên nhánh `main`.
2. Vào tab **Actions** -> chờ workflow `Build Qcom Bypass Module` chạy xong -> tải file `QcomBypass_v1.0.0.zip` ở mục **Artifacts** (hoặc tạo tag `v1.0.0` để tự động xuất Release).
3. Flash `.zip` trong SukiSU Manager và khởi động lại.

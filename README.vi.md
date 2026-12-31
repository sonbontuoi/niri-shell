# niri-shell

Shell nhẹ cho [niri](https://github.com/niri-wm/niri), viết bằng Rust. Nó thêm cho niri những phần của một máy để bàn đầy đủ: dock, thanh trên, bảng chỉnh nhanh, thông báo, màn khóa, Cài đặt và trình quản lý tệp, cùng một kiểu kính mờ và một kiểu chuyển động.

![Mở bảng chỉnh nhanh, lịch, bảng app và chọn cửa sổ từ dock](assets/demo.webp)

[English](README.md)

## Có gì

**Dùng hằng ngày**
- Dock có các app đã ghim. Đứng chuột ở icon để chọn cửa sổ, bấm để gọi lại cửa sổ đã thu nhỏ.
- Thanh trên có workspace, đồng hồ, khay ứng dụng, bộ gõ, mạng, âm thanh và pin.
- Bảng chỉnh nhanh: Wi-Fi, Bluetooth, âm thanh, độ sáng, nền tối, đèn đêm, im lặng.
- Thông báo và lịch chung một bảng, có lịch âm và nút điều khiển nhạc đang phát.
- Bảng app, gõ phép tính vào ô tìm là ra kết quả.
- Lịch sử clipboard, cả chữ lẫn ảnh.

**Cửa sổ**
- Một phím để xếp hàng hoặc thả tự do các cửa sổ.
- Thu nhỏ thật, bằng phím hoặc bằng nút trên cửa sổ.
- Chụp và quay một vùng, một cửa sổ hay cả màn hình.
- Nối, chép hình hay đổi màn hình bằng `Super+P`.

**App riêng**
- Cài đặt: mạng, VPN, Bluetooth, màn hình, âm thanh, nguồn, bàn phím và phím tắt, giao diện, app mặc định, người dùng...
- Files: thẻ, tìm kiếm, tệp nén, thùng rác, hoàn tác.
- Màn khóa, hộp hỏi mật khẩu và màn hình đăng nhập (tùy chọn).

Nó cũng nhẹ: shell dùng khoảng 50 MB RAM và không tốn CPU khi không có gì chuyển động.

## Xem gần hơn

| | |
|---|---|
| ![Cửa sổ tự do](assets/desktop.webp) Cửa sổ thả tự do | ![Cửa sổ xếp hàng](assets/tiled.webp) Cửa sổ xếp hàng |
| ![Chỉnh nhanh](assets/quick-settings.webp) Chỉnh nhanh | ![Thông báo và lịch](assets/calendar.webp) Thông báo và lịch |
| ![Bảng app](assets/apps.webp) Bảng app | ![Danh sách cửa sổ trên dock](assets/windows.webp) Chọn cửa sổ từ dock |
| ![Cài đặt](assets/settings.webp) Cài đặt | ![Màn khóa](assets/lock.webp) Màn khóa |

## Cài

Dành cho Arch Linux và các bản dựa trên Arch.

```sh
git clone https://github.com/sonbontuoi/niri-shell
cd niri-shell
./setup.sh
```

Xong thì đăng xuất rồi chọn **niri** ở màn hình đăng nhập.

Script dựng hai gói nên lần đầu hơi lâu: niri 26.12 có thêm bản vá nhỏ, và chính niri-shell. Nó hỏi trước khi cài, và lo luôn:

- **Cấu hình niri.** Nếu bạn đã có thì nó sao lưu trước, rồi cho chọn dùng bản của shell hoặc giữ bản cũ và thêm phím tắt.
- **Bộ gõ.** Tiếng Việt, Trung, Nhật hoặc Hàn bằng Fcitx 5. Đổi bằng `Ctrl+Space`.
- **Lịch sử clipboard**, terminal, chia sẻ màn hình và app X11.

Muốn quay về như trước:

```sh
./setup.sh --remove
```

## Phím tắt

| Phím | |
|---|---|
| `Super` | Xem mọi workspace |
| `Super+D` | Mọi app |
| `Super+T` | Terminal |
| `Super+1` … `Super+9` | Mở hoặc chuyển tới app trên dock |
| `Super+G` | Xếp hàng hoặc thả tự do |
| `Super+Q` / `Super+Shift+Q` | Thu nhỏ / gọi lại |
| `Super+M` | Phóng to |
| `Alt+F4` | Đóng |
| `Super+V` | Lịch sử clipboard |
| `Super+Shift+S` | Chụp hoặc quay màn hình |
| `Super+P` | Chọn cách dùng màn hình |
| `Super+L` | Khóa máy |
| `Super+I` | Cài đặt |

Đổi được hết trong Cài đặt › Chuột và bàn phím.

## Nên biết

- Dự án còn mới, đang dùng hằng ngày trên một máy bàn hai màn hình với card NVIDIA. Laptop và card khác được thử ít hơn.
- Với niri chưa vá, shell vẫn chạy nhưng nút thu nhỏ trên cửa sổ không có tác dụng.
- Giao diện có tiếng Anh và tiếng Việt.

## Giấy phép

[GPL-3.0-or-later](LICENSE), giống niri.

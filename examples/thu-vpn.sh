#!/usr/bin/env bash
if [ "$1" != trong ]; then
  cd "$(dirname "$0")/.." && cargo build --quiet --example vpn || exit 1
  exec timeout 120 unshare -Urnmp --fork --mount-proc bash examples/thu-vpn.sh trong
fi
mount -t tmpfs t /run
mount -t sysfs -o ro s /sys
export HOME=/run/nha GIA=/run/gia DBUS_SYSTEM_BUS_ADDRESS=unix:path=/run/dbus/system_bus_socket LC_ALL=C.UTF-8
unset TERM COLUMNS
mkdir -p /run/{dbus,NetworkManager,etc/system-connections,var,vpn,tep,bin} $HOME $GIA
mount --bind /run/etc /etc/NetworkManager
mount --bind /run/var /var/lib/NetworkManager
lib=/usr/lib/NetworkManager
cp $lib/VPN/nm-openvpn-service.name $lib/libnm-vpn-plugin-openvpn.so /usr/lib/nm-openvpn-service* /run/vpn
sed -i -E 's#^program=.*/#program=/run/vpn/#; s#^plugin=#plugin=/run/vpn/#' /run/vpn/nm-openvpn-service.name
mount --bind /run/vpn $lib/VPN
export NM_VPN_PLUGIN_DIR=/run/vpn
install -m 755 examples/gia/openvpn /run/openvpn && mount --bind /run/openvpn /usr/bin/openvpn
install -m 755 examples/gia/secret-tool /run/bin && export PATH=/run/bin:$PATH
ip link set lo up && ip link add d0 type dummy && ip link set d0 up

cat > /run/bus.conf << 'E'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>system</type><listen>unix:path=/run/dbus/system_bus_socket</listen><auth>EXTERNAL</auth>
<policy context="default"><allow user="*"/><allow own="*"/><allow send_type="method_call"/><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/></policy></busconfig>
E
dbus-daemon --config-file=/run/bus.conf --nofork 2> /run/bus.log &
bus=$!
sleep 0.5
printf '[main]\nplugins=keyfile\ndns=none\nauth-polkit=false\n' > /etc/NetworkManager/NetworkManager.conf
NetworkManager --no-daemon > /run/nm.log 2>&1 &
manager=$!
for _ in $(seq 40); do nmcli general status > /dev/null 2>&1 && break; sleep 0.2; done
nmcli connection add type dummy ifname d0 con-name nen ipv4.method manual ipv4.addresses 10.9.9.2/24 ipv4.gateway 10.9.9.1 > /dev/null
nmcli connection up nen > /dev/null

work=$PWD
cd /run/tep || exit 1
openssl req -x509 -newkey rsa:2048 -nodes -keyout mo.pem -out ca.pem -days 2 -subj /CN=thu 2> /dev/null
openssl rsa -aes256 -in mo.pem -out kin.pem -passout pass:mokhoa 2> /dev/null
file() {
  printf 'client\ndev tun\nproto udp\nremote 192.0.2.1 1194\nauth-user-pass\n<ca>\n%s\n</ca>\n' "$(cat ca.pem)"
  [ -n "$1" ] && printf '<cert>\n%s\n</cert>\n<key>\n%s\n</key>\n' "$(cat ca.pem)" "$(cat "$1")"
}
file > ten.ovpn
file kin.pem > kin.ovpn
for name in ten kin; do nmcli connection import type openvpn file $name.ovpn > /dev/null; done
cd "$work" || exit 1

check() { [ "$2" = "$3" ] && echo "ĐẠT  $1" || echo "HỎNG $1: được «$2», cần «$3»"; }
enter() { target/debug/examples/vpn "$@" > /run/noi.txt 2>&1; tail -1 /run/noi.txt; }
sent() { cat /run/nhan.txt; true > /run/nhan.txt; }
state() { nmcli -t -f NAME,STATE connection show | sed -n "s/^$1://p"; }
touch /run/nhan.txt

check "sai mật khẩu thì báo bị từ chối" "$(enter ten an sai)" "vào: Ok(false)"
check "mật khẩu sai chỉ gửi đi một lần" "$(sent | wc -l)" 1
check "bị từ chối thì không nhớ" "$(ls $GIA | grep -c khoa)" 0
long="dung \\ \"$(printf 'x%.0s' $(seq 90)) "
check "tên và mật khẩu có ký tự lạ vẫn vào được" "$(enter ten 'an,b\c' "$long")" "vào: Ok(true)"
check "đã nối" "$(state ten)" activated
check "máy chủ nhận đúng từng chữ" "$(sent)" "username \"Auth\" \"an,b\\\\c\" password \"Auth\" \"$(sed 's/[\\" ]/\\&/g' <<< "$long")\""
check "nhớ đúng từng chữ" "$(cat $GIA/khoa-password; echo .)" "$long."
nmcli connection down ten > /dev/null
check "lần sau vào thẳng" "$(enter ten; grep nhớ /run/noi.txt)" "$(printf 'vào: Ok(true)\nđã nhớ: true')"
nmcli connection down ten > /dev/null
rm -f $GIA/khoa-*
check "khóa có mật khẩu riêng thì hỏi cả hai" "$(enter kin an dung2 mokhoa; grep hỏi /run/noi.txt)" "$(printf 'vào: Ok(true)\nhỏi: Some("") ["password", "cert-pass"]')"
nmcli connection down kin > /dev/null
rm -f $GIA/khoa-*
check "máy chủ im thì báo" "$(enter ten an im)" 'vào: Err("The VPN server did not answer")'
sleep 0.5
check "và không để kết nối treo" "$(state ten)" ""
check "mật khẩu không nằm trong lệnh" "$(grep -c 'dung\|mokhoa' $GIA/goi.txt)" 0
kill $manager $bus
wait 2> /dev/null

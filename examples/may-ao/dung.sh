#!/usr/bin/env bash
set -e
R=$(dirname "$(dirname "$(dirname "$(realpath "$0")")")"); V=$R/target/may-ao; K=$(uname -r); D=$R/target/thu-cai-dat/dang-nhap/dem/niri-shell/login
[ -f "$D/niri.kdl" ] || { echo "chạy trước: bash examples/thu-cai-dat.sh dang-nhap"; exit 1; }
mkdir -p $R/target/greetd
[ -f $R/target/greetd/usr/bin/greetd ] || curl -sSfL -A curl "$(pacman -Sp greetd | grep -m1 /greetd-0)" | bsdtar -xf - -C $R/target/greetd
set +e
rm -rf $V; mkdir -p $V/ket; I=/dev/shm/niri-shell-may-ao; rm -rf $I; mkdir -p $I/{bin,mo-dun,etc,goc,host}
for m in netfs:fs/netfs/netfs 9pnet:net/9p/9pnet 9pnet_virtio:net/9p/9pnet_virtio 9p:fs/9p/9p; do zstd -dqf /usr/lib/modules/$K/kernel/${m#*:}.ko.zst -o $I/mo-dun/${m%%:*}.ko; done
cp /usr/lib/initcpio/busybox $I/bin/; mkdir -p $I/usr/lib; cp -L /usr/lib/{ld-linux-x86-64.so.2,libcrypt.so.2,libc.so.6} $I/usr/lib/; ln -s usr/lib $I/lib64; ln -s usr/lib $I/lib; cp /usr/bin/kmod $I/bin/insmod; cp /usr/bin/{mount,umount,switch_root} $I/bin/; for l in $(ldd /usr/bin/{kmod,mount,umount,switch_root} | grep -o '/usr/lib/[^ ]*' | sort -u); do cp -L $l $I/usr/lib/; done
E=$I/etc
for f in ld.so.cache ld.so.conf nsswitch.conf locale.conf environment profile shells login.defs protocols services bash.bashrc host.conf vconsole.conf; do cp -a /etc/$f $E/ 2>/dev/null; done
for d in pam.d security profile.d fonts dbus-1 polkit-1 X11 xdg libinput ld.so.conf.d udev gdm accountsservice pipewire gtk-3.0 gtk-4.0 fish zsh; do cp -a /etc/$d $E/ 2>/dev/null; done
rm -f $E/pam.d/greetd*
ln -s /usr/share/zoneinfo/Asia/Ho_Chi_Minh $E/localtime; ln -s ../usr/lib/os-release $E/os-release
me=$(id -un); grep -v "^$me:" /etc/passwd > $E/passwd; grep -v "^$me:" /etc/group | sed "s/\\b$me\\b//" > $E/group
grep -q '^greeter:' $E/passwd || { echo 'greeter:x:949:949:greetd greeter user:/:/bin/bash' >> $E/passwd; echo 'greeter:x:949:' >> $E/group; }
printf 'lan:x:1000:1000:Lan Anh:/home/lan:/bin/bash\nminh:x:1001:1001:Minh Quan:/home/minh:/usr/bin/fish\n' >> $E/passwd
printf 'lan:x:1000:\nminh:x:1001:\n' >> $E/group; sed -i 's/^\(video:.*\)$/\1greeter/' $E/group
hash=$(openssl passwd -6 mo-cua)
cut -d: -f1 $E/passwd | while read -r u; do case $u in lan|minh) echo "$u:$hash:20000:0:99999:7:::";; *) echo "$u:!:20000::::::";; esac; done > $E/shadow
echo thu > $E/hostname; echo 0123456789abcdef0123456789abcdef > $E/machine-id
mkdir -p $E/systemd/system/{multi-user.target.wants,getty.target.wants} $E/greetd $E/systemd/system/serial-getty@ttyS0.service.d
ln -s /usr/lib/systemd/system/gdm.service $E/systemd/system/display-manager.service
ln -s /usr/lib/systemd/system/multi-user.target $E/systemd/system/default.target
for u in systemd-homed systemd-userdbd systemd-networkd systemd-resolved systemd-timesyncd systemd-firstboot ldconfig systemd-journal-catalog-update systemd-update-done systemd-hwdb-update; do ln -sf /dev/null $E/systemd/system/$u.service; done
cp $R/target/greetd/etc/greetd/config.toml $E/greetd/
sed 's|ExecStart=greetd|ExecStart=/usr/local/bin/greetd|' $R/target/greetd/usr/lib/systemd/system/greetd.service > $E/systemd/system/greetd.service
cat > $E/systemd/system/thu.service <<'X'
[Unit]
After=multi-user.target dbus.service
[Service]
Type=idle
Environment=PATH=/usr/local/bin:/usr/bin
ExecStart=/usr/bin/bash /ket/trong-may.sh
[Install]
WantedBy=multi-user.target
X
ln -s ../thu.service $E/systemd/system/multi-user.target.wants/thu.service
cat > $I/init <<'X'
#!/bin/busybox sh
/bin/busybox mkdir -p /proc /sys /dev /goc
/bin/mount -t proc proc /proc; /bin/mount -t sysfs sys /sys; /bin/mount -t devtmpfs dev /dev
for m in netfs 9pnet 9pnet_virtio 9p; do /bin/insmod /mo-dun/$m.ko || echo "hỏng $m"; done
/bin/mount -t tmpfs -o mode=755,size=1200m goc /goc
cd /goc
/bin/busybox mkdir -p usr etc var tmp run home root proc sys dev ket srv opt boot
/bin/mount -t 9p -o trans=virtio,version=9p2000.L,ro,cache=loose,msize=524288 usr /goc/usr || /bin/busybox sh
/bin/mount -t 9p -o trans=virtio,version=9p2000.L,msize=524288 ket /goc/ket
/bin/mount -t tmpfs -o mode=755 local /goc/usr/local
/bin/busybox mkdir -p /goc/usr/local/bin
/bin/busybox cp /goc/ket/dua/* /goc/usr/local/bin/
/bin/busybox ln -s usr/bin bin; /bin/busybox ln -s usr/bin sbin; /bin/busybox ln -s usr/lib lib; /bin/busybox ln -s usr/lib lib64
/bin/busybox cp -a /etc/. /goc/etc/
/bin/busybox chown -R 0:0 /goc/etc /goc/usr/local; /bin/busybox chmod 600 /goc/etc/shadow; /bin/busybox chmod 1777 /goc/tmp
for u in lan:1000 minh:1001; do /bin/busybox mkdir -p /goc/home/${u%%:*}; /bin/busybox chown ${u##*:}:${u##*:} /goc/home/${u%%:*}; /bin/busybox chmod 700 /goc/home/${u%%:*}; done
/bin/umount /sys /proc
exec /bin/switch_root /goc /usr/lib/systemd/systemd
X
chmod +x $I/init
mkdir -p $V/ket/dua $V/ket/soan; cp $R/target/greetd/usr/bin/greetd $R/target/debug/niri-shell $V/ket/dua/; chmod 755 $V/ket/dua/*
cp $D/{config.toml,wallpaper} $V/ket/soan/
cp $R/src/login/setup.sh $V/ket/
sed '/^output/,/^}/d' $D/niri.kdl > $V/ket/soan/niri.kdl
cat > $V/ket/trong-may.sh <<'X'
exec > /ket/trong-may.txt 2>&1
set -x
bash /ket/setup.sh on /ket/soan /usr/local/bin/niri-shell; echo "cài: mã $?"
readlink /etc/systemd/system/display-manager.service
systemctl start graphical.target
sleep 6; systemctl --no-pager status greetd | head -40; loginctl
touch /ket/san-sang
for i in $(seq 400); do
  [ -e /ket/lenh.sh ] && { mv /ket/lenh.sh /ket/dang-lam.sh; bash /ket/dang-lam.sh > /ket/lenh.txt 2>&1; mv /ket/lenh.txt /ket/xong.txt; }
  sleep 0.3
done
X
(cd $I && find . | cpio -o -H newc --quiet -R 0:0 | gzip -1 > $V/initrd.gz)
rm -rf $I

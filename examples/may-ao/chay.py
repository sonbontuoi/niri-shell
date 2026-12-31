import json, os, socket, subprocess, time
V = os.path.join(os.path.dirname(os.path.realpath(__file__)), "../../target/may-ao")
V = os.path.realpath(V)
kernel = f"/usr/lib/modules/{os.uname().release}/vmlinuz"
for f in ("san-sang", "xong.txt", "trong-may.txt", "lenh.sh"):
    if os.path.exists(f"{V}/ket/{f}"): os.remove(f"{V}/ket/{f}")
qemu = subprocess.Popen(["nice", "-n", "5", "qemu-system-x86_64", "-enable-kvm", "-cpu", "host", "-smp", "4", "-m", "3000", "-nodefaults", "-no-reboot",
    "-kernel", kernel, "-initrd", f"{V}/initrd.gz", "-append", "console=ttyS0 loglevel=4 systemd.show_status=0 net.ifnames=0",
    "-serial", f"file:{V}/noi-tiep.txt", "-device", "virtio-vga-gl,xres=1280,yres=800", "-display", "egl-headless,rendernode=/dev/dri/renderD129",
    "-device", "virtio-keyboard-pci", "-device", "virtio-tablet-pci",
    "-virtfs", "local,path=/usr,mount_tag=usr,security_model=none,readonly=on,multidevs=remap",
    "-virtfs", f"local,path={V}/ket,mount_tag=ket,security_model=mapped-file",
    "-qmp", f"unix:{V}/qmp,server=on,wait=off"], stdout=open(f"{V}/qemu.txt", "w"), stderr=subprocess.STDOUT)
for _ in range(100):
    if os.path.exists(f"{V}/qmp"): break
    time.sleep(0.1)
line = socket.socket(socket.AF_UNIX); line.connect(f"{V}/qmp"); talk = line.makefile("rw")
talk.readline()
def do(what, **args):
    talk.write(json.dumps({"execute": what, "arguments": args}) + "\n"); talk.flush()
    while True:
        said = json.loads(talk.readline())
        if "return" in said or "error" in said: return said
do("qmp_capabilities")
NAMES = {"-": "minus", "\n": "ret", " ": "spc"}
def keys(text):
    for c in text:
        do("send-key", keys=[{"type": "qcode", "data": NAMES.get(c, c)}]); time.sleep(0.06)
def order(text, limit=20):
    if os.path.exists(f"{V}/ket/xong.txt"): os.remove(f"{V}/ket/xong.txt")
    open(f"{V}/ket/tam.sh", "w").write(text); os.rename(f"{V}/ket/tam.sh", f"{V}/ket/lenh.sh")
    for _ in range(limit * 5):
        if os.path.exists(f"{V}/ket/xong.txt"): return open(f"{V}/ket/xong.txt").read()
        time.sleep(0.2)
    return "không trả lời"
def ready(limit):
    for _ in range(limit * 5):
        if os.path.exists(f"{V}/ket/san-sang"): return True
        if qemu.poll() is not None: return False
        time.sleep(0.2)
    return False
def photo(uid, name):
    order(f"cd /run/user/{uid} && WAYLAND_DISPLAY=/run/user/{uid}/$(ls -d wayland-? | tail -1) XDG_RUNTIME_DIR=/run/user/{uid} grim /ket/{name}.png", 8)
def check(name, got, want):
    print(f"ĐẠT  {name}" if got == want else f"HỎNG {name}: được {got}, cần {want}")
def seat():
    return order("loginctl list-sessions --no-legend | awk '$4 == \"seat0\" {print $6}'").strip()
def sitting():
    return order("ps -o user= -p $(pgrep -x niri)").strip()
def leave(uid):
    order(f"NIRI_SOCKET=$(ls /run/user/{uid}/niri*.sock) niri msg action quit --skip-confirmation"); time.sleep(5)
try:
    check("máy ảo lên", ready(45), True); time.sleep(1.5); photo(949, "1-hien")
    check("màn hình đăng nhập chạy thật", seat(), "greeter")
    keys("sai\n"); time.sleep(3); photo(949, "2-sai")
    check("sai mật khẩu thì ở ngoài", seat(), "greeter")
    time.sleep(1); keys("mo-cua\n"); time.sleep(6); photo(1000, "3-trong-phien")
    check("sai rồi đúng thì vào", (seat(), sitting()), ("user", "lan"))
    check("kho khóa tự mở", order("journalctl -b -o cat | grep -c 'unlocked keyring'").strip(), "1")
    leave(1000); check("đăng xuất thì về màn hình đăng nhập", seat(), "greeter")
    do("send-key", keys=[{"type": "qcode", "data": "down"}]); time.sleep(0.6); keys("mo-cua\n"); time.sleep(6)
    check("đổi người", (seat(), sitting()), ("user", "minh"))
    leave(1001); check("nhớ người vừa vào", json.loads(order("cat /var/lib/niri-shell-login/niri-shell-login.json"))["last"], "minh")
    said = order("rm /usr/local/lib/niri-shell/niri-shell; systemctl restart greetd; for i in $(seq 60); do [ $(systemctl is-active gdm) = active ] && break; sleep 0.5; done; systemctl is-active greetd gdm", 45)
    check("hỏng hẳn thì GDM tự lên", said.split(), ["failed", "active"])
    order("bash /ket/setup.sh off"); check("tắt thì trả lại GDM", order("readlink /etc/systemd/system/display-manager.service").strip(), "/usr/lib/systemd/system/gdm.service")
finally:
    qemu.terminate(); qemu.wait()

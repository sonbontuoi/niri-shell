import ctypes
import os
import socket
import sys
import threading

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

folder = sys.argv[1]
DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(os.environ["DBUS_SYSTEM_BUS_ADDRESS"])
AGENT = "org.freedesktop.PolicyKit1.AuthenticationAgent"


def note(line):
    with open(f"{folder}/tra-loi.txt", "a") as out:
        out.write(line + "\n")


class Login(dbus.service.Object):
    @dbus.service.method("org.freedesktop.login1.Manager", in_signature="s", out_signature="o")
    def GetSession(self, name):
        return "/org/freedesktop/login1/session/_39"

    @dbus.service.method("org.freedesktop.login1.Manager", in_signature="ssss", out_signature="h")
    def Inhibit(self, what, who, why, mode):
        ours, theirs = os.pipe()
        note(f"giữ {what} {mode}")
        GLib.io_add_watch(ours, GLib.IO_HUP, lambda *_: note(f"nhả {what} {mode}"))
        given = dbus.types.UnixFd(theirs)
        os.close(theirs)
        return given

    @dbus.service.signal("org.freedesktop.login1.Manager", signature="b")
    def PrepareForSleep(self, start):
        pass


class Session(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.login1.Session")
    def Lock(self):
        pass

    @dbus.service.signal("org.freedesktop.login1.Session")
    def Unlock(self):
        pass

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, _, name):
        return {"Id": "9"}[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, _):
        return {"Id": "9"}


class Authority(dbus.service.Object):
    agent = None

    @dbus.service.method(
        "org.freedesktop.PolicyKit1.Authority", in_signature="(sa{sv})ss", out_signature="", sender_keyword="sender"
    )
    def RegisterAuthenticationAgent(self, subject, locale, path, sender):
        self.agent = (sender, path)
        note(f"đăng ký {subject[0]} {subject[1]['session-id']}")

    @dbus.service.method("thu.Hoi", in_signature="sss", out_signature="")
    def Ask(self, cookie, message, program):
        me = dbus.UInt32(os.getuid())
        who = dbus.Array([("unix-user", dbus.Dictionary({"uid": me}, signature="sv"))], signature="(sa{sv})")
        dbus.Interface(bus.get_object(*self.agent, introspect=False), AGENT).BeginAuthentication(
            "org.thu.viec",
            message,
            "",
            dbus.Dictionary({"program": program}, signature="ss"),
            cookie,
            who,
            signature="sssa{ss}sa(sa{sv})",
            timeout=30,
            reply_handler=lambda: note(f"{cookie} được"),
            error_handler=lambda e: note(f"{cookie} {e.get_dbus_name().split('.')[-1]}"),
        )

    @dbus.service.method("thu.Hoi", in_signature="s", out_signature="")
    def Stop(self, cookie):
        dbus.Interface(bus.get_object(*self.agent, introspect=False), AGENT).CancelAuthentication(
            cookie, signature="s", reply_handler=lambda: None, error_handler=lambda e: note(f"dừng {e}")
        )

    @dbus.service.method("thu.Hoi", in_signature="b", out_signature="")
    def Sleep(self, start):
        login.PrepareForSleep(start)

    @dbus.service.method("thu.Hoi", in_signature="b", out_signature="")
    def Lock(self, on):
        (session.Lock if on else session.Unlock)()

    @dbus.service.method("thu.Hoi", in_signature="is", out_signature="")
    def Keys(self, level, source):
        keys.BrightnessChangedWithSource(level, source)

    @dbus.service.method("thu.Hoi", in_signature="sb", out_signature="")
    def Network(self, what, on):
        network.turn(what, bool(on))

    @dbus.service.method("thu.Hoi", in_signature="", out_signature="s")
    def Agent(self):
        return self.agent[0]


class Keys(dbus.service.Object):
    @dbus.service.method("org.freedesktop.UPower.KbdBacklight", out_signature="i")
    def GetMaxBrightness(self):
        return 3

    @dbus.service.signal("org.freedesktop.UPower.KbdBacklight", signature="is")
    def BrightnessChangedWithSource(self, level, source):
        pass


NM = "org.freedesktop.NetworkManager"
NM_PATH = "/org/freedesktop/NetworkManager"
SPOTS = 400


class Told(dbus.service.Object):
    def __init__(self, path, facts):
        super().__init__(bus, path)
        self.facts = facts

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, _, name):
        return self.facts[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, _):
        return self.facts

    @dbus.service.signal(dbus.PROPERTIES_IFACE, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, gone):
        pass


class Network(Told):
    def __init__(self):
        cable = {"DeviceType": dbus.UInt32(1), "State": dbus.UInt32(100), "Interface": "enp4s0"}
        self.cable = Told(f"{NM_PATH}/Devices/2", cable)
        self.spot = Told(f"{NM_PATH}/AccessPoint/7", {"Strength": dbus.Byte(80)})
        ports = dbus.Array([dbus.ObjectPath(f"{NM_PATH}/Devices/2")], signature="o")
        self.on = {"wifi": True, "day": True}
        super().__init__(NM_PATH, {"Devices": ports, "ActiveConnections": dbus.Array([], signature="o")})
        self.settle()

    def settle(self):
        self.cable.facts["State"] = dbus.UInt32(100 if self.on["day"] else 30)
        self.facts["WirelessEnabled"] = self.on["wifi"]
        self.facts["PrimaryConnectionType"] = "802-3-ethernet" if self.on["day"] else ""
        self.facts["Connectivity"] = dbus.UInt32(4 if self.on["day"] else 1)

    def turn(self, what, on):
        self.on[what] = on
        self.settle()
        self.PropertiesChanged(NM, dbus.Dictionary({"State": dbus.UInt32(20)}, signature="sv"), [])
        for shout in range(SPOTS):
            strength = dbus.Dictionary({"Strength": dbus.Byte(shout % 100)}, signature="sv")
            self.spot.PropertiesChanged(f"{NM}.AccessPoint", strength, [])
        self.cable.PropertiesChanged(f"{NM}.Device", dbus.Dictionary(self.cable.facts, signature="sv"), [])


crypt = ctypes.CDLL("libcrypt.so.2").crypt
crypt.restype = ctypes.c_char_p


class Person(dbus.service.Object):
    @dbus.service.method("org.freedesktop.Accounts.User", in_signature="ss", out_signature="")
    def SetPassword(self, secret, hint):
        right = crypt(b"mo-cua", secret.encode()) == secret.encode()
        note(f"mật khẩu {self._object_path[-4:]} {'đúng' if right else 'sai'}")


def helper():
    os.makedirs(f"{folder}/polkit", exist_ok=True)
    door = socket.socket(socket.AF_UNIX)
    door.bind(f"{folder}/polkit/agent-helper.socket")
    door.listen()
    while True:
        talk, _ = door.accept()
        line = talk.makefile("rw")
        with talk:
            user, cookie = line.readline().strip(), line.readline().strip()
            line.write("PAM_PROMPT_ECHO_OFF Password: \n")
            line.flush()
            right = line.readline() == "mo-cua\n"
            GLib.usleep(300000)
            note(f"{cookie} hỏi {'đúng' if right else 'sai'}")
            try:
                line.write("SUCCESS\n" if right else "FAILURE\n")
                line.flush()
            except OSError:
                pass


threading.Thread(target=helper, daemon=True).start()
login = Login(bus, "/org/freedesktop/login1")
auto = Session(bus, "/org/freedesktop/login1/session/auto")
session = Session(bus, "/org/freedesktop/login1/session/_39")
Authority(bus, "/org/freedesktop/PolicyKit1/Authority")
people = [Person(bus, f"/org/freedesktop/Accounts/User{uid}") for uid in (1001, 1002)]
keys = Keys(bus, "/org/freedesktop/UPower/KbdBacklight")
network = Network()
bus.request_name(NM)
bus.request_name("org.freedesktop.UPower")
bus.request_name("org.freedesktop.Accounts")
bus.request_name("org.freedesktop.login1")
bus.request_name("org.freedesktop.PolicyKit1")
GLib.MainLoop().run()

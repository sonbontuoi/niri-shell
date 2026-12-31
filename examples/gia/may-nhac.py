import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

folder = sys.argv[1]
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
PLAYER = "org.mpris.MediaPlayer2.Player"
SONGS = [("Night Drive", "The Quiet Ones"), ("A much longer song title that does not fit at all", "Somebody Else")]


class Player(dbus.service.Object):
    song = 0
    playing = True

    def facts(self):
        title, artist = SONGS[self.song % 2]
        return {
            "PlaybackStatus": "Playing" if self.playing else "Paused",
            "CanGoNext": True,
            "CanGoPrevious": self.song > 0,
            "Metadata": dbus.Dictionary(
                {
                    "xesam:title": title,
                    "xesam:artist": dbus.Array([artist], signature="s"),
                    "mpris:artUrl": f"file://{folder}/nen.png",
                },
                signature="sv",
            ),
        }

    def told(self, what):
        with open(f"{folder}/nhac.txt", "a") as out:
            out.write(what + "\n")
        self.PropertiesChanged(PLAYER, self.facts(), [])

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        return self.GetAll(interface)[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return self.facts() if interface == PLAYER else {"Identity": "Fake Music"}

    @dbus.service.signal(dbus.PROPERTIES_IFACE, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, gone):
        pass

    @dbus.service.method(PLAYER)
    def PlayPause(self):
        self.playing = not self.playing
        self.told("đổi")

    @dbus.service.method(PLAYER)
    def Next(self):
        self.song += 1
        self.told("sau")

    @dbus.service.method(PLAYER)
    def Previous(self):
        self.song -= 1
        self.told("trước")


name = dbus.service.BusName("org.mpris.MediaPlayer2.gia", bus)
Player(name, "/org/mpris/MediaPlayer2")
GLib.MainLoop().run()

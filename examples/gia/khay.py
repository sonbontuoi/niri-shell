import sys

import dbus
import dbus.service
import gi
from dbus.mainloop.glib import DBusGMainLoop

gi.require_version("Gtk", "3.0")
gi.require_version("AyatanaAppIndicator3", "0.1")
from gi.repository import AyatanaAppIndicator3 as Indicator
from gi.repository import GLib, Gtk

folder, kind = sys.argv[1:3]
DBusGMainLoop(set_as_default=True)
ITEM = "org.kde.StatusNotifierItem"


def note(line):
    with open(f"{folder}/{kind}.txt", "a") as out:
        out.write(line + "\n")


def chosen(row, name):
    note(name if not isinstance(row, Gtk.CheckMenuItem) else f"{name} {int(row.get_active())}")


def row(menu, name, item=None):
    item = item or Gtk.MenuItem(label=name)
    item.connect("activate", chosen, name)
    menu.append(item)
    return item


def quiet():
    menu = Gtk.Menu()
    row(menu, "Show Sync")
    menu.append(Gtk.SeparatorMenuItem())
    row(menu, "Mute", Gtk.CheckMenuItem(label="Mute"))
    row(menu, "Later").set_sensitive(False)
    deep, away = Gtk.Menu(), Gtk.MenuItem(label="Status")
    online = row(deep, "Online", Gtk.RadioMenuItem.new_with_label([], "Online"))
    row(deep, "Away", Gtk.RadioMenuItem.new_with_label_from_widget(online, "Away"))
    away.set_submenu(deep)
    menu.append(away)
    menu.append(Gtk.SeparatorMenuItem())
    row(menu, "Quit").connect("activate", lambda _: GLib.timeout_add(100, Gtk.main_quit))
    menu.show_all()
    one = Indicator.Indicator.new("sync", "folder-download-symbolic", Indicator.IndicatorCategory.APPLICATION_STATUS)
    one.set_status(Indicator.IndicatorStatus.ACTIVE)
    one.set_menu(menu)
    return one


class Chat(dbus.service.Object):
    status = "Active"
    color = (40, 200, 120)

    def __init__(self):
        name = "org.kde.StatusNotifierItem-1-1"
        self.name = dbus.service.BusName(name, dbus.SessionBus())
        super().__init__(self.name, "/StatusNotifierItem")
        self.window = Gtk.Window(title="Chat")
        self.window.connect("delete-event", lambda *_: self.window.hide() or True)
        watcher = dbus.SessionBus().get_object("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher")
        self.host = bool(watcher.Get("org.kde.StatusNotifierWatcher", "IsStatusNotifierHostRegistered", dbus_interface=dbus.PROPERTIES_IFACE))
        note(f"có khay {int(self.host)}")
        watcher.RegisterStatusNotifierItem(name, dbus_interface="org.kde.StatusNotifierWatcher")

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, _):
        pixel = bytes((255, *self.color))
        return {
            "Id": "chat",
            "Title": "Chat",
            "Status": self.status,
            "IconPixmap": dbus.Array([(48, 48, dbus.ByteArray(pixel * 48 * 48))], signature="(iiay)"),
        }

    @dbus.service.method(ITEM, in_signature="ii")
    def Activate(self, _x, _y):
        note("bấm")
        self.window.show_all()

    @dbus.service.method(ITEM, in_signature="ii")
    def SecondaryActivate(self, _x, _y):
        note("bấm giữa")
        self.status, self.color = "NeedsAttention", (220, 60, 60)
        self.NewStatus(self.status)
        self.NewIcon()

    @dbus.service.method(ITEM, in_signature="is")
    def Scroll(self, distance, way):
        note(f"lăn {distance} {way}")

    @dbus.service.signal(ITEM, signature="s")
    def NewStatus(self, status):
        pass

    @dbus.service.signal(ITEM)
    def NewIcon(self):
        pass


guest = quiet() if kind == "ngam" else Chat()
Gtk.main()

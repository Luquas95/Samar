#!/usr/bin/env python3
# Zdroj tažení souborů pro ruční test GUI (#216): okno GTK 4 „TÁHNI“, které při tažení
# nabídne zadané soubory jako text/uri-list. Použití: python3 tools/gui-test/dnd-source.py soubor…
import sys, gi
gi.require_version('Gtk', '4.0'); gi.require_version('Gdk', '4.0')
from gi.repository import Gtk, Gdk, Gio, GObject
paths = sys.argv[1:]
def on_activate(app):
    win = Gtk.ApplicationWindow(application=app, title="dnd-zdroj")
    win.set_default_size(300, 200)
    label = Gtk.Label(label="TÁHNI")
    src = Gtk.DragSource()
    src.set_actions(Gdk.DragAction.COPY)
    def prepare(_s, _x, _y):
        files = [Gio.File.new_for_path(p) for p in paths]
        fl = Gdk.FileList.new_from_list(files)
        return Gdk.ContentProvider.new_for_value(GObject.Value(Gdk.FileList, fl))
    src.connect("prepare", prepare)
    label.add_controller(src)
    win.set_child(label)
    win.present()
app = Gtk.Application(application_id="test.dndzdroj")
app.connect("activate", on_activate)
app.run([])

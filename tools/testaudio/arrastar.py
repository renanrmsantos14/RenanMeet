import sys, gi
gi.require_version('Gtk','3.0'); gi.require_version('Gdk','3.0')
from gi.repository import Gtk, Gdk
uris=[ 'file://'+p for p in sys.argv[1:] ]
w=Gtk.Window(title="dragsrc"); w.move(1300,100); w.set_default_size(200,120)
b=Gtk.Button(label="ARRASTE"); w.add(b)
b.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY); b.drag_source_add_uri_targets()
b.connect("drag-data-get", lambda wd,ctx,sel,i,t: sel.set_uris(uris))
w.connect("destroy", Gtk.main_quit); w.show_all(); Gtk.main()

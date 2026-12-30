#!/usr/bin/python3
"""Stock GTK reference fixture ONLY. Not a Wawona presenter or product UI."""
import json
import os
from pathlib import Path
import sys
import gi
gi.require_version("Gtk","4.0")
from gi.repository import Gio, GLib, Gtk, Pango

out=Path(sys.argv[1])
app=Gtk.Application(application_id="org.wawona.Verification.GtkReference",flags=Gio.ApplicationFlags.NON_UNIQUE)

def label(text, css=None):
    w=Gtk.Label(label=text,xalign=0)
    w.set_ellipsize(Pango.EllipsizeMode.END)
    if css:w.add_css_class(css)
    return w

def box(vertical=True,gap=0,margins=0):
    w=Gtk.Box(orientation=Gtk.Orientation.VERTICAL if vertical else Gtk.Orientation.HORIZONTAL,spacing=gap)
    for edge in ("top","bottom","start","end"):getattr(w,"set_margin_"+edge)(margins)
    return w

def accessible(w,name):
    w.update_property([Gtk.AccessibleProperty.LABEL],[name])
    return w

def button(name,icon=None,primary=False):
    w=Gtk.Button(icon_name=icon) if icon else Gtk.Button(label=name)
    accessible(w,name)
    w.set_tooltip_text(name)
    if primary:w.add_css_class("suggested-action")
    return w

def scroll(child):
    w=Gtk.ScrolledWindow()
    w.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
    w.set_child(child);w.set_vexpand(True)
    return w

def listrow(title,subtitle=None):
    row=Gtk.ListBoxRow()
    body=box(True,2,6);body.append(label(title))
    if subtitle:body.append(label(subtitle,"dim-label"))
    row.set_child(body)
    accessible(row,title)
    return row

def activate(app):
    win=Gtk.ApplicationWindow(application=app,title="GTK stock reference",default_width=540,default_height=480)
    header=Gtk.HeaderBar()
    header.set_title_widget(Gtk.Label(label="GTK stock reference"))
    toggle=button("Toggle sidebar","sidebar-show-symbolic")
    add=button("Add Machine","list-add-symbolic",True)
    settings=button("Settings","emblem-system-symbolic")
    header.pack_start(toggle)
    header.pack_end(settings);header.pack_end(add)
    win.set_titlebar(header)
    stack=Gtk.Stack();win.set_child(stack)
    widgets={}
    panes={}
    def pane(route,sidebar,detail):
        p=Gtk.Paned(orientation=Gtk.Orientation.HORIZONTAL)
        p.set_start_child(sidebar);p.set_end_child(detail)
        p.set_resize_start_child(False);p.set_shrink_start_child(False)
        p.set_resize_end_child(True);p.set_shrink_end_child(True)
        p.set_position(216);p.set_wide_handle(True)
        sidebar.set_size_request(208,-1)
        detail.set_hexpand(True);detail.set_vexpand(True)
        stack.add_named(p,route);panes[route]=(p,sidebar)
        widgets[route].update(sidebar=sidebar,detail=detail)
    widgets["machines"]={}
    sidebar=box(True,6,8)
    search=accessible(Gtk.SearchEntry(),"Search machines");search.set_placeholder_text("Search")
    sidebar.append(search)
    tools=box(False,4)
    all_btn=Gtk.ToggleButton(label="All");pin_btn=Gtk.ToggleButton(label="Pinned")
    pin_btn.set_group(all_btn);all_btn.set_active(True)
    all_btn.add_css_class("flat");pin_btn.add_css_class("flat")
    tools.append(all_btn);tools.append(pin_btn)
    menu=Gtk.MenuButton(icon_name="view-sort-ascending-symbolic")
    accessible(menu,"Sort and filter")
    pop=Gtk.Popover();sorts=box(True,4,6)
    for name in ("Ascending","Descending","Type","Tags"):
        b=Gtk.Button(label=name);b.connect("clicked",lambda *_:pop.popdown());sorts.append(b)
    pop.set_child(sorts);menu.set_popover(pop);tools.append(menu);sidebar.append(tools)
    listing=Gtk.ListBox();listing.set_selection_mode(Gtk.SelectionMode.SINGLE)
    listing.add_css_class("navigation-sidebar")
    rows={}
    for title,subtitle,pinned in (("Desktop Linux","Remote",True),("Apple Container","Container",True),
                                  ("Travel laptop","Remote",False),("Lab box","Remote",False)):
        r=listrow(title,subtitle);r.fixture_title=title;r.fixture_pinned=pinned;listing.append(r);rows[title]=r
    listing.set_filter_func(lambda r:search.get_text().casefold() in r.fixture_title.casefold() and (not pin_btn.get_active() or r.fixture_pinned))
    search.connect("search-changed",lambda *_:listing.invalidate_filter())
    pin_btn.connect("toggled",lambda *_:listing.invalidate_filter())
    sidebar.append(scroll(listing))
    tags=box(True,3);tags.append(label("Tags","heading"))
    for name in ("Local","Home","Work","Remote"):
        tags.append(label(name))
    sidebar.append(tags)
    detail=box(True,12,20);title=label("Desktop Linux","title-2");detail.append(title)
    actions=box(False,6);start=button("Start Bridge",primary=True);actions.append(start)
    actions.append(button("Unpin"));actions.append(button("Edit…"));detail.append(actions)
    detail.append(label("Connection","heading"));detail.append(label("Endpoint · pairing helper"));detail.append(Gtk.Separator())
    detail.append(label("Session","heading"));detail.append(label("Open in · Default"));detail.append(label("Decorations · Client"))
    detail.append(label("Notes","heading"));detail.append(label("Reference text for actual native GTK control geometry."))
    listing.connect("row-selected",lambda _,r:title.set_text(r.fixture_title if r else "Machines"))
    listing.select_row(rows["Desktop Linux"])
    widgets["machines"].update(search=search,selectedRow=rows["Desktop Linux"],title=title,primaryAction=start,sortFilter=menu)
    pane("machines",sidebar,scroll(detail))
    widgets["settings"]={}
    ss=box(True,6,8);ss.append(label("Settings","heading"))
    settings_list=Gtk.ListBox();settings_list.set_selection_mode(Gtk.SelectionMode.SINGLE);settings_list.add_css_class("navigation-sidebar")
    setting_rows={}
    for name in ("Display","Graphics","Input","Bridge","Appearance"):
        r=listrow(name);settings_list.append(r);setting_rows[name]=r
    ss.append(scroll(settings_list))
    sd=box(True,10,20);st=label("Display","title-2");sd.append(st)
    control=box(False,8);control.append(label("Force Server-Side Decorations"));sw=Gtk.Switch();control.append(sw);sd.append(control)
    sd.append(Gtk.Separator());sd.append(label("Color Operations / HDR"))
    settings_list.connect("row-selected",lambda _,r:st.set_text("Display" if r==setting_rows["Display"] else "Settings section"))
    settings_list.select_row(setting_rows["Display"])
    widgets["settings"].update(selectedRow=setting_rows["Display"],title=st,settingControl=sw)
    pane("settings",ss,scroll(sd))
    settings.connect("clicked",lambda *_:stack.set_visible_child_name("settings"))
    toggle.connect("clicked",lambda *_:panes[stack.get_visible_child_name()][1].set_visible(not panes[stack.get_visible_child_name()][1].get_visible()))
    stack.set_visible_child_name("machines")
    win.present()
    def receipt():
        route=stack.get_visible_child_name()
        measured={}
        for name,w in widgets[route].items():
            if not w.get_mapped():continue
            ok,r=w.compute_bounds(win)
            if ok:measured[name]=[round(r.get_x(),3),round(r.get_y(),3),round(r.get_width(),3),round(r.get_height(),3)]
        data={"referenceOnly":True,"route":route,"pid":os.getpid(),"windowSize":[win.get_width(),win.get_height()],
              "coordinateSpace":"GTK Widget.compute_bounds(Gtk.ApplicationWindow), actual mounted widgets",
              "widgets":measured,"selection":"Desktop Linux" if route=="machines" and listing.get_selected_row()==rows["Desktop Linux"] else "Display" if route=="settings" and settings_list.get_selected_row()==setting_rows["Display"] else None}
        tmp=out/"reference-current.json.tmp";tmp.write_text(json.dumps(data,sort_keys=True)+"\n");tmp.replace(out/"reference-current.json")
        return True
    GLib.timeout_add(250,receipt)

app.connect("activate",activate)
app.run([])

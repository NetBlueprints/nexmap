#!/usr/bin/env python3
"""Answers the system's question for a password, the way a desktop's own window does.

agent.py answer <process> <name> <password> [<file>]   gives the password, once <file> exists
agent.py refuse <process>                              closes the question

Run it as the same person as the process it answers for. Everything asked is printed.
"""
import os
import pty
import re
import sys
import time


def say(*words):
    print("agent:", *words, flush=True)


def answer(process, name, password, wait_for=None):
    # Polkit's own agent for terminals, given a terminal of its own.
    child, terminal = pty.fork()
    if child == 0:
        os.environ["LC_ALL"] = "C"
        os.execvp("pkttyagent", ["pkttyagent", "--process", process])
    said = ""
    while True:
        try:
            piece = os.read(terminal, 1024)
        except OSError:
            break
        if not piece:
            break
        said += piece.decode(errors="replace")
        who = re.search(r"Choose identity.*\):", said, re.S)
        if who:
            number = re.search(r"(\d+)\.[^\n]*\b%s\b" % re.escape(name), said)
            os.write(terminal, (number.group(1) if number else "1").encode() + b"\n")
            say("chose", name)
            # What is asked stands above the choice of a person.
            said = said[: who.start()] + said[who.end():]
        asked = re.search(r"Password[^\n]*: ?", said)
        if asked:
            say("asked:", " | ".join(re.sub(r"\x1b\[[\d;]*m", "", said).split("\n"))[:300].replace("\r", ""))
            while wait_for and not os.path.exists(wait_for):
                time.sleep(0.1)
            os.write(terminal, password.encode() + b"\n")
            said = said[asked.end():]
    say("done")


def refuse(process):
    import gi

    gi.require_version("Gio", "2.0")
    from gi.repository import Gio, GLib

    xml = """<node><interface name="org.freedesktop.PolicyKit1.AuthenticationAgent">
      <method name="BeginAuthentication"><arg type="s" direction="in"/><arg type="s" direction="in"/>
        <arg type="s" direction="in"/><arg type="a{ss}" direction="in"/><arg type="s" direction="in"/>
        <arg type="a(sa{sv})" direction="in"/></method>
      <method name="CancelAuthentication"><arg type="s" direction="in"/></method>
    </interface></node>"""

    def called(_bus, _sender, _path, _interface, method, given, call):
        if method == "BeginAuthentication":
            say("asked:", given.unpack()[1])
            call.return_dbus_error("org.freedesktop.PolicyKit1.Error.Cancelled", "The person closed it")
        else:
            call.return_value(None)

    bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
    face = Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0]
    bus.register_object("/agent", face, called, None, None)
    with open("/proc/%s/stat" % process) as stat:
        began = int(stat.read().rsplit(")", 1)[1].split()[19])
    subject = {"pid": GLib.Variant("u", int(process)), "start-time": GLib.Variant("t", began),
               "uid": GLib.Variant("i", os.getuid())}
    bus.call_sync("org.freedesktop.PolicyKit1", "/org/freedesktop/PolicyKit1/Authority",
                  "org.freedesktop.PolicyKit1.Authority", "RegisterAuthenticationAgent",
                  GLib.Variant("((sa{sv})ss)", (("unix-process", subject), "C", "/agent")),
                  None, Gio.DBusCallFlags.NONE, -1, None)
    say("ready")
    GLib.MainLoop().run()


if sys.argv[1] == "answer":
    answer(*sys.argv[2:])
else:
    refuse(sys.argv[2])

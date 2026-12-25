// Uses an app the way a person does, and looks at it: drive <what> ...
//
//   tell <process>                  everything a screen reader is told is in its windows
//   press <process> <name> [menu]   clicks the thing of that name, or the menu
//   scroll <x> <y> <lines>
//   catch <file> <seconds>          ends every nexmap as soon as the file has something in it
//   may                             what this program is allowed to do
//   click <x> <y> [double|right]    on the screen
//   key <key> [cmd] [shift] [alt] [ctrl]
//   type <words>
//   windows <process>               the number, place and title of each window
//   frame <process>                 where its window is: x y width height
//   place <process> <x> <y> <width> <height>
import AppKit
import ApplicationServices

func fail(_ words: String) -> Never {
  FileHandle.standardError.write((words + "\n").data(using: .utf8)!)
  exit(1)
}
func value(_ part: AXUIElement, _ name: String) -> AnyObject? {
  var found: AnyObject?
  return AXUIElementCopyAttributeValue(part, name as CFString, &found) == .success ? found : nil
}
func frame(_ part: AXUIElement) -> CGRect? {
  guard let at = value(part, kAXPositionAttribute), let size = value(part, kAXSizeAttribute) else { return nil }
  var (point, extent) = (CGPoint.zero, CGSize.zero)
  AXValueGetValue(at as! AXValue, .cgPoint, &point)
  AXValueGetValue(size as! AXValue, .cgSize, &extent)
  return CGRect(origin: point, size: extent)
}
func name(_ part: AXUIElement) -> String {
  for key in [kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute] {
    if let text = value(part, key) as? String, !text.isEmpty { return text }
  }
  return ""
}
func each(_ part: AXUIElement, _ depth: Int = 0, _ see: (AXUIElement, Int) -> Void) {
  see(part, depth)
  if depth < 40, let children = value(part, kAXChildrenAttribute) as? [AXUIElement] {
    for child in children { each(child, depth + 1, see) }
  }
}
func post(_ event: CGEvent?) {
  event?.post(tap: .cghidEventTap)
  usleep(40_000)
}
func click(_ point: CGPoint, _ how: String?) {
  let right = how == "right"
  let (down, up, button): (CGEventType, CGEventType, CGMouseButton) =
    right ? (.rightMouseDown, .rightMouseUp, .right) : (.leftMouseDown, .leftMouseUp, .left)
  post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: point, mouseButton: button))
  usleep(200_000)
  for count in 1...(how == "double" ? 2 : 1) {
    for type in [down, up] {
      let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point, mouseButton: button)
      event?.setIntegerValueField(.mouseEventClickState, value: Int64(count))
      post(event)
    }
  }
}

let codes: [String: CGKeyCode] = [
  "return": 36, "tab": 48, "space": 49, "delete": 51, "escape": 53, "left": 123, "right": 124, "down": 125,
  "up": 126, "f1": 122, "comma": 43, "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "z": 6, "x": 7, "c": 8, "v": 9,
  "w": 13, "e": 14, "r": 15, "o": 31, "p": 35, "k": 40, "n": 45, "m": 46, "q": 12, "t": 17, "1": 18, "2": 19, "3": 20,
]
var words = Array(CommandLine.arguments.dropFirst())
guard !words.isEmpty else { fail("nothing to do") }
let what = words.removeFirst()
func app() -> AXUIElement { AXUIElementCreateApplication(pid_t(words[0]) ?? 0) }
switch what {
case "may":
  print("accessibility \(AXIsProcessTrusted()) screen \(CGPreflightScreenCaptureAccess()) post \(CGPreflightPostEventAccess())")
case "tell":
  each(app()) { part, depth in
    let text = name(part), role = value(part, kAXRoleAttribute) as? String ?? "?"
    if !text.isEmpty {
      print(String(repeating: " ", count: depth) + role, "'\(text)'", frame(part).map { "\($0)" } ?? "")
    }
  }
case "press":
  var found: CGRect?
  for _ in 0..<40 where found == nil {
    each(app()) { part, _ in
      let role = value(part, kAXRoleAttribute) as? String
      let menu = [kAXMenuItemRole, kAXMenuBarItemRole].contains(role ?? "")
      if menu == (words.count > 2), name(part) == words[1], let at = frame(part), at.width > 0 { found = at }
    }
    if found == nil { usleep(500_000) }
  }
  guard let found else { fail("nothing is called '\(words[1])'") }
  click(CGPoint(x: found.midX, y: found.midY), nil)
case "scroll":
  let point = CGPoint(x: Double(words[0])!, y: Double(words[1])!)
  post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: point, mouseButton: .left))
  post(CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: Int32(words[2])!, wheel2: 0, wheel3: 0))
case "click":
  click(CGPoint(x: Double(words[0])!, y: Double(words[1])!), words.count > 2 ? words[2] : nil)
case "key":
  guard let code = codes[words[0]] else { fail("no key \(words[0])") }
  var flags = CGEventFlags()
  for (word, flag) in [("cmd", CGEventFlags.maskCommand), ("shift", .maskShift), ("alt", .maskAlternate), ("ctrl", .maskControl)]
  where words.contains(word) { flags.insert(flag) }
  for down in [true, false] {
    let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
    event?.flags = flags
    post(event)
  }
case "type":
  for character in words[0].utf16 {
    for down in [true, false] {
      let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)
      event?.keyboardSetUnicodeString(stringLength: 1, unicodeString: [character])
      post(event)
    }
  }
case "catch":
  func full() -> Bool {
    var about = stat()
    return stat(words[0], &about) == 0 && about.st_size > 0
  }
  let end = Date().addingTimeInterval(Double(words[1])!)
  while Date() < end {
    if full() {
      var all = [pid_t](repeating: 0, count: 4096)
      let count = proc_listallpids(&all, Int32(all.count * MemoryLayout<pid_t>.size))
      for one in all.prefix(Int(max(count, 0))) {
        var called = [CChar](repeating: 0, count: 256)
        proc_name(one, &called, 256)
        if String(cString: called) == "nexmap" { kill(one, SIGKILL) }
      }
      usleep(200_000)
      exit(full() ? 0 : 1)
    }
    usleep(500)
  }
  fail("nothing came")
case "windows":
  let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
  for window in all where words.isEmpty || window[kCGWindowOwnerPID as String] as? Int == Int(words[0]) {
    print(window[kCGWindowNumber as String] ?? "", window[kCGWindowOwnerName as String] ?? "",
      window[kCGWindowLayer as String] ?? "", window[kCGWindowBounds as String] ?? "")
  }
case "frame":
  guard let window = (value(app(), kAXWindowsAttribute) as? [AXUIElement])?.first, let at = frame(window) else { fail("no window") }
  print(Int(at.minX), Int(at.minY), Int(at.width), Int(at.height))
case "place":
  guard let window = (value(app(), kAXWindowsAttribute) as? [AXUIElement])?.first else { fail("no window") }
  var (point, size) = (CGPoint(x: Double(words[1])!, y: Double(words[2])!), CGSize(width: Double(words[3])!, height: Double(words[4])!))
  AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, AXValueCreate(.cgPoint, &point)!)
  AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &size)!)
default: fail("what is '\(what)'?")
}

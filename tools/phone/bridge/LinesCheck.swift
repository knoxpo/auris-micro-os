// Only for a test: reads orders as the bridge does, and says what it understood. It has no Bluetooth.
import Foundation

@main
struct LinesCheck {
  static func main() {
    openPipes()
    setvbuf(stdout, nil, _IOLBF, 0)
    var lines = Lines()
    do {
      while true {
        let data = FileHandle.standardInput.availableData
        if data.isEmpty { break }
        lines.put(data)
        while let line = try lines.next() { print("note \(try Order(line).line)") }
      }
      try lines.end()
    } catch {
      print("failed \((error as? Bad)?.rawValue ?? "")")
      exit(1)
    }
  }
}

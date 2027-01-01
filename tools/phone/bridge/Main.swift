// The bridge as a program of its own, for a Mac.
import Foundation

@main
struct Main {
  static func main() {
    openPipes()
    let bridge = Bridge()
    bridge.start()
    RunLoop.main.run()
  }
}

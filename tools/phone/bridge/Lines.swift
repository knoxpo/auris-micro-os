// The text between `auris-phone` and this program. `tools/phone/src/lines.rs` says what each line means.
// This file knows no Bluetooth, so its tests need no permission.
import Foundation

let longestLine = 1100
let longestFrame = 512

enum Bad: String, Error {
  case tooLong = "a line is too long"
  case cut = "the text ended in the middle of a line"
  case unknown = "a line is not as it has to be"
}

enum Order {
  case connect
  case write([UInt8])
  case disconnect
  /// Only for the app on an iPhone.
  case ask(String)
  case keep([UInt8])
  case kept

  init(_ line: String) throws {
    switch line {
    case "connect": self = .connect
    case "disconnect": self = .disconnect
    case "kept": self = .kept
    default:
      guard let space = line.firstIndex(of: " ") else { throw Bad.unknown }
      let rest = String(line[line.index(after: space)...])
      switch line[..<space] {
      case "write": self = .write(try bytes(rest))
      case "ask": self = .ask(rest)
      case "keep": self = .keep(try bytes(rest))
      default: throw Bad.unknown
      }
    }
  }

  var line: String {
    switch self {
    case .connect: "connect"
    case .write(let frame): hex("write", frame)
    case .disconnect: "disconnect"
    case .ask(let order): "ask \(order)"
    case .keep(let keys): hex("keep", keys)
    case .kept: "kept"
    }
  }
}

/// Joins what comes to lines, however it was split.
struct Lines {
  private var waiting: [UInt8] = []

  mutating func put(_ bytes: some Sequence<UInt8>) { waiting.append(contentsOf: bytes) }

  mutating func next() throws -> String? {
    let end = waiting.firstIndex(of: 10)
    if (end ?? waiting.count) > longestLine { throw Bad.tooLong }
    guard let end else { return nil }
    let line = Array(waiting[..<end])
    waiting.removeSubrange(...end)
    guard line.allSatisfy({ (32...126).contains($0) }) else { throw Bad.unknown }
    return String(decoding: line, as: UTF8.self)
  }

  /// Nothing comes any more.
  func end() throws { if !waiting.isEmpty { throw Bad.cut } }
}

func hex(_ word: String, _ bytes: [UInt8]) -> String {
  let digits = Array("0123456789abcdef")
  let text = bytes.flatMap { [digits[Int($0 >> 4)], digits[Int($0 & 15)]] }
  return "\(word) \(bytes.count) \(String(text))"
}

private func bytes(_ text: String) throws -> [UInt8] {
  let parts = text.split(separator: " ", omittingEmptySubsequences: false)
  guard parts.count == 2, let length = Int(parts[0]), (1...longestFrame).contains(length),
    String(length) == parts[0]
  else { throw Bad.unknown }
  let digits = try parts[1].utf8.map { digit -> UInt8 in
    switch digit {
    case 48...57: return digit - 48
    case 97...102: return digit - 87
    default: throw Bad.unknown
    }
  }
  guard digits.count == 2 * length else { throw Bad.unknown }
  return (0..<length).map { digits[2 * $0] << 4 | digits[2 * $0 + 1] }
}

/// Text for `failed` and `note`, whose lines may only have ASCII.
func plain(_ text: String) -> String {
  let kept = text.unicodeScalars.map { (32...126).contains($0.value) ? Character($0) : "?" }
  return String(kept.prefix(300))
}

/// `open` starts an app without a terminal, and cannot give it pipes. So the app gets the paths of two, and opens them
/// itself. Without arguments, it keeps the input and output that it has.
func openPipes() {
  let paths = CommandLine.arguments.dropFirst()
  if paths.isEmpty { return }
  for (path, (mode, place)) in zip(paths, [(O_RDONLY, STDIN_FILENO), (O_WRONLY, STDOUT_FILENO)]) {
    let pipe = open(path, mode)
    guard pipe >= 0, dup2(pipe, place) == place else { exit(1) }
    close(pipe)
  }
}

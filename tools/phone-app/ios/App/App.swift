// A test app that plays the phone for a board with the example `connect`. It is no app for a product.
// scripts/iphone_test.sh starts it with a test and a number, and reads what it prints. Without these, it has buttons.
import SwiftUI

@main
struct TestApp: App {
  @StateObject private var test = Test()

  var body: some Scene {
    WindowGroup {
      VStack(alignment: .leading) {
        Text("Auris phone test").font(.headline)
        Text("For a test board only. Stay near the board.").font(.footnote)
        if test.isRunning {
          if let order = test.asked {
            HStack {
              Text("On the board: \(order)").bold()
              Button("Done") { test.answer("done") }
              Button("Not possible") { test.answer("failed the person could not do it") }
            }
          }
        } else {
          HStack {
            Button("Pair") { test.run(1, 0) }
            Button("Light") { test.run(2, 0) }
            Button("200 breaks") { test.run(3, 200) }
          }
        }
        ScrollView {
          Text(test.lines.joined(separator: "\n"))
            .font(.system(.caption, design: .monospaced))
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .defaultScrollAnchor(.bottom)
      }
      .buttonStyle(.bordered)
      .padding()
      .onAppear { test.start() }
    }
  }
}

final class Test: ObservableObject {
  @Published var lines: [String] = []
  @Published var asked: String?
  @Published var isRunning = false
  private var bridge: Bridge?
  private var hasStarted = false
  private var awake = UIBackgroundTaskIdentifier.invalid

  func start() {
    if hasStarted { return }
    hasStarted = true
    // iOS would stop the app with the screen.
    UIApplication.shared.isIdleTimerDisabled = true
    showOutput()
    for answer in ["done", "failed"] {
      // The Mac posts these with `devicectl`.
      let name = "dev.auris.test.\(answer)" as CFString
      let me = Unmanaged.passUnretained(self).toOpaque()
      CFNotificationCenterAddObserver(
        CFNotificationCenterGetDarwinNotifyCenter(), me,
        { _, me, name, _, _ in
          let test = Unmanaged<Test>.fromOpaque(me!).takeUnretainedValue()
          let isDone = (name!.rawValue as String).hasSuffix(".done")
          DispatchQueue.main.async { test.answer(isDone ? "done" : "failed the Mac says why") }
        }, name, nil, .deliverImmediately)
    }
    // scripts/two_phones.py reads these. In the background, iOS wakes the app for each message of the board.
    for (name, text, isBehind) in [
      (UIApplication.didEnterBackgroundNotification, "in the background", true),
      (UIApplication.didBecomeActiveNotification, "in front", false),
    ] {
      NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) {
        [weak self] _ in
        self?.bridge?.isBehind = isBehind
        puts("     app: it is \(text)")
        fflush(stdout)
      }
    }
    let arguments = CommandLine.arguments.dropFirst().compactMap { UInt32($0) }
    if arguments.count == 2 { run(Int32(arguments[0]), arguments[1], thenExit: true) }
  }

  /// Asks iOS for time until the next connection. It gives an app in the background about half a minute.
  private func stayAwake(_ stays: Bool) {
    if awake != .invalid { UIApplication.shared.endBackgroundTask(awake) }
    awake = .invalid
    if stays {
      awake = UIApplication.shared.beginBackgroundTask { [weak self] in self?.stayAwake(false) }
    }
  }

  func answer(_ line: String) {
    if asked == nil { return }
    asked = nil
    bridge?.say(line)
  }

  func run(_ number: Int32, _ times: UInt32, thenExit: Bool = false) {
    isRunning = true
    // The Rust side closes its two ends, so they get numbers of their own.
    let (orders, said) = (Pipe(), Pipe())
    let to = dup(orders.fileHandleForWriting.fileDescriptor)
    let from = dup(said.fileHandleForReading.fileDescriptor)
    try? orders.fileHandleForWriting.close()
    try? said.fileHandleForReading.close()
    let bridge = Bridge(from: orders.fileHandleForReading, to: said.fileHandleForWriting)
    bridge.end = { _ in try? said.fileHandleForWriting.close() }
    bridge.asks = { [weak self] order in
      self?.asked = order
      puts("@\(order)")
      fflush(stdout)
    }
    bridge.keep = { Keys.keep($0) }
    bridge.kept = { Keys.kept() }
    bridge.alone = { [weak self] in self?.stayAwake($0) }
    self.bridge = bridge
    bridge.start()
    let thread = Thread {
      let code = auris_phone_test(from, to, number, times)
      // Time for the last lines.
      DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
        if thenExit { exit(code) }
        self.bridge = nil
        self.asked = nil
        self.isRunning = false
      }
    }
    thread.stackSize = 4 << 20
    thread.start()
  }

  /// What is printed goes to the Mac as before, to the screen, and to a file with only the last test. scripts/iphone_alone.py
  /// gets that file later.
  private func showOutput() {
    let (mac, pipe) = (dup(STDOUT_FILENO), Pipe())
    let file = open(NSHomeDirectory() + "/Documents/last-test.log", O_WRONLY | O_CREAT | O_TRUNC, 0o600)
    signal(SIGPIPE, SIG_IGN)
    dup2(pipe.fileHandleForWriting.fileDescriptor, STDOUT_FILENO)
    dup2(pipe.fileHandleForWriting.fileDescriptor, STDERR_FILENO)
    Thread.detachNewThread {
      var rest = Data()
      while true {
        let data = pipe.fileHandleForReading.availableData
        if data.isEmpty { return }
        data.withUnsafeBytes {
          _ = write(mac, $0.baseAddress, $0.count)
          _ = write(file, $0.baseAddress, $0.count)
        }
        rest += data
        guard let end = rest.lastIndex(of: 10) else { continue }
        let text = String(decoding: rest[..<end], as: UTF8.self)
        rest = Data(rest[(end + 1)...])
        DispatchQueue.main.async {
          self.lines = (self.lines + text.components(separatedBy: "\n")).suffix(300)
        }
      }
    }
  }
}

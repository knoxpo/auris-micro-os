// Passes frames between `auris-phone` and one device with Auris Connect, over the Bluetooth of this Mac or iPhone.
// It knows nothing of what is in the frames. For tests only.
//
// The first start makes the system ask whether this program may use Bluetooth. Only its owner may answer that.
import CoreBluetooth
import Foundation
import Security

let service = CBUUID(string: "69F30001-29FD-4372-AD4F-3ABA0053171F")
let request = CBUUID(string: "69F30002-29FD-4372-AD4F-3ABA0053171F")
let reply = CBUUID(string: "69F30003-29FD-4372-AD4F-3ABA0053171F")

final class Bridge: NSObject, CBCentralManagerDelegate, CBPeripheralDelegate {
  enum State { case starting, off, idle, looking, joining, connected, leaving }

  var state = State.starting
  var central: CBCentralManager!
  var device: CBPeripheral?
  var requests: CBCharacteristic?
  var writes = false
  /// An order to connect came while Bluetooth was off.
  var waits = false
  var lines = Lines()
  /// Counts the steps, so that an old timer does nothing.
  var step = 0

  let input, output: FileHandle
  /// How this ends. The app on the iPhone goes on without it.
  var end: (Int32) -> Void = { exit($0) }
  /// Only the app on the iPhone has these. `asks` gives an order for the board, and the answer comes later.
  var asks: ((String) -> Void)?
  var keep: (([UInt8]) -> OSStatus)?
  var kept: (() -> (OSStatus, [UInt8]))?
  /// Called with true when a connection has ended, and with false when there is one. Without one, nothing keeps an app in
  /// the background awake.
  var alone: ((Bool) -> Void)?
  /// The app is in the background. A search is slow there, so it connects to the last device without one.
  var isBehind = false
  var last: CBPeripheral?

  init(from input: FileHandle = .standardInput, to output: FileHandle = .standardOutput) {
    (self.input, self.output) = (input, output)
  }

  func say(_ line: String) { try? output.write(contentsOf: Data((line + "\n").utf8)) }

  func stop(_ why: String) {
    state = .starting
    if let device { central?.cancelPeripheralConnection(device) }
    say("failed \(plain(why))")
    end(1)
  }

  func start() {
    central = CBCentralManager(delegate: self, queue: .main)
    Thread.detachNewThread { [self] in
      while true {
        let data = input.availableData
        DispatchQueue.main.async { self.heard(data) }
        if data.isEmpty { return }
      }
    }
  }

  // MARK: orders

  func heard(_ data: Data) {
    do {
      lines.put(data)
      while let line = try lines.next() { obey(try Order(line)) }
      if data.isEmpty {
        try lines.end()
        if let device { central.cancelPeripheralConnection(device) }
        // Time for the last message to the device.
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { self.end(0) }
      }
    } catch {
      stop((error as? Bad)?.rawValue ?? "\(error)")
    }
  }

  func obey(_ order: Order) {
    switch (order, state) {
    case (.connect, .idle):
      state = .looking
      if let near = central.retrieveConnectedPeripherals(withServices: [service]).first
        ?? (isBehind ? last : nil)
      {
        join(near)
        return
      }
      central.scanForPeripherals(withServices: [service])
      limit(20, "no device with Auris Connect is near")
    case (.connect, .off): waits = true
    case (.write(let frame), .connected) where !writes:
      writes = true
      device!.writeValue(Data(frame), for: requests!, type: .withResponse)
    case (.disconnect, .connected):
      state = .leaving
      central.cancelPeripheralConnection(device!)
      limit(10, "the system does not end the connection")
    // The connection may have ended while this was on its way.
    case (.disconnect, .idle), (.write, .idle), (.disconnect, .off), (.write, .off): say("disconnected")
    case (.ask(let order), _) where asks != nil: asks!(order)
    case (.keep(let keys), _) where keep != nil:
      let status = keep!(keys)
      say(status == errSecSuccess ? "done" : "failed the key store says \(status)")
    case (.kept, _) where kept != nil:
      let (status, keys) = kept!()
      say(status == errSecSuccess ? hex("kept", keys) : "failed no stored key, \(status)")
    default: stop("an order came at the wrong time")
    }
  }

  func limit(_ seconds: Double, _ why: String) {
    step += 1
    let mine = step
    DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [self] in
      if step == mine { giveUp(why) }
    }
  }

  /// The order did not work, but another one may.
  func giveUp(_ why: String) {
    step += 1
    central.stopScan()
    let old = device
    leave()
    if let old { central.cancelPeripheralConnection(old) }
    say("failed \(plain(why))")
  }

  func leave() {
    device = nil
    requests = nil
    writes = false
    state = .idle
    alone?(true)
  }

  // MARK: the device

  func join(_ found: CBPeripheral) {
    state = .joining
    device = found
    last = found
    found.delegate = self
    central.connect(found)
    // The device itself waits 30 seconds for the encryption.
    limit(45, "the device did not let this side in")
  }

  /// Flight mode. The system says nothing more about the connection then.
  func turnedOff() {
    let was = state
    if was == .starting { return stop("Bluetooth is off here") }
    step += 1
    leave()
    state = .off
    switch was {
    case .connected, .leaving: say("disconnected")
    case .looking, .joining: say("failed Bluetooth is off here")
    default: break
    }
  }

  func centralManagerDidUpdateState(_ central: CBCentralManager) {
    switch central.state {
    case .poweredOn:
      if state == .starting {
        state = .idle
        say("ready")
      } else if state == .off {
        state = .idle
        say("note Bluetooth is on again")
        if waits {
          waits = false
          obey(.connect)
        }
      }
    case .unauthorized: stop("the system does not allow this program to use Bluetooth")
    case .poweredOff: turnedOff()
    case .unsupported: stop("there is no Bluetooth for this")
    default: break
    }
  }

  func centralManager(
    _ central: CBCentralManager, didDiscover found: CBPeripheral,
    advertisementData: [String: Any], rssi: NSNumber
  ) {
    guard state == .looking else { return }
    central.stopScan()
    join(found)
  }

  func centralManager(_ central: CBCentralManager, didConnect found: CBPeripheral) {
    if found === device { found.discoverServices([service]) }
  }

  func centralManager(
    _ central: CBCentralManager, didFailToConnect found: CBPeripheral, error: Error?
  ) {
    if found === device { giveUp(text(error, "no connection")) }
  }

  func centralManager(
    _ central: CBCentralManager, didDisconnectPeripheral found: CBPeripheral, error: Error?
  ) {
    guard found === device else { return }
    if state == .joining {
      giveUp(text(error, "the device ended the connection"))
      return
    }
    step += 1
    if state == .connected { say("note \(plain(text(error, "the device ended the connection")))") }
    leave()
    say("disconnected")
  }

  func peripheral(_ found: CBPeripheral, didDiscoverServices error: Error?) {
    guard found === device else { return }
    guard let auris = found.services?.first(where: { $0.uuid == service }) else {
      giveUp(text(error, "the device has no Auris Connect"))
      return
    }
    found.discoverCharacteristics([request, reply], for: auris)
  }

  func peripheral(
    _ found: CBPeripheral, didDiscoverCharacteristicsFor auris: CBService, error: Error?
  ) {
    guard found === device else { return }
    let value = { id in auris.characteristics?.first { $0.uuid == id } }
    guard let replies = value(reply), let writes = value(request) else {
      giveUp(text(error, "the device has other values than expected"))
      return
    }
    requests = writes
    // The device gives this only to an encrypted connection, so the system pairs now if it has to.
    say("note if the system shows a window about pairing, please answer it within 30 seconds")
    found.setNotifyValue(true, for: replies)
  }

  func peripheral(
    _ found: CBPeripheral, didUpdateNotificationStateFor value: CBCharacteristic, error: Error?
  ) {
    guard found === device, state == .joining else { return }
    guard error == nil, value.isNotifying else {
      giveUp(text(error, "the device does not send its replies"))
      return
    }
    step += 1
    state = .connected
    alone?(false)
    say("connected \(min(longestFrame, max(20, found.maximumWriteValueLength(for: .withoutResponse))))")
  }

  func peripheral(
    _ found: CBPeripheral, didUpdateValueFor value: CBCharacteristic, error: Error?
  ) {
    guard found === device, state == .connected, value.uuid == reply else { return }
    guard error == nil, let frame = value.value, (1...longestFrame).contains(frame.count) else {
      stop(text(error, "a reply has a wrong length"))
      return
    }
    say(hex("reply", Array(frame)))
  }

  func peripheral(
    _ found: CBPeripheral, didWriteValueFor value: CBCharacteristic, error: Error?
  ) {
    guard found === device, state == .connected, writes else { return }
    writes = false
    say(error == nil ? "written" : "failed \(plain(text(error, "")))")
  }

  /// With the number of the error, because the system translates the text.
  func text(_ error: Error?, _ otherwise: String) -> String {
    guard let error = error as NSError? else { return otherwise }
    return "\(error.localizedDescription) (\(error.domain) \(error.code))"
  }
}

// Passes frames between `auris-phone` and one device with Auris Connect, over the Bluetooth of this Mac. It knows
// nothing of what is in the frames. For tests only.
//
// The first start makes macOS ask whether this program may use Bluetooth. Only the owner of the Mac may answer that.
import CoreBluetooth
import Foundation

let service = CBUUID(string: "69F30001-29FD-4372-AD4F-3ABA0053171F")
let request = CBUUID(string: "69F30002-29FD-4372-AD4F-3ABA0053171F")
let reply = CBUUID(string: "69F30003-29FD-4372-AD4F-3ABA0053171F")

final class Bridge: NSObject, CBCentralManagerDelegate, CBPeripheralDelegate {
  enum State { case starting, idle, looking, joining, connected, leaving }

  var state = State.starting
  var central: CBCentralManager!
  var device: CBPeripheral?
  var requests: CBCharacteristic?
  var writes = false
  var lines = Lines()
  /// Counts the steps, so that an old timer does nothing.
  var step = 0

  func say(_ line: String) { FileHandle.standardOutput.write(Data((line + "\n").utf8)) }

  func stop(_ why: String) -> Never {
    if let device { central?.cancelPeripheralConnection(device) }
    say("failed \(plain(why))")
    exit(1)
  }

  func start() {
    central = CBCentralManager(delegate: self, queue: .main)
    Thread.detachNewThread { [self] in
      while true {
        let data = FileHandle.standardInput.availableData
        DispatchQueue.main.async { self.heard(data) }
        if data.isEmpty { return }
      }
    }
    RunLoop.main.run()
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
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { exit(0) }
      }
    } catch {
      stop((error as? Bad)?.rawValue ?? "\(error)")
    }
  }

  func obey(_ order: Order) {
    switch (order, state) {
    case (.connect, .idle):
      state = .looking
      if let near = central.retrieveConnectedPeripherals(withServices: [service]).first {
        join(near)
        return
      }
      central.scanForPeripherals(withServices: [service])
      limit(20, "no device with Auris Connect is near")
    case (.write(let frame), .connected) where !writes:
      writes = true
      device!.writeValue(Data(frame), for: requests!, type: .withResponse)
    case (.disconnect, .connected):
      state = .leaving
      central.cancelPeripheralConnection(device!)
      limit(10, "macOS does not end the connection")
    // The connection may have ended while this was on its way.
    case (.disconnect, .idle), (.write, .idle): say("disconnected")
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
  }

  // MARK: the device

  func join(_ found: CBPeripheral) {
    state = .joining
    device = found
    found.delegate = self
    central.connect(found)
    // The device itself waits 30 seconds for the encryption.
    limit(45, "the device did not let this Mac in")
  }

  func centralManagerDidUpdateState(_ central: CBCentralManager) {
    switch central.state {
    case .poweredOn:
      if state == .starting {
        state = .idle
        say("ready")
      }
    case .unauthorized: stop("macOS does not allow this program to use Bluetooth")
    case .poweredOff: stop("Bluetooth is off on this Mac")
    case .unsupported: stop("this Mac has no Bluetooth for this")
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
    // The device gives this only to an encrypted connection, so macOS pairs now if it has to.
    say("note if macOS shows a window about pairing, please answer it within 30 seconds")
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
    say("connected \(min(longestFrame, max(20, found.maximumWriteValueLength(for: .withoutResponse))))")
  }

  func peripheral(
    _ found: CBPeripheral, didUpdateValueFor value: CBCharacteristic, error: Error?
  ) {
    guard found === device, state == .connected, value.uuid == reply else { return }
    guard error == nil, let frame = value.value, (1...longestFrame).contains(frame.count) else {
      stop(text(error, "a reply has a wrong length"))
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

  /// With the number of the error, because macOS translates the text.
  func text(_ error: Error?, _ otherwise: String) -> String {
    guard let error = error as NSError? else { return otherwise }
    return "\(error.localizedDescription) (\(error.domain) \(error.code))"
  }
}

@main
struct Main {
  static func main() {
    openPipes()
    let bridge = Bridge()
    bridge.start()
  }
}

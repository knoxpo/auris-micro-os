// The keys of this phone, in the Keychain of iOS. They never leave this iPhone, also not in a backup.
import Foundation
import Security

enum Keys {
  private static let place: [String: Any] = [
    kSecClass as String: kSecClassGenericPassword,
    kSecAttrService as String: "auris phone test",
    kSecAttrAccount as String: "lamp",
  ]

  /// shortcut: one device and one key, which is enough for one test board. An app for a product keeps them all, in the
  /// order of proposals/connect-pairing.md.
  static func keep(_ keys: [UInt8]) -> OSStatus {
    let value: [String: Any] = [
      kSecValueData as String: Data(keys),
      kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
    ]
    let status = SecItemUpdate(place as CFDictionary, value as CFDictionary)
    if status != errSecItemNotFound { return status }
    return SecItemAdd(place.merging(value) { $1 } as CFDictionary, nil)
  }

  static func kept() -> (OSStatus, [UInt8]) {
    var found: CFTypeRef?
    let wants = place.merging([kSecReturnData as String: true]) { $1 }
    let status = SecItemCopyMatching(wants as CFDictionary, &found)
    return (status, Array(found as? Data ?? Data()))
  }
}

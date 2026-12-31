// Made by auris-schema from the schema fan 1.0. Change that file, not this one.
//
// Each message as bytes that auris-schema made without this code, cut at every length, changed at
// every byte, and with values that are not allowed. Run it with `dart run --enable-asserts`. It needs no package.

import 'dart:typed_data';

import '../../dart/auris_protocol.dart';
import 'messages.dart';

const number = 263;

typedef Read = Message Function(Reader from);

var checks = 0;

void expect(bool right, String text) {
  checks += 1;
  if (!right) throw StateError(text);
}

Uint8List bytes(String hex) => Uint8List.fromList([
      for (var at = 0; at < hex.length; at += 2)
        int.parse(hex.substring(at, at + 2), radix: 16),
    ]);

String hexOf(Uint8List bytes) => [
      for (final byte in bytes) byte.toRadixString(16).padLeft(2, '0'),
    ].join().toUpperCase();

/// The bytes after the header, as a message and as bytes again.
String again(Uint8List bytes, Read read) =>
    hexOf(read(Reader(Uint8List.sublistView(bytes, headerLength))).toBytes(number));

/// The message has exactly these bytes.
void good(Message message, String hex, Read read) {
  expect(hexOf(message.toBytes(number)) == hex, '$message is not $hex');
  other(message, hex, read);
}

/// These bytes are from another version, and mean this message.
void other(Message message, String hex, Read read) {
  expect(again(bytes(hex), read) == hexOf(message.toBytes(number)), hex);
}

/// What is wrong with these bytes, or null.
ProtocolException? wrong(Uint8List bytes, Read read) {
  try {
    again(bytes, read);
    return null;
  } on ProtocolException catch (wrong) {
    return wrong;
  }
}

/// Every other value of every byte is refused, or is a message that can be written again.
void changed(String hex, Read read) {
  for (var at = headerLength; at < hex.length ~/ 2; at += 1) {
    for (var value = 0; value < 256; value += 1) {
      final other = bytes(hex)..[at] = value;
      final Message message;
      try {
        message = read(Reader(Uint8List.sublistView(other, headerLength)));
      } on ProtocolException {
        continue;
      }
      message.toBytes(number);
    }
  }
  checks += 1;
}

/// Every shorter length is wrong, except these.
void cut(String hex, List<int> ends, Read read) {
  for (var end = headerLength; end < hex.length ~/ 2; end += 1) {
    final found = wrong(Uint8List.sublistView(bytes(hex), 0, end), read);
    final right = ends.contains(end) ? null : ProtocolException.malformed;
    expect(found == right, '$hex up to $end');
  }
  changed(hex, read);
}

void limit(String hex, Read read) {
  expect(wrong(bytes(hex), read) == ProtocolException.outOfRange, hex);
}

void malformed(String hex, Read read) {
  expect(wrong(bytes(hex), read) == ProtocolException.malformed, hex);
}

void main() {
  // An item of bytes that is no byte is not cut to one.
  for (final item in [-1, 256]) {
    ProtocolException? found;
    try {
      Writer().bytes([0, item]);
    } on ProtocolException catch (wrong) {
      found = wrong;
    }
    expect(found == ProtocolException.outOfRange, 'the byte $item');
  }
  good(SetSpeed(level: 18), '4001070112', SetSpeed.read);
  other(SetSpeed(level: 18), '4001070112FF', SetSpeed.read);
  cut('4001070112', [], SetSpeed.read);
  limit('4001070165', SetSpeed.read);
  good(SetSpeed(level: 0), '4001070100', SetSpeed.read);
  good(SetSpeed(level: 100), '4001070164', SetSpeed.read);
  good(SetSpeedReply(), '40810701', SetSpeedReply.read);
  other(SetSpeedReply(), '40810701FF', SetSpeedReply.read);
  cut('40810701', [], SetSpeedReply.read);
  good(Faster(steps: 10), '400207010A', Faster.read);
  other(Faster(steps: 10), '400207010AFF', Faster.read);
  cut('400207010A', [], Faster.read);
  limit('400207010B', Faster.read);
  good(Faster(steps: 0), '4002070100', Faster.read);
  good(FasterReply(), '40820701', FasterReply.read);
  other(FasterReply(), '40820701FF', FasterReply.read);
  cut('40820701', [], FasterReply.read);
  good(Rename(title: '\u{FEFF}\$\'"\\'), '4003070107EFBBBF2427225C', Rename.read);
  other(Rename(title: '\u{FEFF}\$\'"\\'), '4003070107EFBBBF2427225CFF', Rename.read);
  cut('4003070107EFBBBF2427225C', [], Rename.read);
  malformed('4003070101FF', Rename.read);
  limit('40030701296161616161616161616161616161616161616161616161616161616161616161616161616161616161', Rename.read);
  good(Rename(title: ''), '4003070100', Rename.read);
  good(Rename(title: 'üüüüüüüüüüüüüüüüüüüü'), '4003070128C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC', Rename.read);
  good(RenameReply(), '40830701', RenameReply.read);
  other(RenameReply(), '40830701FF', RenameReply.read);
  cut('40830701', [], RenameReply.read);
  good(Speed(revision: 2147483690, level: 18), '418107012A00008012', Speed.read);
  other(Speed(revision: 2147483690, level: 18), '418107012A00008012FF', Speed.read);
  cut('418107012A00008012', [], Speed.read);
  good(Speed(revision: 2147483690, level: 0), '418107012A00008000', Speed.read);
  good(Speed(revision: 2147483690, level: 255), '418107012A000080FF', Speed.read);
  good(Title(revision: 2147483690, title: '\u{FEFF}\$\'"\\'), '418207012A00008007EFBBBF2427225C', Title.read);
  other(Title(revision: 2147483690, title: '\u{FEFF}\$\'"\\'), '418207012A00008007EFBBBF2427225CFF', Title.read);
  cut('418207012A00008007EFBBBF2427225C', [], Title.read);
  malformed('418207012A00008001FF', Title.read);
  limit('418207012A000080296161616161616161616161616161616161616161616161616161616161616161616161616161616161', Title.read);
  good(Title(revision: 2147483690, title: ''), '418207012A00008000', Title.read);
  good(Title(revision: 2147483690, title: 'üüüüüüüüüüüüüüüüüüüü'), '418207012A00008028C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC', Title.read);
  good(Hours(revision: 2147483690, hours: 305419896), '418507012A00008078563412', Hours.read);
  other(Hours(revision: 2147483690, hours: 305419896), '418507012A00008078563412FF', Hours.read);
  cut('418507012A00008078563412', [], Hours.read);
  good(Hours(revision: 2147483690, hours: 0), '418507012A00008000000000', Hours.read);
  good(Hours(revision: 2147483690, hours: 4294967295), '418507012A000080FFFFFFFF', Hours.read);
  good(Blocked(revision: 2147483690), '418607012A000080', Blocked.read);
  other(Blocked(revision: 2147483690), '418607012A000080FF', Blocked.read);
  cut('418607012A000080', [], Blocked.read);
  good(Air(revision: 2147483690, inside: 4660, outside: 4660), '418707012A00008034123412', Air.read);
  other(Air(revision: 2147483690, inside: 4660, outside: 4660), '418707012A00008034123412FF', Air.read);
  cut('418707012A00008034123412', [], Air.read);
  good(Air(revision: 2147483690, inside: -32768, outside: -32768), '418707012A00008000800080', Air.read);
  good(Air(revision: 2147483690, inside: 32767, outside: 32767), '418707012A000080FF7FFF7F', Air.read);
  good(Current(count: 65534, atMs: 4026591840, current: 4660), '42810701FEFF60EA00F03412', Current.read);
  other(Current(count: 65534, atMs: 4026591840, current: 4660), '42810701FEFF60EA00F03412FF', Current.read);
  cut('42810701FEFF60EA00F03412', [], Current.read);
  good(Current(count: 65534, atMs: 4026591840, current: 0), '42810701FEFF60EA00F00000', Current.read);
  good(Current(count: 65534, atMs: 4026591840, current: 65535), '42810701FEFF60EA00F0FFFF', Current.read);
  good(Noise(count: 65534, atMs: 4026591840, levels: [0, 18, 18, 18]), '42820701FEFF60EA00F000121212', Noise.read);
  other(Noise(count: 65534, atMs: 4026591840, levels: [0, 18, 18, 18]), '42820701FEFF60EA00F000121212FF', Noise.read);
  cut('42820701FEFF60EA00F000121212', [], Noise.read);
  good(Noise(count: 65534, atMs: 4026591840, levels: [0, 0, 0, 0]), '42820701FEFF60EA00F000000000', Noise.read);
  good(Noise(count: 65534, atMs: 4026591840, levels: [255, 255, 255, 255]), '42820701FEFF60EA00F0FFFFFFFF', Noise.read);
  print('$checks checks passed');
}

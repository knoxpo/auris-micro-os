// Made by auris-schema from the schema lamp 1.1. Change that file, not this one.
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
  good(SetLight(level: 18, fadeMs: 4660), '40010701123412', SetLight.read);
  other(SetLight(level: 18, fadeMs: 4660), '40010701123412FF', SetLight.read);
  other(SetLight(level: 18, fadeMs: 0), '4001070112', SetLight.read);
  cut('40010701123412', [5], SetLight.read);
  limit('40010701653412', SetLight.read);
  good(SetLight(level: 0, fadeMs: 0), '40010701000000', SetLight.read);
  good(SetLight(level: 100, fadeMs: 65535), '4001070164FFFF', SetLight.read);
  good(SetLightReply(), '40810701', SetLightReply.read);
  other(SetLightReply(), '40810701FF', SetLightReply.read);
  cut('40810701', [], SetLightReply.read);
  good(Light(revision: 2147483690, mode: Mode.blink, level: 18), '418107012A0000800212', Light.read);
  other(Light(revision: 2147483690, mode: Mode.blink, level: 18), '418107012A0000800212FF', Light.read);
  cut('418107012A0000800212', [], Light.read);
  good(Light(revision: 2147483690, mode: Mode.off, level: 0), '418107012A0000800000', Light.read);
  good(Light(revision: 2147483690, mode: Mode.blink, level: 255), '418107012A00008002FF', Light.read);
  good(Supply(count: 65534, atMs: 4026591840, voltage: 4660, temperature: 4660), '42810701FEFF60EA00F034123412', Supply.read);
  other(Supply(count: 65534, atMs: 4026591840, voltage: 4660, temperature: 4660), '42810701FEFF60EA00F034123412FF', Supply.read);
  cut('42810701FEFF60EA00F034123412', [], Supply.read);
  good(Supply(count: 65534, atMs: 4026591840, voltage: 0, temperature: -32768), '42810701FEFF60EA00F000000080', Supply.read);
  good(Supply(count: 65534, atMs: 4026591840, voltage: 65535, temperature: 32767), '42810701FEFF60EA00F0FFFFFF7F', Supply.read);
  print('$checks checks passed');
}

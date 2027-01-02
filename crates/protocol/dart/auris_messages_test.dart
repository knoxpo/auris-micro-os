// Made by auris-schema from the schema auris 1.0. Change that file, not this one.
//
// Each message as bytes that auris-schema made without this code, cut at every length, changed at
// every byte, and with values that are not allowed. Run it with `dart run --enable-asserts`. It needs no package.

import 'dart:typed_data';

import 'auris_protocol.dart';
import 'auris_messages.dart';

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
  good(Hello(protocol: [0, 18], schema: [0, 18], largest: 4660), '00010701001200123412', Hello.read);
  other(Hello(protocol: [0, 18], schema: [0, 18], largest: 4660), '00010701001200123412FF', Hello.read);
  cut('00010701001200123412', [], Hello.read);
  limit('00010701001200127F00', Hello.read);
  good(Hello(protocol: [0, 0], schema: [0, 0], largest: 128), '00010701000000008000', Hello.read);
  good(Hello(protocol: [255, 255], schema: [255, 255], largest: 65535), '00010701FFFFFFFFFFFF', Hello.read);
  good(Welcome(protocol: [0, 18], schema: [0, 18], largest: 4660, remembered: Role.owner), '0081070100120012341202', Welcome.read);
  other(Welcome(protocol: [0, 18], schema: [0, 18], largest: 4660, remembered: Role.owner), '0081070100120012341202FF', Welcome.read);
  cut('0081070100120012341202', [], Welcome.read);
  good(Welcome(protocol: [0, 0], schema: [0, 0], largest: 0, remembered: Role.none), '0081070100000000000000', Welcome.read);
  good(Welcome(protocol: [255, 255], schema: [255, 255], largest: 65535, remembered: Role.owner), '00810701FFFFFFFFFFFF02', Welcome.read);
  good(Refused(reason: 18, wait: 305419896), '00FF07011278563412', Refused.read);
  other(Refused(reason: 18, wait: 305419896), '00FF07011278563412FF', Refused.read);
  cut('00FF07011278563412', [], Refused.read);
  good(Refused(reason: 0, wait: 0), '00FF07010000000000', Refused.read);
  good(Refused(reason: 255, wait: 4294967295), '00FF0701FFFFFFFFFF', Refused.read);
  good(Prove(proof: [1, 2, 3, 4, 5]), '0101070105000102030405', Prove.read);
  other(Prove(proof: [1, 2, 3, 4, 5]), '0101070105000102030405FF', Prove.read);
  cut('0101070105000102030405', [], Prove.read);
  limit('0101070101010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000', Prove.read);
  good(Prove(proof: []), '010107010000', Prove.read);
  good(Prove(proof: [171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171]), '010107010001ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB', Prove.read);
  good(Continue(proof: [1, 2, 3, 4, 5]), '0181070105000102030405', Continue.read);
  other(Continue(proof: [1, 2, 3, 4, 5]), '0181070105000102030405FF', Continue.read);
  cut('0181070105000102030405', [], Continue.read);
  limit('0181070101010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000', Continue.read);
  good(Continue(proof: []), '018107010000', Continue.read);
  good(Continue(proof: [171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171, 171]), '018107010001ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB', Continue.read);
  good(Proved(role: Role.owner), '0182070102', Proved.read);
  other(Proved(role: Role.owner), '0182070102FF', Proved.read);
  cut('0182070102', [], Proved.read);
  good(Proved(role: Role.none), '0182070100', Proved.read);
  good(GetDevice(), '01020701', GetDevice.read);
  other(GetDevice(), '01020701FF', GetDevice.read);
  cut('01020701', [], GetDevice.read);
  good(Device(id: [0, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18], product: '\u{FEFF}\$\'"\\', name: '\u{FEFF}\$\'"\\', firmware: [0, 4660, 4660]), '018307010012121212121212121212121212121207EFBBBF2427225C07EFBBBF2427225C000034123412', Device.read);
  other(Device(id: [0, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18], product: '\u{FEFF}\$\'"\\', name: '\u{FEFF}\$\'"\\', firmware: [0, 4660, 4660]), '018307010012121212121212121212121212121207EFBBBF2427225C07EFBBBF2427225C000034123412FF', Device.read);
  cut('018307010012121212121212121212121212121207EFBBBF2427225C07EFBBBF2427225C000034123412', [], Device.read);
  malformed('018307010012121212121212121212121212121201FF07EFBBBF2427225C000034123412', Device.read);
  limit('01830701001212121212121212121212121212122161616161616161616161616161616161616161616161616161616161616161616107EFBBBF2427225C000034123412', Device.read);
  malformed('018307010012121212121212121212121212121207EFBBBF2427225C01FF000034123412', Device.read);
  limit('018307010012121212121212121212121212121207EFBBBF2427225C21616161616161616161616161616161616161616161616161616161616161616161000034123412', Device.read);
  good(Device(id: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], product: '', name: '', firmware: [0, 0, 0]), '01830701000000000000000000000000000000000000000000000000', Device.read);
  good(Device(id: [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255], product: 'üüüüüüüüüüüüüüüü', name: 'üüüüüüüüüüüüüüüü', firmware: [65535, 65535, 65535]), '01830701FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF20C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC20C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCFFFFFFFFFFFF', Device.read);
  good(SetName(name: '\u{FEFF}\$\'"\\'), '0103070107EFBBBF2427225C', SetName.read);
  other(SetName(name: '\u{FEFF}\$\'"\\'), '0103070107EFBBBF2427225CFF', SetName.read);
  cut('0103070107EFBBBF2427225C', [], SetName.read);
  malformed('0103070101FF', SetName.read);
  limit('0103070121616161616161616161616161616161616161616161616161616161616161616161', SetName.read);
  good(SetName(name: ''), '0103070100', SetName.read);
  good(SetName(name: 'üüüüüüüüüüüüüüüü'), '0103070120C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC', SetName.read);
  good(ForgetOthers(), '01040701', ForgetOthers.read);
  other(ForgetOthers(), '01040701FF', ForgetOthers.read);
  cut('01040701', [], ForgetOthers.read);
  good(Done(), '01840701', Done.read);
  other(Done(), '01840701FF', Done.read);
  cut('01840701', [], Done.read);
  good(Sync(start: 305419896, revision: 305419896), '020107017856341278563412', Sync.read);
  other(Sync(start: 305419896, revision: 305419896), '020107017856341278563412FF', Sync.read);
  cut('020107017856341278563412', [], Sync.read);
  good(Sync(start: 0, revision: 0), '020107010000000000000000', Sync.read);
  good(Sync(start: 4294967295, revision: 4294967295), '02010701FFFFFFFFFFFFFFFF', Sync.read);
  good(Synced(start: 305419896, revision: 305419896), '028107017856341278563412', Synced.read);
  other(Synced(start: 305419896, revision: 305419896), '028107017856341278563412FF', Synced.read);
  cut('028107017856341278563412', [], Synced.read);
  good(Synced(start: 0, revision: 0), '028107010000000000000000', Synced.read);
  good(Synced(start: 4294967295, revision: 4294967295), '02810701FFFFFFFFFFFFFFFF', Synced.read);
  good(Take(scope: 18, time: 4660), '03010701123412', Take.read);
  other(Take(scope: 18, time: 4660), '03010701123412FF', Take.read);
  cut('03010701123412', [], Take.read);
  good(Take(scope: 0, time: 0), '03010701000000', Take.read);
  good(Take(scope: 255, time: 65535), '03010701FFFFFF', Take.read);
  good(Release(scope: 18), '0302070112', Release.read);
  other(Release(scope: 18), '0302070112FF', Release.read);
  cut('0302070112', [], Release.read);
  good(Release(scope: 0), '0302070100', Release.read);
  good(Release(scope: 255), '03020701FF', Release.read);
  good(Given(scope: 18, time: 4660), '03810701123412', Given.read);
  other(Given(scope: 18, time: 4660), '03810701123412FF', Given.read);
  cut('03810701123412', [], Given.read);
  good(Given(scope: 0, time: 0), '03810701000000', Given.read);
  good(Given(scope: 255, time: 65535), '03810701FFFFFF', Given.read);
  good(Released(scope: 18), '0382070112', Released.read);
  other(Released(scope: 18), '0382070112FF', Released.read);
  cut('0382070112', [], Released.read);
  good(Released(scope: 0), '0382070100', Released.read);
  good(Released(scope: 255), '03820701FF', Released.read);
  good(Ended(scope: 18), '0383070112', Ended.read);
  other(Ended(scope: 18), '0383070112FF', Ended.read);
  cut('0383070112', [], Ended.read);
  good(Ended(scope: 0), '0383070100', Ended.read);
  good(Ended(scope: 255), '03830701FF', Ended.read);
  print('$checks checks passed');
}
